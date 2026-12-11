//! What the local player's people are doing, as a player sees it by watching the town: the crowd
//! at the campfire and how long each peasant stood there before a job took him, how long each job
//! stayed open before a worker came, which workers walked off to the good things (gardens,
//! statues, shrines...) or bad things, what each inn's drink did, and for each building the plan
//! placed, when it was ordered, placed, given a worker, reached by him and first delivered.
//!
//! One look every `EVERY` ticks through the unit and building tables (read in place, like
//! works.rs). Counts and times only: nothing here says what is good.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use shc_core::addresses::Layout;
use shc_core::json::{array, Obj};

pub const EVERY: i64 = 8;

const PEASANT: i64 = 1;
const INN: i64 = 22;
// Unit record fields (16-bit, from the unit's address; see works.rs and units.md).
const WORKPLACE: u32 = 0x658;
const MOVING: u32 = 0x3B6; // 2 while walking
const STEP: u32 = 0x580;
const TO_X: u32 = 0x388;
const TO_Y: u32 = 0x38A;
/// The task step of a worker walking to a good or bad thing (woodcutter and ox alike).
const BREAK_STEP: i64 = 121;
// The inn's drink (building.rs).
const DRINK: u32 = 0x2C4;

/// Good things (fear.md): garden, maypole, statue, shrine, dancing bear.
pub const GOOD: [i64; 5] = [66, 65, 100, 101, 103];
/// Bad things: gallows, stocks, cesspit, burning stake, gibbet, dungeon, stretching rack, flogging
/// rack, chopping block, dunking stool.
pub const BAD: [i64; 10] = [62, 63, 91, 92, 93, 94, 95, 96, 97, 98];

fn w16(addr: u32) -> i64 {
    unsafe { (addr as *const i16).read_unaligned() as i64 }
}

fn w32(addr: u32) -> i64 {
    unsafe { (addr as *const i32).read_unaligned() as i64 }
}

/// count, sum, max of a set of durations (ticks).
#[derive(Clone, Copy, Default)]
struct Stats {
    n: i64,
    sum: i64,
    max: i64,
}

impl Stats {
    fn add(&mut self, v: i64) {
        self.n += 1;
        self.sum += v;
        self.max = self.max.max(v);
    }
    fn json(&self) -> String {
        Obj::new()
            .int("count", self.n)
            .int("mean", if self.n > 0 { self.sum / self.n } else { 0 })
            .int("max", self.max)
            .int("total", self.sum)
            .finish()
    }
}

/// Upper edges (ticks) of the campfire-wait histogram; the last bucket is everything longer.
const WAIT_EDGES: [i64; 7] = [200, 400, 800, 1600, 3200, 6400, 12800];

/// A building's workers and the good and bad things: of the looks at its workers, how many found
/// one walking to / standing at a good thing or a bad thing, how many separate breaks began, and
/// the ticks they lasted (looks x EVERY).
#[derive(Clone, Default)]
struct Things {
    kind: i64,
    x: i64,
    y: i64,
    looks: i64,
    going_good: i64,
    at_good: i64,
    going_bad: i64,
    at_bad: i64,
    breaks: i64,
    break_ticks: i64,
}

#[derive(Clone, Default)]
struct Inn {
    x: i64,
    y: i64,
    last: i64,
    /// Drink units used (the field falls 1 at a time while people drink; 160 an ale).
    drunk: i64,
    /// Drink units carried in (it rises by 160 an ale).
    filled: i64,
}

/// A building the plan placed.
#[derive(Clone)]
pub struct Placed {
    ty: i32,
    x: i64,
    y: i64,
    kind: i64,
    ordered: i64,
    placed: i64,
    /// The building record and its stamp, once it stands.
    id: u32,
    stamp: i64,
    stands: i64,
    assigned: i64,
    arrived: i64,
    delivered: i64,
    gone: i64,
}

/// A job slot: a building's open jobs, oldest first (the tick each opened).
#[derive(Default)]
struct Jobs {
    kind: i64,
    have: i64,
    need: i64,
    open: VecDeque<i64>,
    seen: i64,
}

