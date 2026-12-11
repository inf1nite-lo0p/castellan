//! What one building is doing, as a player sees it by clicking on it or looking at it: its
//! workers, whether it is working, what lies at it, how far its job is, whether it sleeps, the
//! inn's drink and a farm's crop. The local player's buildings only.
//!
//! The fields are from the trainer's notes (atlas/mechanics/work_states.md and site_stores.md):
//! offsets in the building record (`buildings + id * building_stride`) for 1.1, like works.rs.
//! All reads are in place (the tables are fixed arrays in the game's data section), so a wait
//! can look every tick.

use std::collections::HashMap;
use std::sync::Mutex;

use shc_core::addresses::Layout;

// Building record fields (16-bit unless said).
const TICKS_WORKED: u32 = 0x28; // i32: +1 a tick while working, never reset
const READY: u32 = 0x3C; // 1 from when a product is made until the worker takes it
const BUSY: u32 = 0xB2; // 1 while the worker is inside (see `Field::Working`)
const STAGE: u32 = 0x12C; // the bakery's "bread ready"
const MILL_STATE: u32 = 0x130; // the mill: 1 grinding, 3 flour ready, 0 idle
const HELD: u32 = 0x134; // i32 per good: +0x134 + 4 * good
const QUARRY_PILE: u32 = 0x1A6; // the quarry's stone pile record (its own building)
const FARM_PHASE: u32 = 0x26C; // wheat and hops farms
const ASLEEP: u32 = 0x2AA; // u8
const DAIRY_STAGE: u32 = 0x2AC; // u8
const DRINK: u32 = 0x2C4; // the inn: +160 an ale carried in, -1 a ~36 ticks of drinking

const HUT: i64 = 3;
const IRON_MINE: i64 = 5;
const BAKERY: i64 = 17;
const QUARRY: i64 = 20;
const INN: i64 = 22;
const WHEAT: i64 = 30;
const HOPS: i64 = 31;
const DAIRY: i64 = 33;
const MILL: i64 = 34;

/// Goods held at a building: the market goods, and logs (1, only at a woodcutter's hut) and
/// hides (5, a tanner's cow).
pub const LOGS: u32 = 1;
pub const HIDES: u32 = 5;
const HELD_GOODS: u32 = 25;

/// The crop byte of each map tile: `MAP + CROP + ROWS[y].start + x` (ROWS: 12 bytes a row, its
/// first i32 the row's start). Wheat: 0 bare, 1 sown, 2.. growing (+1 per 151 ticks, cut from
/// 8-12 on), 120 / 121 cut. Hops: 2.. growing (+1 per 400 ticks, ripe at 15), 80.. cut.
const MAP: u32 = 0xFB_B5E8;
const CROP: u32 = 0x32_90A0;
const ROWS: u32 = 0xB3_2340;
const TILES: i64 = 80_400;

/// One thing a player can read off one building.
#[derive(Clone, Copy, PartialEq)]
pub enum Field {
    /// What its workers brought to the stores this game, and in how many trips (works.rs).
    Delivered,
    Trips,
    /// Workers in it, and how many it is short (workers it takes less those it has).
    Workers,
    Missing,
    /// 1 while it is producing: its flag at +0xB2 is 1 and its count of ticks worked (+0x28)
    /// went up in the last 8 to 15 ticks. Neither alone will do (found 2026-12-09 with
    /// mech/bld_town.py): the bakery's flag stayed 1 for 1,000 ticks after a bake with nothing
    /// baking while its count stood still, and the mill's count ran on every tick from the
    /// miller's arrival with no wheat while its flag was 0. A quarry, farm or orchard reads 0;
    /// an inn's count goes in bursts, so its reading comes and goes while it serves.
    Working,
    /// Goods of one kind lying at the building (inputs before work, outputs before pick-up; an
    /// ox tether's stone is its ox's load this round, 0..8 blocks).
    Held(u32),
    /// Output waiting to be taken away: a quarry's blocks on its pile (up to 48), an iron
    /// mine's iron (0..1), a woodcutter's sawn wood (0..3), else 1 while a product waits.
    Waiting,
    /// Ticks worked in the job under way (0 when not working).
    Progress,
    Asleep,
    /// The inn's drink (160 an ale; 1 or less is dry).
    Drink,
    /// A wheat or hops farm: the highest growth stage on its field (0 if nothing grows).
    Crop,
    /// A wheat or hops farm's phase (wheat: 3 sowing, 5 sown, 2 growing, 6 cutting, 8
    /// carrying; hops: 3 planting, 2 growing, 5 harvesting); a dairy's stage (0-2 breeding,
    /// 3-6 cheese).
    Phase,
}

