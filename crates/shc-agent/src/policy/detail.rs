//! The observation's detail: how the town's work is going and what the ground near each anchor
//! offers, as per-type and per-anchor summaries of facts the agent already tracks (works.rs's
//! looks at every worker, people.rs's campfire and breaks, the map's tiles, the trees). Mechanics
//! only: counts, shares and distances. Game thread.
//!
//! * The recent window: works.rs's counts only grow through a game, so every `WINDOW_STEP` ticks
//!   (in the tick hook, whatever the mode) their totals by building kind are kept, and a reading
//!   at tick t is the totals now less those kept at the last step at or before t - `WINDOW`
//!   (zero before tick `WINDOW`): the last 800 to 899 ticks. The same ticks in policy and teacher
//!   mode, so both see the same numbers at the same tick.
//! * A type's walk: for each of the player's buildings of its kind, the straight gap (tiles
//!   between the footprints, 0 when they touch, as trainer/shctrain/space.py `_gap`) to the
//!   nearest of each thing `WALKS` names for the type (standing trees, stone tiles, the player's
//!   stockpile piles, granaries, armouries), summed; the mean over the buildings. A store's
//!   footprint is its type's size (52, 80, 81) at its record's tile. Not the walked path: on open
//!   ground the two are the same (map.md); round a lake or a cliff the walk is longer.
//! * Free spots: a tile is open when it is on the map, no building stands on it and a walker may
//!   step out of it (the game's walk bits: buildings, trees, rock, cliffs and walls close a
//!   tile). A free 3x3 spot is a 3x3 of open tiles inside home, counted by its corner tile (each
//!   spot once). It stands in for "the game allows a 3x3 building here", which costs ~25 us a tile
//!   to ask; `policy spotcheck TYPE` measures how often the two agree.

use std::time::Instant;

use shc_core::addresses::Layout;

use super::core::{Space, Town, Window, PLACE_ANCHORS};
use super::{Anchors, Game, Stats};
use crate::land;

/// Ticks the recent window covers (at least), and how often the totals are kept.
pub const WINDOW: i64 = 800;
pub const WINDOW_STEP: i64 = 100;

const HUT: i64 = 3;
/// Store kinds and the type that makes each (for its size).
const STORES: [(i64, i32); 3] = [(10, 52), (19, 80), (11, 81)];
/// Unit fields (works.rs).
const WORKPLACE: u32 = 0x658;
const MOVING: u32 = 0x3B6;

/// What a worker walks to besides its building: trees, stone, or a store kind (`STORES` index).
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Trees,
    Stone,
    Store(usize),
}

const PILE_: Part = Part::Store(0);
const GRANARY_: Part = Part::Store(1);
const ARMORY_: Part = Part::Store(2);

/// trainer/shctrain/space.py `WALKS`, by building type.
fn walks(ty: i32) -> &'static [Part] {
    match ty {
        51 => &[Part::Trees, PILE_],
        55 => &[Part::Stone, PILE_],
        90 | 70 | 71 | 74 | 76 | 92 => &[PILE_],
        72 | 73 | 78 => &[GRANARY_],
        75 => &[PILE_, GRANARY_],
        50 | 82 | 83 | 84 | 85 => &[PILE_, ARMORY_],
        _ => &[],
    }
}

fn w16(a: u32) -> i64 {
    unsafe { (a as *const i16).read_unaligned() as i64 }
}

/// The player's buildings: [kind, x, y, workers needed, workers present].
fn buildings(l: &Layout, player: u32) -> Vec<[i64; 5]> {
    let last = unsafe { (l.buildings as *const i32).read_unaligned() }.clamp(0, 10_000) as u32;
    (1..=last)
        .map(|id| l.buildings + id * l.building_stride)
        .filter(|&r| w16(r + l.building.owner) == player as i64)
        .map(|r| {
            let need = w16(r + l.building.workers_need).max(0);
            [w16(r + l.building.kind), w16(r + l.building.x), w16(r + l.building.y), need, w16(r + l.building.workers_have).clamp(0, need)]
        })
        .collect()
}

/// works.rs's totals by kind ((kind, [looks, walking, waiting, delivered]), sorted by kind).
pub(super) type Totals = Vec<(i64, [i64; 4])>;