struct Book {
    tick: i64,
    player: i64,
    /// Peasants at the campfire: unit id -> (stamp, first tick seen as one).
    idle: HashMap<u32, (i64, i64)>,
    idle_now: i64,
    longest_now: i64,
    waited: Stats,
    hist: [i64; WAIT_EDGES.len() + 1],
    /// Peasants who left the campfire some other way (left the town).
    left: i64,
    jobs: HashMap<i64, Jobs>,
    filled: Stats,
    things: HashMap<i64, Things>,
    /// (workplace stamp, thing stamp) -> (thing kind, x, y, looks, breaks)
    visits: HashMap<(i64, i64), (i64, i64, i64, i64, i64)>,
    /// Units on a break at the last look, with the thing's stamp.
    on_break: HashMap<u32, i64>,
    on_break_now: i64,
    inns: HashMap<i64, Inn>,
    timeline: Vec<Placed>,
    /// Every unit of the player at the last look: id -> (stamp, kind, kind of its workplace or 0).
    units: HashMap<u32, (i64, i64, i64)>,
    looked: bool,
    /// Since the game's first look: peasants that came (a new unit with no workplace), units that
    /// were gone at a look with no workplace at the one before (a peasant at the campfire: left the
    /// town; other units with none counted in `other_gone`), and units gone that had a workplace
    /// (lost workers; by the workplace's kind).
    arrived: i64,
    left_idle: i64,
    other_gone: i64,
    lost: i64,
    lost_by: HashMap<i64, i64>,
    /// The tick since when the campfire has had a peasant at every look (None: none now).
    idle_since: Option<i64>,
}

