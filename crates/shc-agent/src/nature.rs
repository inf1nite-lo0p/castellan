//! Nature and ground through a game, as a player sees them: the trees standing (all of them, and
//! near each of the player's woodcutter's huts), the animals and where they are, and where the
//! player's people walk. Facts only.
//!
//! * Trees are the map's objects (land.rs): a tree counts as standing from when it is a whole
//!   tree (stage 3) until it is felled (stage 5; its record is freed later). Measured: a
//!   woodcutter goes to the nearest standing tree whatever the distance (huts 7, 68 and 114 tiles
//!   from the nearest tree all got their worker there), so the per-hut counts are given at
//!   several distances and with the nearest tree's distance.
//! * Animals: the units no player owns (owner 0). Some belong to a building (unit +0x5F8, its
//!   home): a dairy farm's cows (kind 51) and one unit of kind 52 at each hunter's post. The
//!   others (no home) are counted as `animals`. Aw-Lub has none. On Marshy Mayhem and Oasis by
//!   the Sea such units (kinds 44, 46, 47) stood in tight groups and did not move in 3,000 ticks
//!   (and a hunter's post beside one group brought no meat), so whether they are the game's wild
//!   animals is not confirmed.
//! * Traffic: every `EVERY` ticks (the looks works.rs does) each of the player's units that is
//!   walking adds one to its tile. Read at the end of a game as a sparse table.
//!
//! All reads are in place, on the game thread (tick hook or `gamethread::run`).

use std::sync::Mutex;

use shc_core::addresses::Layout;
use shc_core::json::{array, Obj};

use crate::land::{self, OBJ_CUT, OBJ_STAGE, OBJ_X, OBJ_Y, SIZE};

pub const EVERY: i64 = 8;
/// Ticks between rows of the tree and animal series.
pub const SERIES_EVERY: i64 = 200;
/// Distances (Chebyshev, from a hut's centre) the per-hut tree counts are given at.
pub const NEAR: [i64; 3] = [10, 20, 40];
/// What `trees_near` counts: standing trees within this many tiles of one of your huts.
pub const NEAR_WAIT: i64 = 20;

const MOVING: u32 = 0x3B6; // i16: 2 while walking (works.rs)
const HUT: i64 = 3;
const STANDING: i64 = 3;
const FELLED: i64 = 5;

struct Book {
    tick: i64,
    looks: i64,
    traffic: Vec<u32>,
    /// [tick, standing, being cut, felled, animals]
    series: Vec<[i64; 5]>,
    /// While `marking` (`policy view on`): the traffic table at every `MARK_EVERY` ticks, kept for
    /// `MARK_KEEP` of them (for the traffic over a recent window).
    marks: std::collections::VecDeque<(i64, Vec<u32>)>,
}

/// `policy view on`: keep the traffic marks.
pub static MARKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const MARK_EVERY: i64 = 100;
const MARK_KEEP: usize = 10;

