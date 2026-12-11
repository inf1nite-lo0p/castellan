//! What each building's workers did this game: what they brought to the stores, what they took
//! out, how they spent their time. The local player's buildings only.
//!
//! The game keeps no such count: a player sees it by watching the carts and the workers. The
//! agent watches for it: every `EVERY` ticks it reads each worker's unit record and books the
//! change since the last look (atlas/mechanics/units.md in the trainer's notes has the rule and
//! how it was checked: the counts matched the stores exactly in four recorded games, at any
//! reading distance up to 22 ticks).
//!
//! * A worker "at a store" (its target is a stockpile pile, granary or armoury and it stands
//!   within 4 tiles of it) whose goods in hand fell by d: its building delivered d.
//!   An ox's hand is a flag: one load is 12 stone. A miller's flour does not show in his hand:
//!   one flour each time his task step leaves 8 at a store.
//! * At a store and the hand rose by d: the worker took d of its building's input.
//! * Goods dropped on a stockpile pile that is full or holds another good are lost, so a
//!   delivery to a pile is capped by the room the pile had at the last look.
//! * Time: of the looks at each worker, how many found it walking and how many standing at its
//!   workplace with nothing to do, and how many tiles it moved.

use std::collections::HashMap;
use std::sync::Mutex;

use shc_core::addresses::Layout;
use crate::mem::Ty;

/// Ticks between looks (a worker stays at a store 27 ticks or more).
pub const EVERY: i64 = 8;
const NEAR: i64 = 4;

// Unit record fields the layout does not name yet (16-bit, from the unit's address).
const WORKPLACE: u32 = 0x658;
const TARGET: u32 = 0x5F6;
const HAND: u32 = 0x648;
const STEP: u32 = 0x580;
const MOVING: u32 = 0x3B6; // 2 while walking
const WAITING: u32 = 0x318; // u8: 1 standing at the workplace with nothing to do
// Store records.
const HELD: u32 = 0x198;
const HOLDS: u32 = 0x19C;
const HELD_GOOD: u32 = 0x1A0;
const PILE: i64 = 10;
const GRANARY: i64 = 19;
const ARMORY: i64 = 11;
const MILLER: i64 = 15;
const OX: i64 = 8;

/// Unit kind -> (good it brings, units per count of the hand, good it takes out).
fn job(kind: i64) -> Option<(&'static str, i64, Option<&'static str>)> {
    Some(match kind {
        3 => ("wood", 1, None),
        8 => ("stone", 12, None),
        32 => ("iron", 1, None),
        11 => ("wheat", 1, None),
        12 => ("hops", 1, None),
        13 => ("apples", 1, None),
        14 => ("cheese", 1, None),
        15 => ("flour", 1, Some("wheat")),
        16 => ("bread", 1, Some("flour")),
        17 => ("ale", 1, Some("hops")),
        // Workshops: the unit does not say which weapon; the stores do (see `weapon`).
        4 => ("bows", 1, Some("wood")),
        18 => ("spears", 1, Some("wood")),
        19 => ("swords", 1, Some("iron")),
        20 => ("metal_armor", 1, Some("iron")),
        // (Measured 2026-12-11, a lab game on Aw-Lub: the tanner's worker is kind 21 and carries
        // each leather armour to the armoury in its hand; four made, none booked before this.
        // The hunter's is kind 6: no game stands near player 1 there, so its deliveries were
        // not seen; booked the same way, a hand emptied at the granary.)
        21 => ("leather_armor", 1, None),
        6 => ("meat", 1, None),
        _ => return None,
    })
}

/// Stone of `loads` ox loads at a fear level, as the game stores it: a load is 12 stone and a
/// fifteenth more per level of fear below 0, and the fraction is carried to the next load
/// (fear.json: 8 loads store 96, 102, 108, 115, 121, 128 at fear 0..-5). `frac`: fifteenths
/// carried so far. Returns (stone, fifteenths carried on).
pub fn ox_stone(frac: i64, fear: i64, loads: i64) -> (i64, i64) {
    let acc = frac + loads * 12 * (15 + (-fear).clamp(0, 5));
    (acc / 15, acc % 15)
}

#[derive(Clone, Copy)]
struct Seen {
    stamp: i32,
    hand: i64,
    step: i64,
    store: u32,
    x: i64,
    y: i64,
    /// The tick it was last seen on another tile (or first seen), and whether it was walking now.
    moved: i64,
    walking: bool,
    /// Its workplace's record and stamp, and its unit kind.
    work: u32,
    work_stamp: i32,
    kind: i64,
}