/// Keep works.rs's totals at this tick if it is a window step. Tick hook.
pub(super) fn keep_totals(game: &mut Game, tick: i64) {
    if tick <= 0 || tick % WINDOW_STEP != 0 || game.totals.back().is_some_and(|t| t.0 >= tick) {
        return;
    }
    game.totals.push_back((tick, crate::works::by_kind()));
    // (Kept: everything a reading may still need, the newest at or before now - WINDOW.)
    while game.totals.len() > 2 && game.totals[1].0 <= tick - WINDOW {
        game.totals.pop_front();
    }
}

/// Tiles between two squares (x, y, size): 0 when they touch.
fn gap(a: (i64, i64, i64), b: (i64, i64, i64)) -> i64 {
    let dx = 0.max(b.0 - (a.0 + a.2)).max(a.0 - (b.0 + b.2));
    let dy = 0.max(b.1 - (a.1 + a.2)).max(a.1 - (b.1 + b.2));
    dx.max(dy)
}

fn size_of(l: &Layout, game: &mut Game, ty: i32) -> i64 {
    *game.sizes.entry(ty).or_insert_with(|| unsafe {
        let f: unsafe extern "thiscall" fn(u32, i32) -> i32 = std::mem::transmute(l.fn_building_size as usize);
        f(l.map, ty).max(1) as i64
    })
}

/// The home box and its free 3x3 spots (a summed-area table of the spots by corner tile).
struct HomeScan {
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    spots: Vec<i32>,
}

impl HomeScan {
    /// Spots whose corner is within `r` of (x, y) (on both axes).
    fn count(&self, x: i32, y: i32, r: i32) -> i64 {
        let (cx0, cy0) = ((x - r - self.x0).max(0), (y - r - self.y0).max(0));
        let (cx1, cy1) = ((x + r - self.x0).min(self.w - 1), (y + r - self.y0).min(self.h - 1));
        if cx0 > cx1 || cy0 > cy1 {
            return 0;
        }
        let n = (self.w + 1) as usize;
        let at = |x: i32, y: i32| self.spots[y as usize * n + x as usize];
        (at(cx1 + 1, cy1 + 1) - at(cx0, cy1 + 1) - at(cx1 + 1, cy0) + at(cx0, cy0)) as i64
    }
}

/// One pass over home: the free spots, and the stone, iron and free farm tiles.
fn scan(home: (i32, i32), r: i32) -> (HomeScan, [i64; 3]) {
    let (x0, y0) = ((home.0 - r).max(0), (home.1 - r).max(0));
    let (x1, y1) = ((home.0 + r).min(land::SIZE - 1), (home.1 + r).min(land::SIZE - 1));
    let (w, h) = ((x1 - x0 + 1).max(0), (y1 - y0 + 1).max(0));
    let n = (w + 1) as usize;
    // Summed-area table of open tiles, then of spots by corner.
    let mut sat = vec![0i32; n * (h + 1) as usize];
    let mut ground = [0i64; 3];
    for j in 0..h {
        let y = y0 + j;
        let mut row = 0;
        for i in 0..w {
            let x = x0 + i;
            let mut is = false;
            if land::on_map(x, y) {
                let f = land::flags(x, y) as u32;
                let bld = land::building_at(x, y);
                ground[0] += (f & land::F_STONE != 0) as i64;
                ground[1] += (f & land::F_IRON != 0) as i64;
                let g = land::ground(x, y);
                ground[2] += ((g == 16 || g == 128) && bld == 0) as i64;
                is = bld == 0 && land::walk(x, y) != 0;
            }
            row += is as i32;
            sat[(j + 1) as usize * n + (i + 1) as usize] = sat[j as usize * n + (i + 1) as usize] + row;
        }
    }
    let open_in = |i: i32, j: i32| -> i32 {
        // open tiles in the 3x3 with corner (i, j) (box coordinates)
        let at = |x: i32, y: i32| sat[y as usize * n + x as usize];
        at(i + 3, j + 3) - at(i, j + 3) - at(i + 3, j) + at(i, j)
    };
    let mut spots = vec![0i32; n * (h + 1) as usize];
    for j in 0..h {
        let mut row = 0;
        for i in 0..w {
            row += (i + 3 <= w && j + 3 <= h && open_in(i, j) == 9) as i32;
            spots[(j + 1) as usize * n + (i + 1) as usize] = spots[j as usize * n + (i + 1) as usize] + row;
        }
    }
    (HomeScan { x0, y0, w, h, spots }, ground)
}