/// The traffic over the last `window` ticks (a multiple of `MARK_EVERY`, at most 900) at `tick`, by
/// `y * 400 + x`: looks that found one of his units walking there since the mark at `tick -
/// window` (since the game's start before it). None: no game, or no marks kept.
pub fn traffic_window(tick: i64, window: i64) -> Option<Vec<u32>> {
    let book = BOOK.lock().ok()?;
    let b = book.as_ref()?;
    let base = b.marks.iter().rev().find(|m| m.0 <= tick - window);
    Some(match base {
        Some((_, m)) => b.traffic.iter().zip(m).map(|(n, z)| n - z).collect(),
        None => b.traffic.clone(),
    })
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn r16(a: u32) -> i64 {
    unsafe { (a as *const i16).read_unaligned() as i64 }
}

/// (standing, being cut, felled) trees on the map now.
pub fn tree_counts() -> (i64, i64, i64) {
    let (mut s, mut c, mut f) = (0, 0, 0);
    land::objects(|_, rec| match r16(rec + OBJ_STAGE) {
        STANDING => {
            s += 1;
            if r16(rec + OBJ_CUT) != 0 {
                c += 1;
            }
        }
        FELLED => f += 1,
        _ => {}
    });
    (s, c, f)
}

pub(crate) fn standing() -> Vec<(i64, i64)> {
    let mut v = Vec::new();
    land::objects(|_, rec| {
        if r16(rec + OBJ_STAGE) == STANDING {
            v.push((r16(rec + OBJ_X), r16(rec + OBJ_Y)));
        }
    });
    v
}

/// The player's woodcutter's huts: (hut x, hut y, centre x, centre y). Distances are from the
/// centre of the 3x3 hut (its worker leaves by a free tile next to it, which side depends on
/// what is around it).
fn huts(l: &Layout, player: u32) -> Vec<(i64, i64, i64, i64)> {
    let last = (unsafe { (l.buildings as *const i32).read_unaligned() }).clamp(0, 10_000) as u32;
    (1..=last)
        .map(|id| l.buildings + id * l.building_stride)
        .filter(|&r| r16(r + l.building.owner) == player as i64 && r16(r + l.building.kind) == HUT)
        .map(|r| {
            let (x, y) = (r16(r + l.building.x), r16(r + l.building.y));
            (x, y, x + 1, y + 1)
        })
        .collect()
}

/// Standing trees within `n` tiles of any of the player's huts (each tree once).
pub fn trees_near(l: &Layout, player: u32, n: i64) -> i64 {
    let hs = huts(l, player);
    standing()
        .iter()
        .filter(|(x, y)| hs.iter().any(|h| (x - h.2).abs().max((y - h.3).abs()) <= n))
        .count() as i64
}

const HOME: u32 = 0x5F8; // i16: the building a unit belongs to (units.md)

/// Live units of no player: (id, kind, x, y, kind of the building it belongs to, 0 for none).
fn animals(l: &Layout) -> Vec<(u32, i64, i64, i64, i64)> {
    let last = (unsafe { (l.buildings as *const i32).read_unaligned() }).clamp(0, 10_000) as i64;
    let mut v = Vec::new();
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if r16(u + l.unit.state) == 2 && r16(u + l.unit.owner) == 0 {
            let home = r16(u + HOME);
            let hk = if home > 0 && home <= last { r16(l.buildings + home as u32 * l.building_stride + l.building.kind) } else { 0 };
            v.push((id, r16(u + l.unit.kind), r16(u + l.unit.x), r16(u + l.unit.y), hk));
        }
    }
    v
}

/// Wild animals: units of no player that belong to no building.
pub fn animal_count(l: &Layout) -> i64 {
    animals(l).iter().filter(|a| a.4 == 0).count() as i64
}

/// Every tick (acts on every `EVERY`-th). Game thread.
pub fn tick(l: &Layout, tick: i64) {
    let Ok(mut book) = BOOK.lock() else { return };
    if !matches!(book.as_ref(), Some(b) if tick >= b.tick) || tick <= 1 {
        *book = Some(Book { tick, looks: 0, traffic: vec![0; (SIZE * SIZE) as usize], series: Vec::new(), marks: Default::default() });
    }
    // (The mark is taken before this tick's look: a mark at T holds the looks before T.)
    if tick % MARK_EVERY == 0 && MARKING.load(std::sync::atomic::Ordering::Acquire) {
        if let Some(b) = book.as_mut().filter(|b| b.marks.back().is_none_or(|m| m.0 < tick)) {
            let copy = b.traffic.clone();
            b.marks.push_back((tick, copy));
            while b.marks.len() > MARK_KEEP {
                b.marks.pop_front();
            }
        }
    }
    if tick % EVERY != 0 {
        return;
    }
    let Ok(player) = crate::server::local_player(l) else { return };
    let b = book.as_mut().unwrap();
    b.tick = tick;
    b.looks += 1;
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if r16(u + l.unit.state) != 2 || r16(u + l.unit.owner) != player as i64 || r16(u + MOVING) != 2 {
            continue;
        }
        let (x, y) = (r16(u + l.unit.x), r16(u + l.unit.y));
        if (0..SIZE as i64).contains(&x) && (0..SIZE as i64).contains(&y) {
            b.traffic[(y * SIZE as i64 + x) as usize] += 1;
        }
    }
    if tick % SERIES_EVERY == 0 {
        let (s, c, f) = tree_counts();
        b.series.push([tick, s, c, f, animal_count(l)]);
    }
}

pub const TRAFFIC_COLUMNS: &str = "x y looks_walking (sparse: tiles never walked are left out)";