#[derive(Clone, Default)]
pub struct Work {
    pub kind: i64,
    pub x: i64,
    pub y: i64,
    pub good: &'static str,
    pub delivered: i64,
    pub trips: i64,
    pub first: i64,
    pub last: i64,
    pub input: &'static str,
    pub taken: i64,
    pub looks: i64,
    pub walking: i64,
    pub waiting: i64,
    pub tiles: i64,
    /// Looks that found a worker walking with goods in hand (walking - loaded: walking empty).
    pub loaded: i64,
    /// Looks that found a worker at a store.
    pub at_store: i64,
    /// Goods a worker brought to a store that did not fit (the pile full, or holding another
    /// good): carried in less what the store took.
    pub dropped: i64,
    pub dropped_good: &'static str,
    /// What the workers carried to a store at the deliveries booked (before what did not fit
    /// came off): `delivered` is what the store took.
    pub brought: i64,
}

struct Book {
    tick: i64,
    seen: HashMap<u32, Seen>,
    /// By the building's stamp (ids are used again after a deletion).
    works: HashMap<i32, Work>,
    /// What each pile (by id) held at the last look (for `dropped`).
    piles: HashMap<u32, i64>,
    /// Per ox (unit id): the fifteenths of a stone carried to its next load (`ox_stone`).
    ox_frac: HashMap<u32, i64>,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

/// Forget the last game (what each building delivered). Called when a new game starts (`schedule::disarm`), so nothing
/// the plan looks at before the new game's first tick is left over from the game before.
/// Also when a saved game is loaded: what is booked belongs to another game.
pub fn reset() {
    if let Ok(mut g) = BOOK.lock() {
        *g = None;
    }
}

fn w16(addr: u32) -> i64 {
    unsafe { (addr as *const i16).read_unaligned() as i64 }
}

fn w32(addr: u32) -> i32 {
    unsafe { (addr as *const i32).read_unaligned() }
}

/// The store a unit is at: the building id, or 0.
fn store(l: &Layout, unit: u32, last: i64) -> u32 {
    let t = w16(unit + TARGET);
    if t <= 0 || t > last {
        return 0;
    }
    let rec = l.buildings + t as u32 * l.building_stride;
    let kind = w16(rec + l.building.kind);
    if kind != PILE && kind != GRANARY && kind != ARMORY {
        return 0;
    }
    let dx = (w16(unit + l.unit.x) - w16(rec + l.building.x)).abs();
    let dy = (w16(unit + l.unit.y) - w16(rec + l.building.y)).abs();
    if dx.max(dy) <= NEAR { t as u32 } else { 0 }
}

/// How many of `n` of `good` the store took (a pile takes one good, up to its size): by the room
/// it had at the last look (`before`: what it held then), since what it holds now already has
/// what was brought (a pile going from 47 to 48 took the one). Not known: its room now.
fn room(l: &Layout, at: u32, good: &str, n: i64, before: Option<i64>) -> i64 {
    let rec = l.buildings + at * l.building_stride;
    if w16(rec + l.building.kind) != PILE {
        return n;
    }
    let (held, holds, kind) = (w16(rec + HELD), w16(rec + HOLDS), w16(rec + HELD_GOOD));
    if held <= 0 {
        return n;
    }
    match l.goods.iter().find(|g| g.name == good) {
        Some(g) if g.id as i64 == kind => n.min(holds - before.map_or(held, |b| b.min(held))).max(0),
        _ => 0,
    }
}

/// Of `n` of `good` brought to pile `at`, what did not fit: when the pile is full now, `n` less
/// the room it had at the last look (`before`: what it held then); all of it when the pile
/// holds another good (units.md: flour unloaded onto a wood pile vanished). 0 when not known.
fn lost(l: &Layout, at: u32, good: &str, n: i64, before: Option<i64>) -> i64 {
    let rec = l.buildings + at * l.building_stride;
    if w16(rec + l.building.kind) != PILE {
        return 0;
    }
    let (held, holds, kind) = (w16(rec + HELD), w16(rec + HOLDS), w16(rec + HELD_GOOD));
    let ours = l.goods.iter().any(|g| g.name == good && g.id as i64 == kind);
    match before {
        Some(before) if ours && held >= holds && holds > 0 => (n - (holds - before).max(0)).clamp(0, n),
        _ if !ours && held > 0 => n,
        _ => 0,
    }
}

/// One look at every worker. Game thread; call on every tick (it acts on every `EVERY`-th).
pub fn tick(l: &Layout, tick: i64) {
    let Ok(mut book) = BOOK.lock() else { return };
    if !matches!(book.as_ref(), Some(b) if tick >= b.tick) || tick <= 1 {
        *book = Some(Book { tick, seen: HashMap::new(), works: HashMap::new(), piles: HashMap::new(), ox_frac: HashMap::new() });
    }
    if tick % EVERY != 0 {
        return;
    }
    let Ok(player) = crate::server::local_player(l) else { return };
    let b = book.as_mut().unwrap();
    b.tick = tick;
    // (An ox load follows fear: `ox_stone`.)
    let fear = l.addr(player, l.popularity.fear).and_then(|a| Ty::I32.read(a)).unwrap_or(0);
    let last = w32(l.buildings).clamp(0, 10_000) as i64;
    let mut now: HashMap<u32, Seen> = HashMap::with_capacity(b.seen.len() + 16);
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) != 2 || w16(u + l.unit.owner) != player as i64 {
            continue;
        }
        let work = w16(u + WORKPLACE);
        if work <= 0 || work > last {
            continue;
        }
        let kind = w16(u + l.unit.kind);
        let rec = l.buildings + work as u32 * l.building_stride;
        let mut s = Seen {
            stamp: w32(u + l.unit.stamp),
            hand: w16(u + HAND),
            step: w16(u + STEP),
            store: store(l, u, last),
            x: w16(u + l.unit.x),
            y: w16(u + l.unit.y),
            moved: tick,
            walking: w16(u + MOVING) == 2,
            work: work as u32,
            work_stamp: w32(rec + l.building.stamp),
            kind,
        };
        if let Some(a) = b.seen.get(&id).filter(|a| a.stamp == s.stamp && (a.x, a.y) == (s.x, s.y)) {
            s.moved = a.moved;
        }
        let w = b.works.entry(w32(rec + l.building.stamp)).or_insert_with(|| Work {
            kind: w16(rec + l.building.kind),
            x: w16(rec + l.building.x),
            y: w16(rec + l.building.y),
            ..Work::default()
        });
        w.looks += 1;
        if w16(u + MOVING) == 2 {
            w.walking += 1;
            if s.hand > 0 {
                w.loaded += 1;
            }
        }
        if s.store != 0 {
            w.at_store += 1;
        }
        if unsafe { *((u + WAITING) as *const u8) } == 1 {
            w.waiting += 1;
        }
        if let Some(a) = b.seen.get(&id).filter(|a| a.stamp == s.stamp) {
            w.tiles += (a.x - s.x).abs().max((a.y - s.y).abs());
            let at = if a.store != 0 { a.store } else { s.store };
            if let (true, Some((good, each, input))) = (at != 0, job(kind)) {
                let d = a.hand - s.hand;
                let mut got = 0;
                if kind == MILLER {
                    if a.step == 8 && s.step != 8 {
                        got = room(l, at, good, 1, b.piles.get(&at).copied());
                        let gone = lost(l, at, good, 1, b.piles.get(&at).copied());
                        if gone > 0 {
                            w.dropped_good = good;
                            w.dropped += gone;
                        }
                    }
                } else if d > 0 {
                    // A worker whose pile fills goes on to the next one between two looks: the
                    // room is that of the store it was at and of the one it is at now.
                    let (was, was2) = (b.piles.get(&at).copied(), b.piles.get(&s.store).copied());
                    let fits = |n: i64| {
                        let mut r = room(l, at, good, n, was);
                        if s.store != 0 && s.store != at {
                            r = (r + room(l, s.store, good, n, was2)).min(n);
                        }
                        r
                    };
                    got = if kind == OX {
                        let (stone, frac) = ox_stone(b.ox_frac.get(&id).copied().unwrap_or(0), fear, d);
                        b.ox_frac.insert(id, frac);
                        stone
                    } else {
                        fits(d * each)
                    };
                    if kind != OX && (s.store == 0 || s.store == at) {
                        let lost = lost(l, at, good, d * each, b.piles.get(&at).copied());
                        if lost > 0 {
                            w.dropped_good = good;
                            w.dropped += lost;
                        }
                    }
                }
                if got > 0 {
                    w.good = good;
                    w.brought += if kind == MILLER { got } else { d * each };
                    w.delivered += got;
                    w.trips += 1;
                    if w.first == 0 {
                        w.first = tick;
                    }
                    w.last = tick;
                }
                if d < 0 {
                    if let Some(input) = input {
                        w.input = input;
                        w.taken -= d;
                    }
                }
            }
        }
        now.insert(id, s);
    }
    b.seen = now;
    b.piles.clear();
    for id in 1..=last as u32 {
        let rec = l.buildings + id * l.building_stride;
        if w16(rec + l.building.kind) == PILE {
            b.piles.insert(id, w16(rec + HELD).max(0));
        }
    }
}