/// Fill the detail of `t`. `anchors` and `own` as read_town has them; `trees` the standing ones.
#[allow(clippy::too_many_arguments)]
pub(super) fn read(l: &Layout, player: u32, sp: &Space, game: &mut Game, r_home: i32, anchors: &Anchors, trees: &[(i32, i32)], t: &mut Town, stats: &mut Stats) {
    // (Before the first stockpile or keep is seen, at the game's first tick, there is no home:
    // what is counted at home, near the anchors and near home is left 0.)
    let known = game.home;
    let tick = t.tick;
    let mut clock = Instant::now();
    let mut lap = |stats: &mut Stats, k: usize| {
        let now = Instant::now();
        stats.obs_ns[k] += (now - clock).as_nanos() as u64;
        clock = now;
    };

    // ---- per type ----
    let b = buildings(l, player);
    let now = crate::works::by_kind();
    let base: Totals = game.totals.iter().rev().find(|s| s.0 <= tick - WINDOW).map_or(Vec::new(), |s| s.1.clone());
    let total = |v: &[(i64, [i64; 4])], k: i64| v.iter().find(|e| e.0 == k).map_or([0; 4], |e| e.1);
    let stores: Vec<Vec<(i64, i64, i64)>> = STORES
        .iter()
        .map(|&(kind, ty)| {
            let s = size_of(l, game, ty);
            b.iter().filter(|r| r[0] == kind).map(|r| (r[1], r[2], s)).collect()
        })
        .collect();
    let stone = game.stone.get_or_insert_with(|| {
        let mut v = Vec::new();
        for y in 0..land::SIZE {
            for x in 0..land::SIZE {
                if land::on_map(x, y) && land::flags(x, y) as u32 & land::F_STONE != 0 {
                    v.push((x as i64, y as i64, 1));
                }
            }
        }
        v
    });
    let stone = std::mem::take(stone);
    let trees3: Vec<(i64, i64, i64)> = trees.iter().map(|&(x, y)| (x as i64, y as i64, 1)).collect();
    t.need = Vec::with_capacity(sp.types.len());
    t.have = Vec::with_capacity(sp.types.len());
    t.window = Vec::with_capacity(sp.types.len());
    t.walk = Vec::with_capacity(sp.types.len());
    for &(ty, kind) in &sp.types {
        let mine = || b.iter().filter(|r| r[0] == kind);
        t.need.push(mine().map(|r| r[3]).sum());
        t.have.push(mine().map(|r| r[4]).sum());
        let (a, z) = (total(&now, kind), total(&base, kind));
        t.window.push(Window { looks: a[0] - z[0], walking: a[1] - z[1], waiting: a[2] - z[2], delivered: a[3] - z[3] });
        let parts = walks(ty);
        let walk = if parts.is_empty() {
            None
        } else {
            let size = size_of(l, game, ty);
            let (mut sum, mut n) = (0i64, 0i64);
            for r in mine() {
                let me = (r[1], r[2], size);
                let mut one = Some(0);
                for p in parts {
                    let set: &[(i64, i64, i64)] = match p {
                        Part::Trees => &trees3,
                        Part::Stone => &stone,
                        Part::Store(i) => &stores[*i],
                    };
                    let d = set.iter().map(|&q| gap(me, q)).min();
                    one = match (one, d) {
                        (Some(a), Some(d)) => Some(a + d),
                        _ => None,
                    };
                }
                if let Some(d) = one {
                    sum += d;
                    n += 1;
                }
            }
            (n > 0).then(|| sum as f64 / n as f64)
        };
        t.walk.push(walk);
    }
    game.stone = Some(stone);
    lap(stats, 0);

    // ---- home: free spots, stone, iron, farm ground ----
    let Some(home) = known else {
        people(l, player, t);
        lap(stats, 4);
        return;
    };
    let (hs, ground) = scan(home, r_home);
    [t.stone_home, t.iron_home, t.farm_home] = ground;
    lap(stats, 1);

    // ---- per anchor ----
    for a in 0..PLACE_ANCHORS {
        let Some((ax, ay)) = anchors[a] else {
            (t.anchor_dist[a], t.free10[a], t.free40[a], t.own10[a]) = (0, 0, 0, 0);
            continue;
        };
        t.anchor_dist[a] = ((ax - home.0).abs().max((ay - home.1).abs())) as i64;
        t.free10[a] = hs.count(ax, ay, 10);
        t.free40[a] = hs.count(ax, ay, 40);
        t.own10[a] = b.iter().filter(|r| (r[1] - ax as i64).abs().max((r[2] - ay as i64).abs()) <= 10).count() as i64;
    }
    lap(stats, 2);

    // ---- trees near home and the nearest hut ----
    let within = |c: (i64, i64), d: i64| trees.iter().filter(|&&(x, y)| (x as i64 - c.0).abs().max((y as i64 - c.1).abs()) <= d).count() as i64;
    let h = (home.0 as i64, home.1 as i64);
    t.trees_home = [within(h, 20), within(h, 40)];
    let hut = b.iter().filter(|r| r[0] == HUT).min_by_key(|r| ((r[1] - h.0).pow(2) + (r[2] - h.1).pow(2), r[1], r[2]));
    t.trees_hut = hut.map_or([0, 0], |r| [within((r[1] + 1, r[2] + 1), 20), within((r[1] + 1, r[2] + 1), 40)]);
    lap(stats, 3);

    people(l, player, t);
    lap(stats, 4);
}