impl Book {
    fn new(tick: i64) -> Book {
        Book {
            tick,
            player: 0,
            idle: HashMap::new(),
            idle_now: 0,
            longest_now: 0,
            waited: Stats::default(),
            hist: [0; WAIT_EDGES.len() + 1],
            left: 0,
            jobs: HashMap::new(),
            filled: Stats::default(),
            things: HashMap::new(),
            visits: HashMap::new(),
            on_break: HashMap::new(),
            on_break_now: 0,
            inns: HashMap::new(),
            timeline: Vec::new(),
            units: HashMap::new(),
            looked: false,
            arrived: 0,
            left_idle: 0,
            other_gone: 0,
            lost: 0,
            lost_by: HashMap::new(),
            idle_since: None,
        }
    }
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

/// Forget the last game (its campfire, jobs and break counts). Called when a new game starts (`schedule::disarm`), so nothing
/// the plan looks at before the new game's first tick is left over from the game before.
/// Also when a saved game is loaded: what is booked belongs to another game.
pub fn reset() {
    if let Ok(mut g) = BOOK.lock() {
        *g = None;
    }
}

/// The plan placed a building (its command was accepted on `tick`; the step's turn came, or its
/// tick was due, on `ordered`). Game thread.
pub fn placed(l: &Layout, ty: i32, x: i32, y: i32, ordered: u32, tick: u32) {
    let kind = crate::why::kind_of(l, ty);
    if let Ok(mut b) = BOOK.lock() {
        if let Some(b) = b.as_mut() {
            b.timeline.push(Placed {
                ty,
                x: x as i64,
                y: y as i64,
                kind,
                ordered: ordered as i64,
                placed: tick as i64,
                id: 0,
                stamp: 0,
                stands: 0,
                assigned: 0,
                arrived: 0,
                delivered: 0,
                gone: 0,
            });
        }
    }
}

/// The building record `id`'s (kind, x, y, stamp), or None when it is not one of `player`'s.
fn building(l: &Layout, id: i64, player: i64) -> Option<(i64, i64, i64, i64)> {
    let last = w32(l.buildings).clamp(0, 10_000);
    if id <= 0 || id > last {
        return None;
    }
    let rec = l.buildings + id as u32 * l.building_stride;
    if w16(rec + l.building.owner) != player {
        return None;
    }
    Some((w16(rec + l.building.kind), w16(rec + l.building.x), w16(rec + l.building.y), w32(rec + l.building.stamp)))
}

/// One look. Game thread; call on every tick (it acts on every `EVERY`-th).
pub fn tick(l: &Layout, tick: i64) {
    let Ok(mut book) = BOOK.lock() else { return };
    if !matches!(book.as_ref(), Some(b) if tick >= b.tick) || tick <= 1 {
        *book = Some(Book::new(tick));
    }
    let b = book.as_mut().unwrap();
    // A building just ordered is looked for on every tick until it stands (its record appears the
    // tick after the command or the one after that).
    let waiting_record = b.timeline.iter().any(|p| p.id == 0 && p.gone == 0 && tick - p.placed < 50);
    if tick % EVERY != 0 && !waiting_record {
        return;
    }
    let Ok(player) = crate::server::local_player(l) else { return };
    let player = player as i64;
    b.tick = tick;
    b.player = player;
    let last = w32(l.buildings).clamp(0, 10_000);

    // ---- buildings ----
    for p in b.timeline.iter_mut().filter(|p| p.id == 0 && p.gone == 0) {
        for id in 1..=last {
            let rec = l.buildings + id as u32 * l.building_stride;
            if w16(rec + l.building.owner) == player
                && w16(rec + l.building.x) == p.x
                && w16(rec + l.building.y) == p.y
                && w16(rec + l.building.kind) == p.kind
            {
                p.id = id as u32;
                p.stamp = w32(rec + l.building.stamp);
                p.stands = tick;
                break;
            }
        }
        if p.id == 0 && tick - p.placed >= 50 {
            p.gone = tick; // never stood (the command came to nothing)
        }
    }
    if tick % EVERY != 0 {
        return;
    }
    let mut seen_jobs = 0;
    for id in 1..=last {
        let rec = l.buildings + id as u32 * l.building_stride;
        if w16(rec + l.building.owner) != player {
            continue;
        }
        let kind = w16(rec + l.building.kind);
        let stamp = w32(rec + l.building.stamp);
        let need = w16(rec + l.building.workers_need).max(0);
        if need > 0 {
            seen_jobs += 1;
            let have = w16(rec + l.building.workers_have).clamp(0, need);
            let j = b.jobs.entry(stamp).or_insert_with(|| {
                // First seen: its jobs opened when it was placed (the plan's tick if it placed it).
                let opened = b
                    .timeline
                    .iter()
                    .find(|p| p.stamp == stamp)
                    .map_or(tick, |p| p.placed);
                Jobs { kind, have: 0, need, open: (0..need).map(|_| opened).collect(), seen: tick }
            });
            j.seen = tick;
            if have > j.have {
                for _ in j.have..have {
                    if let Some(t) = j.open.pop_front() {
                        b.filled.add(tick - t);
                    }
                }
            } else if have < j.have {
                for _ in have..j.have {
                    j.open.push_back(tick);
                }
            }
            j.have = have;
            j.need = need;
        }
        if kind == INN {
            let d = w16(rec + DRINK);
            let inn = b.inns.entry(stamp).or_insert_with(|| Inn {
                x: w16(rec + l.building.x),
                y: w16(rec + l.building.y),
                last: d,
                ..Inn::default()
            });
            if d < inn.last {
                inn.drunk += inn.last - d;
            } else if d > inn.last {
                inn.filled += d - inn.last;
            }
            inn.last = d;
        }
    }
    // Buildings gone (deleted): their open jobs go with them.
    if b.jobs.len() > seen_jobs {
        b.jobs.retain(|_, j| j.seen == tick);
    }
    for p in b.timeline.iter_mut().filter(|p| p.id != 0 && p.gone == 0) {
        let rec = l.buildings + p.id * l.building_stride;
        if w32(rec + l.building.stamp) != p.stamp {
            p.gone = tick;
        } else if p.delivered == 0 {
            let first = crate::works::first(p.stamp as i32);
            if first > 0 {
                p.delivered = first;
            }
        }
    }

    // ---- units: who came, who is gone ----
    {
        let mut now: HashMap<u32, (i64, i64, i64)> = HashMap::with_capacity(b.units.len() + 8);
        for id in 1..l.unit_count {
            let u = l.units + id * l.unit_stride;
            if w16(u + l.unit.state) != 2 || w16(u + l.unit.owner) != player {
                continue;
            }
            let (stamp, kind, work) = (w32(u + l.unit.stamp), w16(u + l.unit.kind), w16(u + WORKPLACE));
            let wk = if work > 0 && work <= last { w16(l.buildings + work as u32 * l.building_stride + l.building.kind) } else { 0 };
            if b.looked && !b.units.get(&id).is_some_and(|p| p.0 == stamp) && kind == PEASANT && wk == 0 {
                b.arrived += 1;
            }
            now.insert(id, (stamp, kind, wk));
        }
        if b.looked {
            for (id, &(stamp, kind, wk)) in &b.units {
                if now.get(id).is_some_and(|n| n.0 == stamp) {
                    continue;
                }
                if wk != 0 {
                    b.lost += 1;
                    *b.lost_by.entry(wk).or_insert(0) += 1;
                } else if kind == PEASANT {
                    b.left_idle += 1;
                } else {
                    b.other_gone += 1;
                }
            }
        }
        b.units = now;
        b.looked = true;
    }
    let mut idle_seen: HashMap<u32, (i64, i64)> = HashMap::with_capacity(b.idle.len() + 8);
    let mut on_break: HashMap<u32, i64> = HashMap::with_capacity(b.on_break.len() + 4);
    let mut longest = 0;
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) != 2 || w16(u + l.unit.owner) != player {
            continue;
        }
        let kind = w16(u + l.unit.kind);
        let stamp = w32(u + l.unit.stamp);
        let was = b.idle.get(&id).copied().filter(|w| w.0 == stamp);
        let work = w16(u + WORKPLACE);
        if kind == PEASANT && work <= 0 {
            let since = was.map_or(tick, |w| w.1);
            longest = longest.max(tick - since);
            idle_seen.insert(id, (stamp, since));
            continue;
        }
        if let Some((_, since)) = was {
            // It stood at the campfire with no job at the last look and has a workplace now: a
            // job took it (the game sets the workplace first; the unit's kind changes to the
            // trade some 30 ticks later, still at the campfire, and then it walks).
            let w = tick - since;
            b.waited.add(w);
            let i = WAIT_EDGES.iter().position(|&e| w < e).unwrap_or(WAIT_EDGES.len());
            b.hist[i] += 1;
        }
        if work <= 0 || work > last {
            continue;
        }
        let walking = w16(u + MOVING) == 2;
        let (x, y) = (w16(u + l.unit.x), w16(u + l.unit.y));
        // Timeline: the plan's building got this worker, and he reached it.
        for p in b.timeline.iter_mut().filter(|p| p.id as i64 == work && p.gone == 0) {
            if p.assigned == 0 {
                p.assigned = tick;
            }
            if p.arrived == 0 && kind != PEASANT && !walking && next_to(x, y, |bid| bid == work) {
                p.arrived = tick;
            }
        }
        // Good and bad things: a break is a walk (task step 121) to a tile next to one, then a
        // stand there (found 2026-12-09, mech/econ_re.py: the target field keeps the store).
        let wrec = l.buildings + work as u32 * l.building_stride;
        let wstamp = w32(wrec + l.building.stamp);
        let t = b.things.entry(wstamp).or_insert_with(|| Things {
            kind: w16(wrec + l.building.kind),
            x: w16(wrec + l.building.x),
            y: w16(wrec + l.building.y),
            ..Things::default()
        });
        t.looks += 1;
        let thing = |px: i64, py: i64| {
            let mut found = None;
            next_to(px, py, |bid| {
                let k = building(l, bid, player).map_or(0, |r| r.0);
                if found.is_none() && (GOOD.contains(&k) || BAD.contains(&k)) {
                    found = Some(bid);
                }
                false
            });
            found.and_then(|bid| building(l, bid, player))
        };
        let found = if walking {
            if w16(u + STEP) != BREAK_STEP {
                continue;
            }
            thing(w16(u + TO_X), w16(u + TO_Y))
        } else if b.on_break.contains_key(&id) {
            thing(x, y)
        } else {
            None
        };
        let Some((tk, tx, ty, tstamp)) = found else { continue };
        let good = GOOD.contains(&tk);
        match (good, walking) {
            (true, true) => t.going_good += 1,
            (true, false) => t.at_good += 1,
            (false, true) => t.going_bad += 1,
            (false, false) => t.at_bad += 1,
        }
        t.break_ticks += EVERY;
        let v = b.visits.entry((wstamp, tstamp)).or_insert((tk, tx, ty, 0, 0));
        v.3 += 1;
        if b.on_break.get(&id) != Some(&tstamp) {
            v.4 += 1;
        }
        if !b.on_break.contains_key(&id) {
            t.breaks += 1;
        }
        on_break.insert(id, tstamp);
    }
    // Peasants seen at the last look and gone now without a trade: they left the town.
    b.left += b.idle.keys().filter(|id| !idle_seen.contains_key(id)).filter(|&&id| {
        let u = l.units + id * l.unit_stride;
        w16(u + l.unit.state) != 2 || w32(u + l.unit.stamp) != b.idle[&id].0
    }).count() as i64;
    b.idle_now = idle_seen.len() as i64;
    b.idle_since = if b.idle_now > 0 { Some(b.idle_since.unwrap_or(tick)) } else { None };
    b.longest_now = longest;
    b.idle = idle_seen;
    b.on_break_now = on_break.len() as i64;
    b.on_break = on_break;
}