impl Field {
    pub fn parse(l: &Layout, s: &str) -> Result<Field, String> {
        Ok(match s {
            "delivered" => Field::Delivered,
            "trips" => Field::Trips,
            "workers" => Field::Workers,
            "missing" => Field::Missing,
            "working" => Field::Working,
            "waiting" => Field::Waiting,
            "progress" => Field::Progress,
            "asleep" => Field::Asleep,
            "drink" => Field::Drink,
            "crop" => Field::Crop,
            "phase" => Field::Phase,
            held if held.starts_with("held:") => Field::Held(match &held[5..] {
                "logs" => LOGS,
                "hides" => HIDES,
                good => l
                    .goods
                    .iter()
                    .find(|g| g.name.eq_ignore_ascii_case(good))
                    .map(|g| g.id)
                    .ok_or_else(|| format!("held:GOOD takes a good name (or logs, hides), not {good:?}"))?,
            }),
            other => {
                return Err(format!(
                    "no building field {other:?}: delivered, trips, workers, missing, working, held:GOOD, waiting, progress, asleep, drink, crop, phase"
                ))
            }
        })
    }
}

fn w16(addr: u32) -> i64 {
    unsafe { (addr as *const i16).read_unaligned() as i64 }
}

fn w32(addr: u32) -> i64 {
    unsafe { (addr as *const i32).read_unaligned() as i64 }
}

fn byte(addr: u32) -> i64 {
    unsafe { *(addr as *const u8) as i64 }
}

fn last(l: &Layout) -> u32 {
    w32(l.buildings).clamp(0, 10_000) as u32
}

/// The record of the player's building of `kind` at (x, y), if it stands. `hint` is the record
/// found last time: checked first, so a wait on one building does not go through all of them;
/// the rest are looked through only if `scan`.
pub fn find(l: &Layout, player: u32, kind: i64, x: i64, y: i64, hint: Option<u32>, scan: bool) -> Option<u32> {
    let is = |id: u32| {
        let rec = l.buildings + id * l.building_stride;
        w16(rec + l.building.owner) == player as i64
            && w16(rec + l.building.kind) == kind
            && w16(rec + l.building.x) == x
            && w16(rec + l.building.y) == y
    };
    let n = last(l);
    if let Some(id) = hint.filter(|&id| (1..=n).contains(&id) && is(id)) {
        return Some(id);
    }
    if !scan {
        return None;
    }
    (1..=n).find(|&id| is(id))
}

/// How many of the player's buildings are of `kind`.
pub fn count(l: &Layout, player: u32, kind: i64) -> i64 {
    (1..=last(l))
        .map(|id| l.buildings + id * l.building_stride)
        .filter(|&rec| w16(rec + l.building.owner) == player as i64 && w16(rec + l.building.kind) == kind)
        .count() as i64
}

/// The highest growing stage on a wheat or hops field (the field's tiles from the farm's
/// origin: wheat dx 3..8, dy 1 2 4 5 7 8; hops dx 3..8, dy 2 4 6 8).
fn crop(rec: u32, l: &Layout, kind: i64) -> i64 {
    let (rows, cut): (&[i64], i64) = match kind {
        WHEAT => (&[1, 2, 4, 5, 7, 8], 120),
        HOPS => (&[2, 4, 6, 8], 80),
        _ => return 0,
    };
    let (x, y) = (w16(rec + l.building.x), w16(rec + l.building.y));
    let mut top = 0;
    for dy in rows {
        let ty = y + dy;
        if !(0..400).contains(&ty) {
            continue;
        }
        let start = w32(ROWS + ty as u32 * 12);
        let (a, b) = (start + x + 3, start + x + 8);
        if a < 0 || b >= TILES {
            continue;
        }
        for i in a..=b {
            let v = byte(MAP + CROP + i as u32);
            if v < cut {
                top = top.max(v);
            }
        }
    }
    top
}

/// One field of building record `id`.
pub fn read(l: &Layout, id: u32, field: Field) -> i64 {
    let rec = l.buildings + id * l.building_stride;
    let kind = w16(rec + l.building.kind);
    match field {
        Field::Delivered | Field::Trips => {
            let (d, t) = crate::works::done(w32(rec + l.building.stamp) as i32);
            if field == Field::Delivered { d } else { t }
        }
        Field::Workers => w16(rec + l.building.workers_have),
        Field::Missing => (w16(rec + l.building.workers_need) - w16(rec + l.building.workers_have)).max(0),
        Field::Working => {
            (w16(rec + BUSY) == 1 && clock(w32(rec + l.building.stamp) as i32, w32(rec + TICKS_WORKED)).0) as i64
        }
        Field::Held(g) => w32(rec + HELD + 4 * g),
        Field::Waiting => match kind {
            QUARRY => {
                let pile = w16(rec + QUARRY_PILE);
                if (1..=last(l) as i64).contains(&pile) {
                    w32(l.buildings + pile as u32 * l.building_stride + HELD + 4 * 4)
                } else {
                    0
                }
            }
            IRON_MINE => w32(rec + HELD + 4 * 6),
            HUT => w32(rec + HELD + 4 * 2),
            MILL => (w16(rec + MILL_STATE) == 3) as i64,
            BAKERY => (w16(rec + STAGE) == 1) as i64,
            _ => w16(rec + READY),
        },
        Field::Progress => {
            let now = w32(rec + TICKS_WORKED);
            match clock(w32(rec + l.building.stamp) as i32, now) {
                (true, start) if w16(rec + BUSY) == 1 => (now - start).max(0),
                _ => 0,
            }
        }
        Field::Asleep => byte(rec + ASLEEP),
        Field::Drink => if kind == INN { w16(rec + DRINK) } else { 0 },
        Field::Crop => crop(rec, l, kind),
        Field::Phase => match kind {
            WHEAT | HOPS => w16(rec + FARM_PHASE),
            DAIRY => byte(rec + DAIRY_STAGE),
            _ => 0,
        },
    }
}