/// Rows `[kind, x, y, looks, walking, loaded, waiting, at_store, tiles]`: how each building's
/// workers spent the looks at them: walking in all, walking with goods in hand (the way back, or
/// the way to the workshop with its input), standing with nothing to do, at a store. With the
/// trips and the ticks between looks this gives the legs of a trip.
pub fn legs_json() -> String {
    let Ok(book) = BOOK.lock() else { return "[]".into() };
    let Some(b) = book.as_ref() else { return "[]".into() };
    let mut rows: Vec<&Work> = b.works.values().collect();
    rows.sort_by_key(|w| (w.kind, w.x, w.y));
    shc_core::json::array(
        rows.iter()
            .map(|w| {
                format!(
                    "[{},{},{},{},{},{},{},{},{}]",
                    w.kind, w.x, w.y, w.looks, w.walking, w.loaded, w.waiting, w.at_store, w.tiles
                )
            })
            .collect::<Vec<String>>(),
    )
}

// Where a unit is walking to (the tile).
const TO_X: u32 = 0x388;
const TO_Y: u32 = 0x38A;

/// Every unit of the player right now, rows `[id, kind, x, y, to_x, to_y, target kind, target x,
/// target y, hand, step, moving, work kind, work x, work y, before_x, before_y]`: where it is,
/// the tile it walks to, the building it is going to (0s when none), goods in hand, the step of
/// its task, 2 while walking, its workplace (0s for a peasant without one), and where it was at
/// the last look (`EVERY` ticks ago at most; its own place when it was not seen then).
pub fn workers_json(l: &Layout) -> String {
    let Ok(player) = crate::server::local_player(l) else { return "[]".into() };
    let book = BOOK.lock().ok();
    let seen = book.as_ref().and_then(|b| b.as_ref()).map(|b| &b.seen);
    let last = w32(l.buildings).clamp(0, 10_000) as i64;
    let place = |id: i64| {
        if id <= 0 || id > last {
            return (0, 0, 0);
        }
        let r = l.buildings + id as u32 * l.building_stride;
        (w16(r + l.building.kind), w16(r + l.building.x), w16(r + l.building.y))
    };
    let mut rows = Vec::new();
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) != 2 || w16(u + l.unit.owner) != player as i64 {
            continue;
        }
        let (x, y) = (w16(u + l.unit.x), w16(u + l.unit.y));
        let (tk, tx, ty) = place(w16(u + TARGET));
        let (wk, wx, wy) = place(w16(u + WORKPLACE));
        let (bx, by) = seen
            .and_then(|s| s.get(&id))
            .filter(|a| a.stamp == w32(u + l.unit.stamp))
            .map_or((x, y), |a| (a.x, a.y));
        let v = [
            id as i64,
            w16(u + l.unit.kind),
            x,
            y,
            w16(u + TO_X),
            w16(u + TO_Y),
            tk,
            tx,
            ty,
            w16(u + HAND),
            w16(u + STEP),
            w16(u + MOVING),
            wk,
            wx,
            wy,
            bx,
            by,
        ];
        rows.push(format!("[{}]", v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",")));
    }
    shc_core::json::array(rows)
}