/// The map's building-id tiles (i16, 0 = none): `MAP + BUILDING_TILES + 2 * (ROWS[y].start + x)`
/// (map.md; ROWS as in building.rs).
const MAP: u32 = 0xFB_B5E8;
const BUILDING_TILES: u32 = 0x20_29B0;
const ROWS: u32 = 0xB3_2340;
const TILES: i64 = 80_400;

/// Whether `f` holds for the building id of any tile of the 3x3 around (x, y) (ids > 0 only).
fn next_to(x: i64, y: i64, mut f: impl FnMut(i64) -> bool) -> bool {
    for ty in y - 1..=y + 1 {
        if !(0..400).contains(&ty) {
            continue;
        }
        let start = w32(ROWS + ty as u32 * 12);
        for tx in x - 1..=x + 1 {
            let i = start + tx;
            if !(0..400).contains(&tx) || !(0..TILES).contains(&i) {
                continue;
            }
            let bid = w16(MAP + BUILDING_TILES + 2 * i as u32);
            if bid > 0 && f(bid) {
                return true;
            }
        }
    }
    false
}

/// One wait value: idle_longest (ticks the longest-waiting peasant at the campfire has stood
/// there), on_break (workers at or going to a good or bad thing at the last look), jobs_waited
/// (jobs filled so far), peasants_waited (peasants a job took so far).
pub fn look(name: &str) -> Option<i64> {
    let g = BOOK.lock().ok()?;
    // Before the game's first tick: nobody has waited, been hired or gone on a break yet.
    let Some(b) = g.as_ref() else {
        return matches!(name, "idle_longest" | "on_break" | "jobs_filled" | "peasants_hired").then_some(0);
    };
    Some(match name {
        "idle_longest" => b.longest_now,
        "on_break" => b.on_break_now,
        "jobs_filled" => b.filled.n,
        "peasants_hired" => b.waited.n,
        _ => return None,
    })
}