/// Each building's count of ticks worked at the last two looks, and when its job under way began.
#[derive(Clone, Copy)]
struct Clock {
    tick: i64,
    last: i64,
    before: i64,
    /// The count at the last look that found it not working: the count when its job under way
    /// began (its count does not grow while it is idle; the mill's does, so there it is the
    /// count up to 8 ticks before).
    start: i64,
}

struct Book {
    tick: i64,
    clocks: HashMap<i32, Clock>,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

/// Forget the last game (the work clocks). Called when a new game starts (`schedule::disarm`), so nothing
/// the plan looks at before the new game's first tick is left over from the game before.
/// Also when a saved game is loaded: what is booked belongs to another game.
pub fn reset() {
    if let Ok(mut g) = BOOK.lock() {
        *g = None;
    }
}

/// (Working now, the count when its job began) for the building with this stamp, whose count is
/// `count`. Working: the count rose since the look before the last (8 to 15 ticks ago: some
/// buildings' counts go up a few at a time, not every tick).
fn clock(stamp: i32, count: i64) -> (bool, i64) {
    let Ok(book) = BOOK.lock() else { return (false, count) };
    let Some(c) = book.as_ref().and_then(|b| b.clocks.get(&stamp).copied()) else { return (false, count) };
    (count > c.before, c.start)
}

/// Look at the player's buildings. Game thread; call on every tick (it acts on every 8th, as
/// works.rs does: a job that ends and the next that begins within 8 ticks count as one).
pub fn tick(l: &Layout, tick: i64) {
    let Ok(mut book) = BOOK.lock() else { return };
    if !matches!(book.as_ref(), Some(b) if tick >= b.tick) || tick <= 1 {
        *book = Some(Book { tick, clocks: HashMap::new() });
    }
    if tick % 8 != 0 {
        return;
    }
    let Ok(player) = crate::server::local_player(l) else { return };
    let b = book.as_mut().unwrap();
    b.tick = tick;
    for id in 1..=last(l) {
        let rec = l.buildings + id * l.building_stride;
        if w16(rec + l.building.owner) != player as i64 || w16(rec + l.building.workers_need) <= 0 {
            continue;
        }
        let n = w32(rec + TICKS_WORKED);
        let c = b.clocks.entry(w32(rec + l.building.stamp) as i32).or_insert(Clock { tick, last: n, before: n, start: n });
        if c.tick != tick {
            *c = Clock { tick, last: n, before: c.last, start: c.start };
        }
        if c.last == c.before || w16(rec + BUSY) != 1 {
            c.start = n;
        }
    }
}

/// Rows `[kind, x, y, workers, missing, working, progress, asleep, waiting, drink, crop, phase,
/// delivered, trips, {good: held}]` for each of the player's buildings that takes workers.
pub fn json(l: &Layout, player: u32) -> String {
    let mut rows = Vec::new();
    for id in 1..=last(l) {
        let rec = l.buildings + id * l.building_stride;
        if w16(rec + l.building.owner) != player as i64 || w16(rec + l.building.workers_need) <= 0 {
            continue;
        }
        let f = |field| read(l, id, field);
        let held: Vec<String> = (1..HELD_GOODS)
            .filter_map(|g| {
                let n = w32(rec + HELD + 4 * g);
                let name = match g {
                    LOGS => "logs",
                    HIDES => "hides",
                    _ => l.goods.iter().find(|x| x.id == g)?.name,
                };
                (n != 0).then(|| format!("\"{name}\":{n}"))
            })
            .collect();
        rows.push((
            (w16(rec + l.building.kind), w16(rec + l.building.x), w16(rec + l.building.y)),
            format!(
                "[{},{},{},{},{},{},{},{},{},{},{},{},{},{},{{{}}}]",
                w16(rec + l.building.kind),
                w16(rec + l.building.x),
                w16(rec + l.building.y),
                f(Field::Workers),
                f(Field::Missing),
                f(Field::Working),
                f(Field::Progress),
                f(Field::Asleep),
                f(Field::Waiting),
                f(Field::Drink),
                f(Field::Crop),
                f(Field::Phase),
                f(Field::Delivered),
                f(Field::Trips),
                held.join(",")
            ),
        ));
    }
    rows.sort_by_key(|r| r.0);
    shc_core::json::array(rows.into_iter().map(|r| r.1))
}

/// The columns of `json`'s rows.
pub const COLUMNS: &str = "kind x y workers missing working progress asleep waiting drink crop phase delivered trips held";