/// What the building with this stamp has delivered so far (0 if nothing is known of it).
pub fn delivered(stamp: i32) -> i64 {
    BOOK.lock().ok().and_then(|b| b.as_ref().and_then(|b| b.works.get(&stamp).map(|w| w.delivered))).unwrap_or(0)
}

/// What the building with this stamp has delivered so far, and in how many trips.
pub fn done(stamp: i32) -> (i64, i64) {
    BOOK.lock()
        .ok()
        .and_then(|b| b.as_ref().and_then(|b| b.works.get(&stamp).map(|w| (w.delivered, w.trips))))
        .unwrap_or((0, 0))
}

/// Rows `[kind, x, y, "good", delivered, trips, first tick, last tick, "input", taken, looks,
/// walking, waiting, tiles]`, one for each building whose workers were seen.
pub fn json() -> String {
    let Ok(book) = BOOK.lock() else { return "[]".into() };
    let Some(b) = book.as_ref() else { return "[]".into() };
    let mut rows: Vec<&Work> = b.works.values().collect();
    rows.sort_by_key(|w| (w.kind, w.x, w.y));
    let rows: Vec<String> = rows
        .iter()
        .map(|w| {
            format!(
                "[{},{},{},\"{}\",{},{},{},{},\"{}\",{},{},{},{},{}]",
                w.kind, w.x, w.y, w.good, w.delivered, w.trips, w.first, w.last, w.input, w.taken, w.looks,
                w.walking, w.waiting, w.tiles
            )
        })
        .collect();
    shc_core::json::array(rows)
}