/// Drink used and carried in at all inns so far (units of 1/160 ale).
pub fn drink() -> (i64, i64) {
    BOOK.lock()
        .ok()
        .and_then(|g| g.as_ref().map(|b| b.inns.values().fold((0, 0), |a, i| (a.0 + i.drunk, a.1 + i.filled))))
        .unwrap_or((0, 0))
}

/// The longest campfire wait now and the workers on a break, at the last look ((0, 0) before
/// the game's first look).
pub fn waits_now() -> (i64, i64) {
    BOOK.lock().ok().and_then(|g| g.as_ref().map(|b| (b.longest_now, b.on_break_now))).unwrap_or((0, 0))
}

/// Since the game's first look: peasants that came, peasants that left the campfire for good
/// (gone with no workplace), workers gone (they had a workplace) and the same by the workplace's
/// building kind (sorted).
pub fn comings() -> (i64, i64, i64, Vec<(i64, i64)>) {
    let Ok(g) = BOOK.lock() else { return (0, 0, 0, Vec::new()) };
    let Some(b) = g.as_ref() else { return (0, 0, 0, Vec::new()) };
    let mut by: Vec<(i64, i64)> = b.lost_by.iter().map(|(&k, &n)| (k, n)).collect();
    by.sort();
    (b.arrived, b.left_idle, b.lost, by)
}