/// The traffic table: rows [x, y, n], n = looks that found one of your units walking on (x, y).
pub fn traffic_json() -> String {
    let Ok(book) = BOOK.lock() else { return "{}".into() };
    let Some(b) = book.as_ref() else {
        return Obj::new().bool("ok", true).int("looks", 0).int("every", EVERY).raw("rows", "[]").finish();
    };
    let rows: Vec<String> = b
        .traffic
        .iter()
        .enumerate()
        .filter(|(_, &n)| n > 0)
        .map(|(i, n)| format!("[{},{},{}]", i as i32 % SIZE, i as i32 / SIZE, n))
        .collect();
    Obj::new()
        .bool("ok", true)
        .int("looks", b.looks)
        .int("every", EVERY)
        .str("columns", TRAFFIC_COLUMNS)
        .raw("rows", &array(rows))
        .finish()
}

pub const COLUMNS: &str = "series: [tick, trees_standing, trees_being_cut, trees_felled, wild animals] every 200 ticks; \
huts: [hut_x, hut_y, nearest_tree (tiles from the hut's centre, -1 none), trees within 10, 20, 40 tiles]; \
animals: wild animals (units of no player and no building) now; \
animal_list: every unit of no player [id, kind, x, y, kind of the building it belongs to (0: none, wild)]; \
animal_kinds: wild ones by kind [kind, count, mean_x, mean_y]";

/// Trees and animals now, and their series this game. Game thread.
pub fn json(l: &Layout, player: u32) -> String {
    let trees = standing();
    let (s, c, f) = tree_counts();
    let huts: Vec<String> = huts(l, player)
        .iter()
        .map(|&(hx, hy, dx, dy)| {
            let d: Vec<i64> = trees.iter().map(|(x, y)| (x - dx).abs().max((y - dy).abs())).collect();
            let nearest = d.iter().min().copied().unwrap_or(-1);
            let within: Vec<String> = NEAR.iter().map(|&n| d.iter().filter(|&&v| v <= n).count().to_string()).collect();
            format!("[{hx},{hy},{nearest},{}]", within.join(","))
        })
        .collect();
    let an = animals(l);
    let wild = an.iter().filter(|a| a.4 == 0).count() as i64;
    let mut kinds: Vec<(i64, i64, i64, i64)> = Vec::new();
    for &(_, k, x, y, _) in an.iter().filter(|a| a.4 == 0) {
        match kinds.iter_mut().find(|e| e.0 == k) {
            Some(e) => {
                e.1 += 1;
                e.2 += x;
                e.3 += y;
            }
            None => kinds.push((k, 1, x, y)),
        }
    }
    kinds.sort();
    let series = BOOK
        .lock()
        .ok()
        .and_then(|b| b.as_ref().map(|b| array(b.series.iter().map(|r| format!("[{},{},{},{},{}]", r[0], r[1], r[2], r[3], r[4])))))
        .unwrap_or_else(|| "[]".into());
    Obj::new()
        .bool("ok", true)
        .str("columns", COLUMNS)
        .int("trees_standing", s)
        .int("trees_being_cut", c)
        .int("trees_felled", f)
        .int("trees_near", trees_near(l, player, NEAR_WAIT))
        .raw("huts", &array(huts))
        .int("animals", wild)
        .raw("animal_kinds", &array(kinds.iter().map(|(k, n, x, y)| format!("[{k},{n},{},{}]", x / n, y / n))))
        .raw("animal_list", &array(an.iter().map(|(id, k, x, y, h)| format!("[{id},{k},{x},{y},{h}]"))))
        .raw("series", &series)
        .finish()
}

/// A wait's or rule's name for what this module counts, and the reading.
#[derive(Clone, Copy)]
pub enum Count {
    Trees,
    TreesNear,
    Animals,
}

pub fn wait_name(name: &str) -> Option<Count> {
    Some(match name {
        "trees" => Count::Trees,
        "trees_near" => Count::TreesNear,
        "animals" => Count::Animals,
        _ => return None,
    })
}

pub fn look(l: &Layout, player: u32, what: Count) -> Option<i64> {
    Some(match what {
        Count::Trees => tree_counts().0,
        Count::TreesNear => trees_near(l, player, NEAR_WAIT),
        Count::Animals => animal_count(l),
    })
}

/// Forget this game's record (a saved game was loaded: what is booked belongs to another game).
pub fn reset() {
    if let Ok(mut book) = BOOK.lock() {
        *book = None;
    }
}