/// Totals so far over all of the player's buildings of each kind: (kind, [looks at its workers,
/// looks that found one walking, looks that found one standing at its workplace with nothing to
/// do, goods delivered]). Every count only grows through a game (a deleted building's stay), so the
/// difference of two readings is what happened between them. Sorted by kind.
pub fn by_kind() -> Vec<(i64, [i64; 8])> {
    let Ok(book) = BOOK.lock() else { return Vec::new() };
    let Some(b) = book.as_ref() else { return Vec::new() };
    let mut out: std::collections::BTreeMap<i64, [i64; 8]> = std::collections::BTreeMap::new();
    for w in b.works.values() {
        let e = out.entry(w.kind).or_insert([0; 8]);
        e[0] += w.looks;
        e[1] += w.walking;
        e[2] += w.waiting;
        e[3] += w.delivered;
        e[4] += w.loaded;
        e[5] += w.tiles;
        e[6] += w.trips;
        e[7] += w.brought;
    }
    out.into_iter().collect()
}

/// Ticks a walking worker may stand on one tile before it counts as stuck: the game looks for a
/// new path every 200 ticks (walking.md).
pub const STUCK_AFTER: i64 = 200;

/// The workers now, as the last look saw them: (workplace record, workplace stamp, unit kind, x,
/// y, goods in hand, stuck: walking and on the same tile for `STUCK_AFTER` ticks or more).
pub fn workers() -> Vec<(u32, i32, i64, i64, i64, i64, bool)> {
    let Ok(book) = BOOK.lock() else { return Vec::new() };
    let Some(b) = book.as_ref() else { return Vec::new() };
    let mut v: Vec<_> = b.seen.values().map(|s| (s.work, s.work_stamp, s.kind, s.x, s.y, s.hand, s.walking && b.tick - s.moved >= STUCK_AFTER)).collect();
    v.sort_unstable();
    v
}

/// The good a worker of this unit kind carries, and how many one count of its hand is.
pub fn carries(kind: i64) -> Option<(&'static str, i64)> {
    job(kind).map(|j| (j.0, j.1))
}

/// Goods thrown away at full stores so far this game, by good name.
pub fn dropped() -> Vec<(&'static str, i64)> {
    let Ok(book) = BOOK.lock() else { return Vec::new() };
    let Some(b) = book.as_ref() else { return Vec::new() };
    let mut out: std::collections::BTreeMap<&'static str, i64> = Default::default();
    for w in b.works.values().filter(|w| w.dropped > 0) {
        *out.entry(w.dropped_good).or_insert(0) += w.dropped;
    }
    out.into_iter().collect()
}

/// The tick of the last delivery of the building with this stamp (0: none yet).
pub fn last(stamp: i32) -> i64 {
    BOOK.lock().ok().and_then(|b| b.as_ref().and_then(|b| b.works.get(&stamp).map(|w| w.last))).unwrap_or(0)
}

/// The tick of the first delivery of the building with this stamp (0: none yet).
pub fn first(stamp: i32) -> i64 {
    BOOK.lock().ok().and_then(|b| b.as_ref().and_then(|b| b.works.get(&stamp).map(|w| w.first))).unwrap_or(0)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_ox_loads_store_what_the_game_stored_at_each_fear() {
        for (fear, total) in [(0, 96), (-1, 102), (-2, 108), (-3, 115), (-4, 121), (-5, 128), (3, 96)] {
            let (mut sum, mut frac) = (0, 0);
            for _ in 0..8 {
                let (stone, f) = ox_stone(frac, fear, 1);
                sum += stone;
                frac = f;
            }
            assert_eq!(sum, total, "fear {fear}");
        }
        let mut frac = 0;
        let loads: Vec<i64> = (0..8).map(|_| { let (st, f) = ox_stone(frac, -3, 1); frac = f; st }).collect();
        assert_eq!(loads, [14, 14, 15, 14, 15, 14, 14, 15]);
    }
}