/// Buildings by kind (sorted) that have had a job open for at least `ticks` while peasants stood at
/// the campfire at every look for at least as long: no worker came although one was free.
pub fn unstaffed(ticks: i64) -> Vec<(i64, i64)> {
    let Ok(g) = BOOK.lock() else { return Vec::new() };
    let Some(b) = g.as_ref() else { return Vec::new() };
    if !b.idle_since.is_some_and(|t| b.tick - t >= ticks) {
        return Vec::new();
    }
    let mut by: std::collections::BTreeMap<i64, i64> = std::collections::BTreeMap::new();
    for j in b.jobs.values() {
        if j.open.front().is_some_and(|&t| b.tick - t >= ticks) {
            *by.entry(j.kind).or_insert(0) += 1;
        }
    }
    by.into_iter().collect()
}

/// The task steps of a peasant a staffing check takes: walking to the campfire (7) and standing
/// at it (8). Before that a new peasant is at step 109, 4, then 5 at the keep door until it is
/// 200 ticks old, and no check takes it (measured, mech/staff_check.py and docs/econ9-plan.md).
pub const TO_FIRE: i64 = 7;
pub const AT_FIRE: i64 = 8;

/// The player's peasants now: (ready, coming, taken) = free and at or on the way to the campfire;
/// still at the keep door;
/// given a job by a check, the unit still a peasant (it turns into the worker 34 ticks later).
pub fn peasants(l: &Layout, player: i64) -> (i64, i64, i64) {
    let (mut ready, mut coming, mut taken) = (0, 0, 0);
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) == 0 || w16(u + l.unit.kind) != PEASANT || w16(u + l.unit.owner) != player {
            continue;
        }
        if w16(u + WORKPLACE) != 0 {
            taken += 1;
        } else if matches!(w16(u + STEP), TO_FIRE | AT_FIRE) {
            ready += 1;
        } else {
            coming += 1;
        }
    }
    (ready, coming, taken)
}

/// The idle count at the last look.
pub fn idle_now() -> i64 {
    BOOK.lock().ok().and_then(|g| g.as_ref().map(|b| b.idle_now)).unwrap_or(0)
}

/// `snapshot campfire`: {"idle", "longest", "waited": {count, mean, max, total}, "histogram":
/// [[upper edge or null, count]...], "left", "jobs_filled": {count, mean, max, total}, "open":
/// [[kind, x, y, open jobs, oldest open since]...]}.
pub fn campfire_json(l: &Layout) -> String {
    let Ok(g) = BOOK.lock() else { return "{}".into() };
    let Some(b) = g.as_ref() else { return "{}".into() };
    let hist = array(
        b.hist
            .iter()
            .enumerate()
            .map(|(i, n)| format!("[{},{n}]", WAIT_EDGES.get(i).map_or("null".to_string(), |e| e.to_string()))),
    );
    let last = w32(l.buildings).clamp(0, 10_000);
    let mut open: Vec<(i64, i64, i64, String)> = Vec::new();
    for id in 1..=last {
        let rec = l.buildings + id as u32 * l.building_stride;
        if w16(rec + l.building.owner) != b.player {
            continue;
        }
        if let Some(j) = b.jobs.get(&w32(rec + l.building.stamp)) {
            if !j.open.is_empty() {
                let (k, x, y) = (w16(rec + l.building.kind), w16(rec + l.building.x), w16(rec + l.building.y));
                open.push((k, x, y, format!("[{k},{x},{y},{},{}]", j.open.len(), j.open[0])));
            }
        }
    }
    open.sort_by_key(|r| (r.0, r.1, r.2));
    let (ready, coming, taken) = peasants(l, b.player);
    Obj::new()
        .int("tick", b.tick)
        .int("idle", b.idle_now)
        .int("ready", ready)
        .int("coming", coming)
        .int("taken", taken)
        .int("longest", b.longest_now)
        .raw("waited", &b.waited.json())
        .raw("histogram", &hist)
        .int("left", b.left)
        .raw("jobs_filled", &b.filled.json())
        .raw("open", &array(open.into_iter().map(|r| r.3)))
        .finish()
}