/// The campfire's longest wait, the workers, of them walking now and on a break.
fn people(l: &Layout, player: u32, t: &mut Town) {
    let (longest, on_break) = crate::people::waits_now();
    t.idle_longest = longest;
    t.on_break = on_break;
    let (mut workers, mut walking) = (0, 0);
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) != 2 || w16(u + l.unit.owner) != player as i64 || w16(u + WORKPLACE) <= 0 {
            continue;
        }
        workers += 1;
        walking += (w16(u + MOVING) == 2) as i64;
    }
    t.workers = workers;
    t.walking_now = walking;
}

/// `policy spotcheck TYPE`: on the home box, the free-spot stand-in against the game's own
/// placement check for `ty` (a 3x3 type), at every `step`-th tile on both axes. The game's tile is
/// placed at each of the spot's corners and its centre in turn: for each, how often the two
/// agree. Game thread.
pub(super) fn spotcheck(l: &Layout, player: u32, home: (i32, i32), r: i32, ty: i32, step: i32) -> String {
    let (hs, _) = scan(home, r);
    let spot = |cx: i32, cy: i32| hs.count(cx, cy, 0) > 0;
    // (the stand-in spot's corner for a game tile at (x, y), for each way the tile may sit in it)
    let ways: [(&str, i32, i32); 5] = [("top_left", 0, 0), ("top_right", -2, 0), ("bottom_left", 0, -2), ("bottom_right", -2, -2), ("centre", -1, -1)];
    let mut agree = [[0i64; 4]; 5]; // [both, game only, stand-in only, neither]
    let now = crate::mem::Ty::I32.read(l.tick).unwrap_or(0);
    let mut asked = 0;
    let mut y = hs.y0 + 1;
    while y < hs.y0 + hs.h - 3 {
        let mut x = hs.x0 + 1;
        while x < hs.x0 + hs.w - 3 {
            let game = matches!(unsafe { crate::server::placement(l, player as i32, ty, x, y) }, Ok(crate::server::Placement::Allowed(_))) && !crate::actions::taken(now, x, y, 3);
            asked += 1;
            for (k, w) in ways.iter().enumerate() {
                let s = spot(x + w.1, y + w.2);
                agree[k][match (game, s) {
                    (true, true) => 0,
                    (true, false) => 1,
                    (false, true) => 2,
                    (false, false) => 3,
                }] += 1;
            }
            x += step;
        }
        y += step;
    }
    let mut o = shc_core::json::Obj::new().bool("ok", true).int("type", ty as i64).int("tiles", asked).str("columns", "both game_only standin_only neither");
    for (k, w) in ways.iter().enumerate() {
        o = o.raw(w.0, &format!("[{},{},{},{}]", agree[k][0], agree[k][1], agree[k][2], agree[k][3]));
    }
    o.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gap_is_the_tiles_between_two_squares() {
        assert_eq!(gap((0, 0, 3), (3, 0, 1)), 0); // touching
        assert_eq!(gap((0, 0, 3), (5, 1, 1)), 2);
        assert_eq!(gap((10, 10, 2), (0, 0, 4)), 6);
        assert_eq!(gap((0, 0, 3), (1, 1, 1)), 0); // inside
        assert_eq!(walks(51).len(), 2);
        assert!(walks(54).is_empty());
    }
}