/// `snapshot things`: {"fear": the fear inputs and results as the popularity report has them,
/// "buildings": [[kind, x, y, looks, going_good, at_good, going_bad, at_bad, breaks, break_ticks]...],
/// "visits": [[work kind, x, y, thing kind, thing x, thing y, looks, breaks]...], "on_break"}.
pub fn things_json(l: &Layout, player: u32) -> String {
    let pop = crate::server::popularity_json(l, player).unwrap_or_default();
    let field = |name: &str| crate::schedule::report_value_pub(&pop, name).unwrap_or(0);
    let fear = Obj::new()
        .int("good_things", field("good_things"))
        .int("bad_things", field("bad_things"))
        .int("people", field("people"))
        .int("things_per_fear_level", field("things_per_fear_level"))
        .int("fear_level", field("fear"))
        .int("popularity_points", field("fear"))
        .int("work_speed", field("work_speed"))
        .finish();
    let Ok(g) = BOOK.lock() else { return "{}".into() };
    let Some(b) = g.as_ref() else { return Obj::new().raw("fear", &fear).finish() };
    let mut rows: Vec<&Things> = b.things.values().collect();
    rows.sort_by_key(|t| (t.kind, t.x, t.y));
    let rows = rows.iter().map(|t| {
        format!(
            "[{},{},{},{},{},{},{},{},{},{}]",
            t.kind, t.x, t.y, t.looks, t.going_good, t.at_good, t.going_bad, t.at_bad, t.breaks, t.break_ticks
        )
    });
    let mut visits: Vec<String> = b
        .visits
        .iter()
        .filter_map(|((ws, _), v)| {
            let w = b.things.get(ws)?;
            Some(format!("[{},{},{},{},{},{},{},{}]", w.kind, w.x, w.y, v.0, v.1, v.2, v.3, v.4))
        })
        .collect();
    visits.sort();
    Obj::new()
        .raw("fear", &fear)
        .str("columns", "kind x y looks going_good at_good going_bad at_bad breaks break_ticks")
        .raw("buildings", &array(rows))
        .raw("visits", &array(visits))
        .int("on_break", b.on_break_now)
        .finish()
}

/// `snapshot timeline`: {"columns", "rows"}: rows [type, kind, x, y, ordered, placed, stands, assigned, arrived,
/// first delivery, gone] for each building the plan placed (0 = not yet).
pub fn timeline_json() -> String {
    let Ok(g) = BOOK.lock() else { return "{}".into() };
    let Some(b) = g.as_ref() else { return "{}".into() };
    let rows = array(b.timeline.iter().map(|p| {
        format!(
            "[{},{},{},{},{},{},{},{},{},{},{}]",
            p.ty, p.kind, p.x, p.y, p.ordered, p.placed, p.stands, p.assigned, p.arrived, p.delivered, p.gone
        )
    }));
    Obj::new().str("columns", TIMELINE_COLUMNS).raw("rows", &rows).finish()
}

/// `snapshot economy`'s inns: [[x, y, drink now, drink used, drink carried in]...].
pub fn inns_json() -> String {
    let Ok(g) = BOOK.lock() else { return "[]".into() };
    let Some(b) = g.as_ref() else { return "[]".into() };
    let mut rows: Vec<&Inn> = b.inns.values().collect();
    rows.sort_by_key(|i| (i.x, i.y));
    array(rows.iter().map(|i| format!("[{},{},{},{},{}]", i.x, i.y, i.last, i.drunk, i.filled)))
}

pub const TIMELINE_COLUMNS: &str = "type kind x y ordered placed stands assigned arrived delivered gone";

