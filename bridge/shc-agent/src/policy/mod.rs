//! Policy mode: a small network drives the game from inside the agent, and teacher mode records
//! what a plan does in the same terms.
//!
//! Every K ticks (`policy every K`, default 100) from tick K until `policy until T` (default
//! 24000) the agent reads the town (`core::Town`: numbers a player reads off the screen, then the
//! detail of `detail`: how each type's workers spend their time, the ground near each anchor), makes
//! the observation and the mask, runs the network (`core::Net`) and picks one action of the fixed
//! list (`core::actions`) by the masked softmax with its own seeded generator, or the most likely
//! one (`policy greedy on`). Nothing goes to Python during a game; each decision is one record of
//! the game's record file (`policy record PATH`; layout in `core`).
//!
//! A build is an anchor and a type: it goes on the nearest tile the game allows to the anchor,
//! searched in rings out to `NEAR` tiles (a type on special ground: over all its ground in home;
//! one placed beside its own kind: beside those), and only on tiles within `policy home R` (default 100)
//! tiles of the player's first stockpile on both axes ("home"). An anchor outside home is first
//! moved to the nearest tile of home. The mask allows a build when its cost is in the stores and
//! its anchor exists; the tile is looked for only for the action drawn. When none is found that
//! action is taken out of the mask and the draw is made again from the rest, in the same
//! decision; the record keeps the mask as it was in the end (the dropped builds cleared) and the
//! log-probability under it. (Searching every type and anchor at every decision costs too much:
//! a search that finds nothing asks the game about up to 81 x 81 tiles.)
//!
//! Teacher mode (`policy watch PATH`): no network. Each action the plan carries out that has one
//! in the list is written as a record (the same observation and mask code, read just before the
//! action ran), mapped to its index: a build to its type and the anchor whose tile (resolved the
//! same way) is nearest to where it went; market amounts to the nearest of 1, 5, 20 batches. A
//! decision tick from which the plan did nothing until the next is written as "nothing". Watching
//! only reads (and asks the game's placement check, as the build menu does): the game is the same.
//!
//! Whether the game took an action is known a few ticks later (a building stands, a trade moved
//! goods, a kind sleeps): a record is written once that is known, and all are written and the
//! file closed when the game reaches `until`, before that tick's planned snapshot.
//!
//! A new game (`schedule::disarm`, also a load) starts the policy afresh: the generator from the
//! seed, no last building, no records.
//!
//! The `high` anchor (`policy high on`; off by default, and off the lists are exactly as before):
//! the ground a walker cannot reach from the keep (`High`: walking regions of at least
//! `core::HIGH_REGION_MIN` tiles that the keep's breadth-first walk does not reach and that hold
//! no other player's base; on Aw-Lub the west plateau, the east one being the Sultan's). A build near `high` goes on the allowed tile of that ground nearest to home, not
//! limited to home nor to `NEAR` (a type on special ground: on its ground there; one placed beside
//! its own kind: beside those there). Its builds and inputs are appended at the lists' ends.
//!
//! `policy force K A [reseed S]`: at decision K of the next game the policy plays (0-based) the
//! agent takes action A instead of drawing (`core::draw`); see `command`.

pub mod core;
mod detail;
mod layout;
pub mod info;
pub mod view;
pub mod v9;

use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use shc_core::addresses::Layout;
use shc_core::json::{array, string, Obj};

use self::core::{Act, Header, Net, Record, Refusal, Rng, Space, Town, A_HIGH, ANCHORS, BASE_ANCHORS, MORE_ANCHORS, N_ANCHORS};
pub use self::core::{REACHES, SIDES};
use crate::actions::{Action, Outcome};
use crate::mem::Ty;
use crate::schedule::What;
use crate::server::{placement, Placement};

/// How far from its anchor a build looks for a tile (as the plan's `near`, at most 40).
pub const NEAR: i32 = 40;
/// Ticks after an action before whether the game took it is looked at.
const CHECK_AFTER: i64 = 5;

/// A stockpile pile's record: what is on it, how much it can take of that, and which good (found
/// 2026-12-09 on the 8 piles of an econ4 plan's town at its end: hops 4 + 16, pitch 3 x 16, wheat
/// 25 of 32, ale 10, iron 15 of 48 matched the stores exactly). 0 on it: an empty pile.
const PILE_AMOUNT: u32 = 0x198;
const PILE_ROOM: u32 = 0x19C;
const PILE_GOOD: u32 = 0x1A0;

const KEEP: i64 = 41;
const PILE: i64 = 10;
const GRANARY: i64 = 19;
const ARMOURY: i64 = 11;

/// The detail's groups, as `policy stats` "obs_us" times them: per type (buildings, the window,
/// walks), the home scan (free spots, stone, iron, farm ground), per anchor, trees, people, and
/// the window's people and gold with workers lost and buildings unstaffed by type.
const OBS_GROUPS: [&str; 6] = ["types", "home_scan", "anchors", "trees", "people", "people_window"];

/// On or watching: the tick hook and the plan's actions call in.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// `policy army on`: the army inputs in the next spec, and an `army` block in every snapshot
/// (`army_on`). (An atomic: a snapshot runs while the policy's state may be locked.)
static ARMY: AtomicBool = AtomicBool::new(false);

/// `policy wealth on`: the `wealth:goods` input in the next spec, and a `wealth` block in every
/// snapshot (`wealth_on`).
static WEALTH: AtomicBool = AtomicBool::new(false);

/// `policy exact on` (a check, not for play): every cache of the readings (the layout's walks,
/// the sites counts, the free squares) is thrown away before each reading, so every input is
/// computed afresh. A game played with it on and off must give the same records.
static EXACT: AtomicBool = AtomicBool::new(false);

/// `policy view every N` / `policy layout every N` (ticks; 0, the default: every reading): the
/// view's inputs (`t.view`) and the layout's (`lay_*`, `walk_pile`, `walk_granary`) are made only at
/// the first reading of each N-tick period (tick / N: with decisions every 50 and N 200, at ticks
/// 0, 200, 400, ...) and between are those of that reading ("as of the last refresh"). Only these
/// inputs are held: the mask, the placement and every other input are read at every decision.
/// Neither is a cache: `policy exact on` keeps them (it throws away what they are made from).
static VIEW_EVERY: AtomicI64 = AtomicI64::new(0);
static LAYOUT_EVERY: AtomicI64 = AtomicI64::new(0);

/// `policy dropwhy on|off` (research, off by default; changes no record): for every build drawn
/// and dropped, searched again to say why (`Stats::drops`).
static DROP_WHY: AtomicBool = AtomicBool::new(false);
const RECHECK_AFTER: i64 = 10;

/// The layout's inputs held between refreshes: (n, boxed, free, unreached), the walks from the
/// piles and the granaries per anchor slot.
type LayoutInputs = ([i64; 4], [i64; core::PLACE_ANCHORS + 1], [i64; core::PLACE_ANCHORS + 1]);

/// Whether inputs held every `n` ticks (`VIEW_EVERY`, `LAYOUT_EVERY`) are made again at `tick`:
/// always with `n` 0; else when none is held or they were made in an earlier period.
fn refresh_due(held: Option<i64>, n: i64, tick: i64) -> bool {
    n <= 0 || held != Some(tick.div_euclid(n))
}

/// Whether snapshots carry the `wealth` block (wealth.rs): `policy wealth on`.
pub fn wealth_on() -> bool {
    WEALTH.load(Ordering::Acquire)
}

/// Whether snapshots carry the `army` block (army.rs): `policy army on`.
pub fn army_on() -> bool {
    ARMY.load(Ordering::Acquire)
}
static STATE: Mutex<Option<State>> = Mutex::new(None);

struct Spec {
    space: Space,
    acts: Vec<Act>,
    texts: Vec<String>,
    names: Vec<String>,
    hash: u32,
}

struct State {
    spec: Option<Spec>,
    net: Option<Net>,
    /// The action list's tree, with a tree weights file (`core::Tree`, `core::joint`).
    tree: Option<core::Tree>,
    every: u32,
    until: u32,
    seed: u64,
    greedy: bool,
    home: i32,
    on: bool,
    record: Option<String>,
    watch: Option<String>,
    /// Skip tiles with no ground of the kind a type needs near them (`Grounds`); off only to
    /// check that it changes nothing.
    prefilter: bool,
    /// `policy layout on|off` (`Space::layout`).
    layout: bool,
    /// `policy info on|off` (`Space::info`).
    info: bool,
    /// `policy hands on|off` (`Space::hands`).
    hands: bool,
    /// `policy view on|off` (`Space::view`).
    view: bool,
    /// `policy view on ANCHOR...`: the anchors pictured (empty: all).
    pictures: Vec<usize>,
    /// `policy ground on|off` (`Space::ground`).
    ground: bool,
    /// `policy jobs on|off` (`Space::jobs`).
    jobs: bool,
    /// `policy econ9 on|off` (`Space::v9`).
    v9: bool,
    /// `policy gap N` (0..=2): a policy build keeps N free tiles from every building (`gap_ok`).
    gap: i32,
    /// `policy high off | on [TYPE...]`: None off; Some(types) on, for those build types (empty:
    /// every type): `Space::high` of the next spec.
    high: Option<Vec<i32>>,
    /// `policy force`: for the next game that makes a decision; `force_used` once a game made one
    /// with it set (it is then cleared when the next game starts).
    force: Option<core::Force>,
    force_used: bool,
    game: Game,
    stats: Stats,
}

#[derive(Default)]
struct Game {
    /// Builds whose search found no tile (`core::Failures`), the player's buildings gone so far
    /// (seen at the readings), the buildings at the last reading, the empty stockpile piles.
    fails: core::Failures,
    gone: u64,
    own_prev: Option<std::collections::BTreeSet<(i64, i32, i32)>>,
    empty_piles: i64,
    stuck: core::Stuck,
    rng: Option<Rng>,
    file: Option<std::io::BufWriter<std::fs::File>>,
    opened: bool,
    /// The player's first stockpile (home), found at the first look of the game.
    home: Option<(i32, i32)>,
    /// The nearest stone and iron tiles to home (the map's, once a game).
    ores: Option<[Option<(i32, i32)>; 2]>,
    /// Where special ground is (`Grounds`), once a game.
    grounds: Option<Grounds>,
    /// The high ground (`High`), once a game (with `high` on, once there is a keep).
    high: Option<High>,
    /// Decisions made this game (policy mode): the next one's number for `policy force`.
    decisions: u64,
    /// The gap the policy's builds keep (`core::gap_clear`): `policy gap` at the game's start,
    /// then what a `gap N` move (or plan step) set.
    gap: i32,
    /// The side and reach the policy's builds look in (`core::SIDES`, `REACHES`; 0 0: all round,
    /// from the anchor out): what a `side` / `reach` move (or plan step) set this game.
    side: i32,
    reach: i32,
    /// `policy hands on`: the second stone and iron (made once a game, as `ores`).
    ores2: Option<[Option<(i32, i32)>; 2]>,
    /// `policy view on`: the walks searched at the last change of the buildings.
    view: Option<view::Cache>,
    /// `policy layout on`: the walking searches, kept while no building record changes.
    layout: Option<layout::Cache>,
    /// `policy view` or `layout on`: what both search (`land::Searched`), for the buildings and
    /// walk bits of the last reading.
    found: Option<crate::land::Searched>,
    /// `policy dropwhy`: the tick and key of the last drop of each (type, anchor).
    last_drop: BTreeMap<(usize, usize), (i64, core::FailKey, i32, i32, i32)>,
    /// `policy dropwhy`: dropped searches to make again `RECHECK_AFTER` ticks later (due tick,
    /// type, start, side, reach, gap, why).
    recheck: Vec<(i64, i32, (i32, i32), (i32, i32), i32, &'static str)>,
    /// `policy view every N` / `layout every N`: the period (tick / N) the held inputs were made in,
    /// and those inputs (`VIEW_EVERY`).
    view_held: Option<(i64, Vec<f32>)>,
    layout_held: Option<(i64, LayoutInputs)>,
    /// `policy info on`: the decision interval (`policy every`), his last four moves (tick, kind),
    /// the tick of his last build, tax, rations and market move, the people at the last reading and
    /// the tick they last changed, the sites left by special type (with the buildings' signature).
    every: i64,
    moves: VecDeque<(i64, &'static str)>,
    last_move: [Option<i64>; 4],
    people_seen: Option<i64>,
    people_changed: Option<i64>,
    sites: Option<(u64, Vec<i64>)>,
    /// `policy until`, and the tick each of his buildings (by stamp) was first seen.
    until: i64,
    seen_at: BTreeMap<i32, i64>,
    /// Per building (stamp): the tick it was last seen go from no worker to one, and the tick it
    /// was first seen short of staff since it last had all of it (`info::Works::oldest`,
    /// `short_longest`).
    staffed_at: BTreeMap<i32, i64>,
    short_at: BTreeMap<i32, i64>,
    /// `info::squares` of the home box, and what it was made from (building records, standing
    /// trees, home).
    squares: Option<(u64, info::Squares)>,
    last: Option<(i32, i32)>,
    out: VecDeque<(Record, Option<Check>)>,
    /// Teacher: the "nothing" record of the last decision tick, written if the plan does nothing
    /// before the next.
    noop: Option<Record>,
    /// works.rs's totals by kind at each window step (`detail::keep_totals`).
    totals: VecDeque<(i64, detail::Snap)>,
    /// The base of window readings before the first step's window has passed.
    start: Option<detail::Snap>,
    /// Building sizes by type, and the map's stone tiles (x, y, 1), once a game.
    sizes: BTreeMap<i32, i64>,
    stone: Option<Vec<(i64, i64, i64)>>,
    acted: bool,
    finished: bool,
    seen: i64,
}

#[derive(Clone, Copy)]
enum Check {
    Build { kind: i64, x: i32, y: i32, due: i64 },
    Market { good: u32, sell: bool, before: i64, due: i64 },
    Sleep { kind: u32, on: bool, due: i64 },
}

impl Check {
    fn due(&self) -> i64 {
        match *self {
            Check::Build { due, .. } | Check::Market { due, .. } | Check::Sleep { due, .. } => due,
        }
    }
}

#[derive(Default)]
struct Stats {
    decisions: u64,
    /// `policy info on`: readings, their time, the sites counts made again.
    info_reads: u64,
    info_ns: u64,
    info_sites: u64,
    /// `policy view on`: its readings' time; every reading's time (`read_town`).
    view_ns: u64,
    view_parts: [u64; view::PARTS],
    /// Reading the walk bits (once a reading, for view, info and layout).
    walks_ns: u64,
    /// `land::Searched` (the walks and scans the view and layout share).
    found_ns: u64,
    /// Readings whose view or layout inputs were held (`policy view / layout every N`; one each).
    held: u64,
    read_ns: u64,
    /// `policy layout on`: readings, the ones that searched again, their time.
    layout_reads: u64,
    layout_searches: u64,
    layout_ns: u64,
    decide_ns: u64,
    max_decide_ns: u64,
    placements: u64,
    searches: u64,
    search_ns: u64,
    /// Searches that found no tile, by build type.
    failed: BTreeMap<i32, u64>,
    /// `policy dropwhy on` (research): dropped builds by (type, anchor, side, reach, gap, why,
    /// what the memory had).
    drops: BTreeMap<(i32, &'static str, i32, i32, i32, &'static str, &'static str), u64>,
    /// `policy dropwhy`: those searches made again `RECHECK_AFTER` ticks later: by why, (found, not).
    drops_later: BTreeMap<&'static str, (u64, u64)>,
    /// `policy dropwhy`: deletes drawn and dropped, by (building kind, rule, the refusal).
    delete_drops: BTreeMap<(i64, usize, String), u64>,
    skipped: u64,
    dropped: u64,
    /// Builds left out of the mask because their search is known to fail (`core::Failures`).
    known_failed: u64,
    /// Of those, left out by `drop_nowhere`; its checks (one per type it covers and decision,
    /// unless remembered) and their time.
    nowhere: u64,
    nowhere_checks: u64,
    nowhere_ns: u64,
    /// Chosen actions by kind of action, and refusals by kind and code.
    chosen: BTreeMap<&'static str, u64>,
    refused: BTreeMap<String, u64>,
    // teacher
    executed: u64,
    mapped: BTreeMap<&'static str, u64>,
    unmapped: BTreeMap<String, u64>,
    outside_mask: u64,
    exact: u64,
    off_by: u64,
    outside_home: u64,
    noops: u64,
    records: u64,
    /// Time reading the observation's detail, by group (`OBS_GROUPS`), and the readings.
    obs_ns: [u64; 6],
    /// `high` searches and those that found no tile; `policy force`: decisions forced and those
    /// where the forced action was not possible.
    high_searches: u64,
    high_failed: u64,
    forced: u64,
    force_not_possible: u64,
    reads: u64,
    error: Option<String>,
}

impl State {
    fn new() -> State {
        State {
            spec: None,
            net: None,
            tree: None,
            every: 100,
            until: 24_000,
            seed: 0,
            greedy: false,
            home: 100,
            on: false,
            record: None,
            watch: None,
            prefilter: true,
            layout: false,
            info: false,
            hands: false,
            view: false,
            pictures: Vec::new(),
            ground: false,
            jobs: false,
            v9: false,
            gap: 0,
            high: None,
            force: None,
            force_used: false,
            game: Game::default(),
            stats: Stats::default(),
        }
    }
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::new))
}

fn kind_name(a: Act) -> &'static str {
    match a {
        Act::Nothing => "nothing",
        Act::Build { .. } => "build",
        Act::Tax(_) => "tax",
        Act::Rations(_) => "rations",
        Act::Market { .. } => "market",
        Act::Sleep { .. } => "sleep",
        Act::Gap(_) => "gap",
        Act::Delete { .. } => "delete",
        Act::Make { .. } => "make",
        Act::Side(_) => "side",
        Act::Reach(_) => "reach",
    }
}

/// The side or reach of later builds (a move, a plan step). Builds remembered to find no tile are
/// forgotten (another side or reach may find one).
fn set_zone(game: &mut Game, side: i32, reach: i32) {
    if (game.side, game.reach) != (side, reach) {
        (game.side, game.reach) = (side, reach);
        game.fails = core::Failures::default();
    }
}

/// A plan's `side S` step (game thread).
pub fn plan_side(n: i32) {
    with(|s| {
        let r = s.game.reach;
        set_zone(&mut s.game, n, r)
    });
}

/// A plan's `reach R` step (game thread).
pub fn plan_reach(n: i32) {
    with(|s| {
        let d = s.game.side;
        set_zone(&mut s.game, d, n)
    });
}

/// The game's gap from now (a `gap` move, a plan's `gap` step, `policy gap`). Builds remembered
/// to find no tile under another gap are forgotten (a smaller gap may find one).
fn set_gap(game: &mut Game, n: i32) {
    if game.gap != n {
        game.gap = n;
        game.fails = core::Failures::default();
    }
}

/// A plan's `gap N` step (game thread).
pub fn plan_gap(n: i32) {
    with(|s| set_gap(&mut s.game, n));
}

/// A new game: forget the last one (its records are written and closed). A `policy force` that a
/// game has used (it made decisions) is cleared.
pub fn new_game() {
    with(|s| {
        finish(s);
        if s.force_used {
            (s.force, s.force_used) = (None, false);
        }
        s.game = Game { gap: s.gap, ..Game::default() };
        s.stats = Stats { error: s.stats.error.take(), ..Stats::default() };
    });
}

fn w16(a: u32) -> i64 {
    unsafe { (a as *const i16).read_unaligned() as i64 }
}

/// The player's buildings: (kind, x, y), in record order.
fn own(l: &Layout, player: u32) -> Vec<(i64, i32, i32)> {
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    (1..=last)
        .map(|id| l.buildings + id * l.building_stride)
        .filter(|&r| w16(r + l.building.owner) == player as i64)
        .map(|r| (w16(r + l.building.kind), w16(r + l.building.x) as i32, w16(r + l.building.y) as i32))
        .collect()
}

/// The player's buildings: (record id, kind, x, y), in record order.
fn own_ids(l: &Layout, player: u32) -> Vec<(i64, i64, i32, i32)> {
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    (1..=last)
        .map(|id| (id, l.buildings + id * l.building_stride))
        .filter(|&(_, r)| w16(r + l.building.owner) == player as i64)
        .map(|(id, r)| (id as i64, w16(r + l.building.kind), w16(r + l.building.x) as i32, w16(r + l.building.y) as i32))
        .collect()
}

/// A tile as `core::under` reads it: off the map None, else the building record on it and whether
/// it is stone (`land::F_STONE`), iron (`F_IRON`), farm ground (ground 16 oasis or 128 grass, as
/// `Grounds`). Game thread.
fn ground_at(x: i32, y: i32) -> Option<(i64, [bool; 3])> {
    use crate::land;
    land::on_map(x, y).then(|| {
        let (f, g) = (land::flags(x, y) as u32, land::ground(x, y));
        (land::building_at(x, y), [f & land::F_STONE != 0, f & land::F_IRON != 0, g == 16 || g == 128])
    })
}

/// `policy ground show`: what `core::under` reads now, for checking against the game. Per type
/// of the spec: its buildings and the tiles counted under them (all, stone, iron, farm) and the
/// three inputs; per building of those kinds: id, kind, x, y, the tiles counted, the map's tiles
/// of its record in the square of its side from (x, y) (the footprint's top-left corner) and in
/// the whole window looked in, stone, iron, farm. Game thread.
fn ground_show(l: &Layout, player: u32, sp: &Space) -> String {
    let recs = own_ids(l, player);
    let any = |x: i32, y: i32| ground_at(x, y).map(|(b, _)| (b, [true; 3]));
    let u = core::under(sp, &recs, ground_at);
    let tiles = core::under(sp, &recs, any);
    let t = Town { under: u.clone(), ..Town::default() };
    let values = core::ground_values(sp, &t);
    let names = core::ground_names(sp);
    let types = sp.types.iter().enumerate().map(|(i, ty)| {
        let n = recs.iter().filter(|r| r.1 == ty.1).count() as i64;
        Obj::new().int("type", ty.0 as i64).int("kind", ty.1).int("size", sp.sizes.get(i).copied().unwrap_or(0) as i64).int("buildings", n).int("tiles", tiles[i][0])
            .int("stone", u[i][0]).int("iron", u[i][1]).int("farm", u[i][2]).finish()
    });
    let mut rows = Vec::new();
    for &r in &recs {
        let Some(i) = sp.types.iter().position(|ty| ty.1 == r.1) else { continue };
        let side = sp.types.iter().enumerate().filter(|(_, ty)| ty.1 == r.1).map(|(j, _)| sp.sizes.get(j).copied().unwrap_or(1).max(1)).max().unwrap_or(1);
        let one = core::under(sp, &[r], ground_at)[i];
        let all = core::under(sp, &[r], any)[i][0];
        let mine = |u: i32, v: i32| ground_at(u, v).is_some_and(|a| a.0 == r.0) as i64;
        let square: i64 = (r.3..r.3 + side).map(|v| (r.2..r.2 + side).map(|u| mine(u, v)).sum::<i64>()).sum();
        let window: i64 = (r.3 - side + 1..r.3 + side).map(|v| (r.2 - side + 1..r.2 + side).map(|u| mine(u, v)).sum::<i64>()).sum();
        rows.push(format!("[{},{},{},{},{all},{square},{window},{},{},{}]", r.0, r.1, r.2, r.3, one[0], one[1], one[2]));
    }
    Obj::new()
        .bool("ok", true)
        .bool("on", sp.ground)
        .raw("caps", &array(core::UNDER_CAPS.iter().map(|c| c.to_string())))
        .raw("types", &array(types))
        .raw("inputs", &names.iter().zip(&values).fold(Obj::new(), |o, (n, v)| o.raw(n, &v.to_string())).finish())
        .raw("buildings_cols", &array(["id", "kind", "x", "y", "tiles", "in_square", "in_window", "stone", "iron", "farm"].iter().map(|c| string(c))))
        .raw("buildings", &array(rows))
        .finish()
}

/// Room in the stockpile for each good (by the game's good id; 32 ids): the room left on the
/// piles that hold it, plus a lot for every good when a pile is empty; and the empty piles.
fn pile_room(l: &Layout, player: u32) -> ([i64; 32], i64) {
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    let (mut room, mut empty, mut n_empty) = ([0i64; 32], false, 0);
    for id in 1..=last {
        let r = l.buildings + id * l.building_stride;
        if w16(r + l.building.owner) != player as i64 || w16(r + l.building.kind) != PILE {
            continue;
        }
        let (n, cap, good) = (w16(r + PILE_AMOUNT), w16(r + PILE_ROOM), w16(r + PILE_GOOD));
        if n <= 0 {
            empty = true;
            n_empty += 1;
        } else if (0..32).contains(&good) {
            room[good as usize] += (cap - n).max(0);
        }
    }
    if empty {
        room.iter_mut().for_each(|v| *v += 1_000_000);
    }
    (room, n_empty)
}

/// The game refuses a new stockpile, wherever it goes (reason 0, no message), while this many of
/// the player's stockpile piles are empty (amount 0); one with any goods on it counts as used,
/// however much room it has left. Found 2026-12-09 by setting pile amounts in place and asking the
/// placement check at a tile beside a stockpile: 12 stockpiles (48 piles), 35 empty: refused; 3
/// piles given goods (32 empty): refused; 4 (31 empty): allowed, whether each got 1 unit or was
/// filled; emptied again: refused. 1 stockpile (4 piles), all 4 empty: allowed. So it is a count
/// of empty piles, not a share and not room ("keep room for goods" in the player's words); not
/// checked: whether granaries or other players' piles count.
pub const EMPTY_PILES_WALL: i64 = 32;

fn d2(a: (i32, i32), b: (i32, i32)) -> i64 {
    let (dx, dy) = ((a.0 - b.0) as i64, (a.1 - b.1) as i64);
    dx * dx + dy * dy
}

fn nearest(to: (i32, i32), it: impl Iterator<Item = (i32, i32)>) -> Option<(i32, i32)> {
    it.fold(None, |best: Option<(i32, i32)>, p| match best {
        Some(b) if d2(b, to) <= d2(p, to) => best,
        _ => Some(p),
    })
}

/// The anchors' tiles (all but `same`, which depends on the type; `high` only with it on).
type Anchors = [Option<(i32, i32)>; N_ANCHORS];

/// Read the town: the numbers for the mask and the observation, and where the anchors are.
/// Game thread. The same code for policy and teacher.
fn read_town(l: &Layout, player: u32, spec: &Spec, game: &mut Game, r_home: i32, stats: &mut Stats) -> (Town, Anchors, Vec<(i64, i32, i32)>) {
    let t0 = Instant::now();
    let r = read_town_now(l, player, spec, game, r_home, stats);
    stats.read_ns += t0.elapsed().as_nanos() as u64;
    r
}

fn read_town_now(l: &Layout, player: u32, spec: &Spec, game: &mut Game, r_home: i32, stats: &mut Stats) -> (Town, Anchors, Vec<(i64, i32, i32)>) {
    let sp = &spec.space;
    if EXACT.load(Ordering::Acquire) {
        (game.layout, game.sites, game.squares, game.view, game.found) = (None, None, None, None, None);
    }
    let trees: Vec<(i32, i32)> = crate::nature::standing().into_iter().map(|(x, y)| (x as i32, y as i32)).collect();
    let b = own(l, player);
    // (Buildings gone since the last reading: a remembered failed search depends on it.)
    let now: std::collections::BTreeSet<(i64, i32, i32)> = b.iter().copied().collect();
    if let Some(prev) = game.own_prev.as_ref() {
        game.gone += prev.difference(&now).count() as u64;
    }
    game.own_prev = Some(now);
    let (room, empty_piles) = pile_room(l, player);
    game.empty_piles = empty_piles;
    let first = |k: i64| b.iter().find(|r| r.0 == k).map(|r| (r.1, r.2));
    let pile = first(PILE);
    let keep = first(KEEP);
    if game.home.is_none() {
        game.home = pile.or(keep);
    }
    let home = game.home.unwrap_or((200, 200));
    let mut anchors: Anchors = [None; N_ANCHORS];
    anchors[core::A_KEEP] = keep;
    anchors[core::A_PILE] = pile;
    anchors[core::A_GRANARY] = first(GRANARY);
    anchors[core::A_TREES] = nearest(home, trees.iter().copied());
    let ores = *game.ores.get_or_insert_with(|| {
        let (mut stone, mut iron) = (Vec::new(), Vec::new());
        for y in 0..crate::land::SIZE {
            for x in 0..crate::land::SIZE {
                if crate::land::on_map(x, y) {
                    let f = crate::land::flags(x, y) as u32;
                    if f & crate::land::F_STONE != 0 {
                        stone.push((x, y));
                    }
                    if f & crate::land::F_IRON != 0 {
                        iron.push((x, y));
                    }
                }
            }
        }
        [nearest(home, stone.into_iter()), nearest(home, iron.into_iter())]
    });
    anchors[core::A_STONE] = ores[0];
    anchors[core::A_IRON] = ores[1];
    anchors[core::A_LAST] = game.last;
    if sp.has_high() {
        if game.high.is_none() && keep.is_some() {
            game.high = Some(High::read(l, player, home));
        }
        anchors[A_HIGH] = game.high.as_ref().and_then(|h| h.tiles.first().copied());
    }
    KEEP_OFF.with(|k| *k.borrow_mut() = if sp.v9 { game.high.as_ref().map(|h| h.on.clone()) } else { None });
    if sp.hands {
        let g = core::groves(&trees, home, anchors[core::A_TREES]);
        anchors[core::A_TREES2] = g.first().copied();
        anchors[core::A_TREES3] = g.get(1).copied();
        let ores2 = *game.ores2.get_or_insert_with(|| {
            let (mut stone, mut iron) = (Vec::new(), Vec::new());
            for y in 0..crate::land::SIZE {
                for x in 0..crate::land::SIZE {
                    if crate::land::on_map(x, y) {
                        let f = crate::land::flags(x, y) as u32;
                        if f & crate::land::F_STONE != 0 {
                            stone.push((x, y));
                        }
                        if f & crate::land::F_IRON != 0 {
                            iron.push((x, y));
                        }
                    }
                }
            }
            [core::second_patch(&stone, home), core::second_patch(&iron, home)]
        });
        anchors[core::A_STONE2] = ores2[0];
        anchors[core::A_IRON2] = ores2[1];
    }

    let mut kinds: BTreeMap<i64, i64> = BTreeMap::new();
    for r in &b {
        *kinds.entry(r.0).or_insert(0) += 1;
    }
    let flag = |kind: i64| {
        (0..l.sleep_kinds as i64).contains(&kind)
            && l.addr(player, l.sleep_flags + kind as u32).and_then(|a| Ty::U8.read(a)) == Some(1)
    };
    let afford = |ty: i32| unsafe {
        let f: unsafe extern "thiscall" fn(u32, i32, i32, i32) -> i32 = std::mem::transmute(l.fn_can_afford as usize);
        f(l.costs, ty, player as i32, 0) != 0
    };
    let field = |off: u32| l.addr(player, off).and_then(|a| Ty::I32.read(a)).unwrap_or(0);
    let look = |w: What| crate::schedule::look(l, player, w).unwrap_or(0);
    let report = crate::server::popularity_json(l, player).unwrap_or_default();
    let line = |n: &str| crate::schedule::report_value_pub(&report, n).unwrap_or(0);
    let price = |id: u32, off: u32| Ty::I32.read(l.prices + id * 8 + off).unwrap_or(0);
    let mut t = Town {
        tick: Ty::I32.read(l.tick).unwrap_or(0),
        gold: crate::server::stock(l, player, l.good_gold).0,
        people: look(What::People),
        housing: look(What::Housing),
        idle: look(What::Idle),
        popularity: look(What::Popularity),
        lines: [line("food"), line("tax"), line("crowding"), line("fear"), line("religion"), line("ale")],
        tax: field(l.tax),
        rations: field(l.rations),
        work_speed: line("work_speed"),
        food_months: crate::econ::look(l, player, "food_months").unwrap_or(9999),
        jobs: look(What::Jobs),
        jobs_open: look(What::JobsOpen),
        stock: sp.goods.iter().map(|g| crate::server::stock(l, player, g.1).1).collect(),
        buy5: sp.goods.iter().map(|g| price(g.1, 0)).collect(),
        sell5: sp.goods.iter().map(|g| price(g.1, 4)).collect(),
        afford: sp.types.iter().map(|t| afford(t.0)).collect(),
        built: sp.types.iter().map(|t| kinds.get(&t.1).copied().unwrap_or(0)).collect(),
        asleep: sp.types.iter().map(|t| flag(t.1)).collect(),
        sleep_works: sp.sleep.iter().map(|&k| crate::actions::takes_workers(l, k) == Some(true)).collect(),
        sleep_have: sp.sleep.iter().map(|&k| kinds.get(&(k as i64)).is_some_and(|&n| n > 0)).collect(),
        sleep_on: sp.sleep.iter().map(|&k| flag(k as i64)).collect(),
        anchors: std::array::from_fn(|i| anchors[i].is_some()),
        market: kinds.get(&(l.market_kind as i64)).is_some_and(|&n| n > 0),
        granary: anchors[core::A_GRANARY].is_some(),
        granary_room: look(What::GranaryRoom),
        pile_room: sp.goods.iter().map(|g| room.get(g.1 as usize).copied().unwrap_or(0)).collect(),
        wall: sp.types.iter().map(|t| t.1 == PILE && empty_piles >= EMPTY_PILES_WALL).collect(),
        one_only: {
            let market = kinds.get(&(l.market_kind as i64)).is_some_and(|&n| n > 0);
            sp.types.iter().map(|t| t.1 == l.market_kind as i64 && market).collect()
        },
        armory_room: look(What::ArmoryRoom),
        goods: sp.goods.iter().map(|g| g.1).collect(),
        ..Town::default()
    };
    if sp.hands {
        let picks = crate::hands::picks(l, player);
        // (A delete is offered only when the game's delete tool takes the building its rule picks:
        // the check the draw makes, made here so that no delete is drawn and dropped; once per
        // building picked.)
        let mut ok: BTreeMap<u32, bool> = BTreeMap::new();
        let mut deletable = |id: u32| *ok.entry(id).or_insert_with(|| crate::actions::delete_check(l, id).is_ok());
        t.del_ok = sp.types.iter().map(|ty| picks.get(&ty.1).map_or([false; 4], |p| p.map(|x| x.is_some_and(&mut deletable)))).collect();
        t.make_now = sp
            .types
            .iter()
            .map(|ty| {
                let now = crate::hands::making(ty.1);
                crate::hands::products(ty.1).iter().position(|&g| Some(g) == now).unwrap_or(0)
            })
            .collect();
        (t.side_now, t.reach_now) = (game.side as i64, game.reach as i64);
    }
    detail::read(l, player, sp, game, r_home, &anchors, &trees, &mut t, stats);
    if sp.army {
        let a = crate::army::read(l, player);
        (t.army_post, t.army_idle, t.army_people, t.army_archers) = (a.post, a.idle, a.people, a.archers);
    }
    if sp.wealth {
        t.wealth_goods = crate::wealth::read(l, player).goods;
    }
    if sp.ground {
        t.under = core::under(sp, &own_ids(l, player), ground_at);
    }
    if sp.jobs {
        t.open_jobs = open_jobs(l, player);
    }
    if sp.v9 {
        // (Jobs the game leaves open are not in the queue: `core::Stuck`.)
        let open = open_by_building(l, player);
        let (ready, _, _) = crate::people::peasants(l, player as i64);
        game.stuck.note(t.tick, ready, &open.iter().map(|o| (o.0, o.2)).collect::<Vec<_>>());
        let mut by: std::collections::BTreeMap<i64, i64> = std::collections::BTreeMap::new();
        for &(b, kind, n) in &open {
            *by.entry(kind).or_insert(0) += n - game.stuck.of(b);
        }
        t.open_jobs = by.into_iter().filter(|o| o.1 > 0).collect();
        t.more.chain = crate::stages::read(l, player);
        let cut = crate::hands::cut_off(l, player);
        t.more.cut_off = sp.types.iter().map(|ty| cut.get(&ty.1).copied().unwrap_or(0)).collect();
        t.more.stuck = game.stuck.jobs.values().sum();
    }
    // The walk bits, read once for the view, info and layout (each keeps what it searched until
    // the buildings or these change).
    // (`policy view / layout every N`: made at this reading, or held from an earlier one.)
    let (view_every, layout_every) = (VIEW_EVERY.load(Ordering::Acquire), LAYOUT_EVERY.load(Ordering::Acquire));
    let view_now = sp.view && refresh_due(game.view_held.as_ref().map(|h| h.0), view_every, t.tick);
    let layout_now = sp.layout && refresh_due(game.layout_held.as_ref().map(|h| h.0), layout_every, t.tick);
    let t0 = Instant::now();
    let walks = (view_now || sp.info || layout_now).then(crate::land::Walks::read);
    stats.walks_ns += t0.elapsed().as_nanos() as u64;
    // (What the view and layout both search: made again when the buildings or walk bits change.)
    let key = walks.as_ref().filter(|_| view_now || layout_now).map(|w| (layout::signature(l), w.key()));
    if let (Some(key), Some(walks)) = (key, &walks) {
        let t0 = Instant::now();
        crate::land::Searched::refresh(&mut game.found, l, player as i64, key, walks, layout_now, view_now);
        stats.found_ns += t0.elapsed().as_nanos() as u64;
    }
    if let (true, Some(walks), Some(key)) = (view_now, &walks, key) {
        let t0 = Instant::now();
        let found = game.found.as_ref().expect("made above");
        view::read(l, player, sp, &mut game.view, key, walks, found, &anchors, &trees, &mut t, &mut stats.view_parts);
        stats.view_ns += t0.elapsed().as_nanos() as u64;
        if view_every > 0 {
            game.view_held = Some((t.tick.div_euclid(view_every), t.view.clone()));
        }
    } else if sp.view {
        t.view = game.view_held.as_ref().expect("made at an earlier reading").1.clone();
        stats.held += 1;
    }
    if let (true, Some(walks)) = (sp.info, &walks) {
        let t0 = Instant::now();
        read_info(l, player, sp, game, r_home, &b, &mut t, stats);
        read_more(l, player, sp, game, r_home, &anchors, &mut t, walks);
        stats.info_ns += t0.elapsed().as_nanos() as u64;
        stats.info_reads += 1;
    }
    if sp.layout {
        t.gap_now = game.gap as i64;
    }
    if let (true, Some(walks)) = (layout_now, &walks) {
        let t0 = Instant::now();
        let found = game.found.as_ref().expect("made above");
        stats.layout_searches += layout::read(l, player, &anchors, &mut game.layout, &mut t, walks, found) as u64;
        stats.layout_ns += t0.elapsed().as_nanos() as u64;
        stats.layout_reads += 1;
        if layout_every > 0 {
            let held = ([t.lay_n, t.lay_boxed, t.lay_free, t.lay_unreached], t.walk_pile, t.walk_granary);
            game.layout_held = Some((t.tick.div_euclid(layout_every), held));
        }
    } else if sp.layout {
        let ([n, boxed, free, unreached], pile, granary) = game.layout_held.as_ref().expect("made at an earlier reading").1;
        (t.lay_n, t.lay_boxed, t.lay_free, t.lay_unreached, t.walk_pile, t.walk_granary) = (n, boxed, free, unreached, pile, granary);
        stats.held += 1;
    }
    stats.reads += 1;
    (t, anchors, b)
}

/// The observation, made after the mask: with `policy info` on, what the mask allows is an input
/// (`info::note_mask`). Neither depends on the other otherwise.
fn observe_masked(sp: &Space, acts: &[Act], mask: &[bool], town: &mut Town) -> Vec<f32> {
    if sp.info {
        info::note_mask(sp, acts, mask, town);
    }
    core::observe(sp, town)
}

/// A move made at `tick` (policy or plan; not `nothing`): the info memory.
fn moved(game: &mut Game, a: Act, tick: i64) {
    let kind = core::act_kind(a);
    if kind == "nothing" {
        return;
    }
    game.moves.push_front((tick, kind));
    game.moves.truncate(4);
    let slot = match a {
        Act::Build { .. } => Some(0),
        Act::Tax(_) => Some(1),
        Act::Rations(_) => Some(2),
        Act::Market { .. } => Some(3),
        _ => None,
    };
    if let Some(k) = slot {
        game.last_move[k] = Some(tick);
    }
}

/// The `policy info` inputs but the window's flows (`detail::read`): sites left, the tax and
/// rations tables, popularity, the memory. Game thread.
#[allow(clippy::too_many_arguments)]
fn read_info(l: &Layout, player: u32, sp: &Space, game: &mut Game, r_home: i32, b: &[(i64, i32, i32)], t: &mut Town, stats: &mut Stats) {
    let (people, food, kinds, pop, total) = crate::econ::info(l, player);
    (t.info_people, t.food, t.food_kinds, t.pop_exact, t.pop_total) = (people, food, kinds, pop, total);
    t.tax_pop = (0..core::TAX_LEVELS as usize).map(crate::econ::tax_pop).collect();
    t.tax_gold10 = (0..core::TAX_LEVELS as usize).map(crate::econ::tax_gold10).collect();
    // The memory, in units of 100 ticks (one decision at `policy every 100`; the same reading
    // whatever `every` is).
    let every = 100;
    let since = |at: Option<i64>| at.map(|x| (t.tick - x) / every);
    if game.people_seen != Some(t.people) {
        if game.people_seen.is_some() {
            game.people_changed = Some(t.tick);
        }
        game.people_seen = Some(t.people);
    }
    for (k, m) in t.moves.iter_mut().enumerate() {
        *m = game.moves.get(k).map(|&(at, kind)| (kind, (t.tick - at) / every));
    }
    t.since = [since(game.last_move[0]), since(game.last_move[1]), since(game.last_move[2]), since(game.last_move[3]), since(game.people_changed)];
    // Sites left at home per special type, counted at every reading: the game's placement check
    // also answers differently with no building record changed (seen with `policy exact` at
    // `policy every 50`: a quarry site refused, then allowed, under one key), and counting costs
    // about 0.5 ms.
    let Some(home) = game.home else {
        t.sites = vec![0; core::special_types(sp).len()];
        return;
    };
    let sig = layout::signature(l) ^ (game.gap as u64).wrapping_mul(0x9E3779B97F4A7C15);
    {
        let grounds = game.grounds.get_or_insert_with(Grounds::read);
        let counts = core::special_types(sp).iter().map(|&i| count_sites(l, player, sp.types[i].0, home, r_home, grounds, b, game.gap)).collect();
        game.sites = Some((sig, counts));
        stats.info_sites += 1;
    }
    t.sites = game.sites.as_ref().map(|c| c.1.clone()).unwrap_or_default();
}

/// The second part of the info inputs (`info::More`) but the mask's (`info::note_mask`) and the
/// window's (`detail::read`). Game thread.
/// (building stamp, kind, open jobs) of the player's awake buildings that are short of workers.
fn open_by_building(l: &Layout, player: u32) -> Vec<(i64, i64, i64)> {
    use crate::building::{read as field, Field};
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    let mut v = Vec::new();
    for id in 1..=last {
        let r = l.buildings + id * l.building_stride;
        if w16(r + l.building.owner) != player as i64 {
            continue;
        }
        let (kind, need, have) = (w16(r + l.building.kind), w16(r + l.building.workers_need), w16(r + l.building.workers_have));
        if need > have && field(l, id, Field::Asleep) == 0 {
            v.push((Ty::I32.read(r + l.building.stamp).unwrap_or(0) as i64, kind, need - have));
        }
    }
    v
}

/// (kind, open jobs) of the player's awake buildings that are short of workers, summed by kind.
fn open_jobs(l: &Layout, player: u32) -> Vec<(i64, i64)> {
    use crate::building::{read as field, Field};
    let mut by: std::collections::BTreeMap<i64, i64> = std::collections::BTreeMap::new();
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    for id in 1..=last {
        let r = l.buildings + id * l.building_stride;
        if w16(r + l.building.owner) != player as i64 {
            continue;
        }
        let (kind, need, have) = (w16(r + l.building.kind), w16(r + l.building.workers_need), w16(r + l.building.workers_have));
        if need > have && field(l, id, Field::Asleep) == 0 {
            *by.entry(kind).or_insert(0) += need - have;
        }
    }
    by.into_iter().collect()
}

fn read_more(l: &Layout, player: u32, sp: &Space, game: &mut Game, r_home: i32, anchors: &Anchors, t: &mut Town, walks: &crate::land::Walks) {
    use crate::building::{read as field, Field};
    let m = &mut t.more;
    let goods: Vec<u32> = sp.goods.iter().map(|g| g.1).collect();
    let (room, _) = pile_room(l, player);
    m.store_room = goods.iter().map(|&g| room.get(g as usize).map_or(0, |&r| r % 1_000_000)).collect();
    (m.piles_empty, m.granary_room, m.armory_room) = (game.empty_piles, t.granary_room, t.armory_room);
    m.pending = goods.iter().map(|&g| l.addr(player, l.goods_pending + 4 * g).and_then(|a| Ty::I32.read(a)).unwrap_or(0)).collect();
    let pf = l.popularity;
    let read = |off: u32| l.addr(player, off).and_then(|a| Ty::I32.read(a)).unwrap_or(0);
    (m.religion, m.inns, m.good_things, m.bad_things) = (read(pf.religion), read(pf.inns), read(pf.good_things), read(pf.bad_things));
    // (The game's own ale coverage, as its report shows it: `popularity`'s.)
    m.ale_game = crate::server::report(l, player, "ale_coverage").unwrap_or(0);
    (m.housing, m.jobs, m.until) = (t.housing, t.jobs, game.until);
    m.animals = crate::nature::animal_count(l);
    m.norush_left = Ty::I32.read(l.norush_left).unwrap_or(0);
    m.idle_longest = t.idle_longest;
    m.own10 = t.own10;
    let name_id = |n: &str| l.goods.iter().find(|g| g.name == n).map(|g| g.id);
    for (k, n) in ["wood", "stone", "iron", "pitch"].iter().enumerate() {
        m.have[k] = name_id(n).map_or(0, |g| crate::server::stock(l, player, g).1);
    }
    m.have[4] = t.gold;
    // His buildings: what lies at them, who works, crops, drink, sleepers.
    let wt = info::work_types(sp);
    m.works = vec![info::Works::default(); wt.len()];
    m.at_sites = vec![0; goods.len()];
    let (mut inns_dry, mut drink, mut asleep_jobs) = (0, 0, 0);
    let (mut inns_all, mut drink_serving, mut drink_least) = (0i64, 0i64, None::<i64>);
    let mut crops = [(0f32, 0f32, 0i64); 2];
    let mut lasts: Vec<i64> = vec![0; wt.len()];
    let stone = name_id("stone");
    let now = t.tick;
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    for id in 1..=last {
        let r = l.buildings + id * l.building_stride;
        if w16(r + l.building.owner) != player as i64 {
            continue;
        }
        let (kind, need, have) = (w16(r + l.building.kind), w16(r + l.building.workers_need), w16(r + l.building.workers_have));
        if need <= 0 {
            continue;
        }
        let stamp = Ty::I32.read(r + l.building.stamp).unwrap_or(0) as i32;
        for (g, &gid) in goods.iter().enumerate() {
            m.at_sites[g] += field(l, id, Field::Held(gid)).max(0);
        }
        if kind == 20 {
            if let Some(g) = stone.and_then(|s| goods.iter().position(|&x| x == s)) {
                m.at_sites[g] += field(l, id, Field::Waiting).max(0);
            }
        }
        let sleeping = field(l, id, Field::Asleep) != 0;
        if sleeping {
            asleep_jobs += need;
        }
        if kind == 22 {
            let d = field(l, id, Field::Drink);
            drink += d.max(0);
            inns_dry += (d <= 1) as i64;
            inns_all += 1;
            if !sleeping && have > 0 {
                drink_serving += d.max(0);
                drink_least = Some(drink_least.map_or(d.max(0), |x: i64| x.min(d.max(0))));
            }
        }
        if let Some(k) = info::CROPS.iter().position(|c| c.0 == kind) {
            crops[k].0 += field(l, id, Field::Crop) as f32 / info::CROPS[k].1;
            crops[k].1 += (field(l, id, Field::Phase) == 2) as u8 as f32;
            crops[k].2 += 1;
        }
        let Some(j) = wt.iter().position(|&i| sp.types[i].1 == kind) else { continue };
        let seen = *game.seen_at.entry(stamp).or_insert(now);
        let w = &mut m.works[j];
        let working = field(l, id, Field::Working) != 0;
        w.n += 1;
        w.working += working as i64;
        // Short of input (work_states.md §3): staffed, awake, not working, nothing made waiting,
        // and its input slot short of one job (the mill and bakery have no slot).
        if let Some(&(_, slot, need)) = info::PROCESSING.iter().find(|p| p.0 == kind) {
            let short = slot.map_or(true, |g| field(l, id, Field::Held(g)) < need);
            w.starved += (have > 0 && !working && !sleeping && short && field(l, id, Field::Waiting) == 0) as i64;
        }
        let (delivered, _) = crate::works::done(stamp);
        w.delivered += delivered;
        w.age += now - seen;
        w.never += (delivered == 0) as i64;
        w.youngest = if w.n == 1 { now - seen } else { w.youngest.min(now - seen) };
        if have > 0 {
            let since = *game.staffed_at.entry(stamp).or_insert(now);
            if !sleeping {
                w.oldest = w.oldest.max(now - since.max(crate::works::last(stamp)));
            }
        } else {
            game.staffed_at.remove(&stamp);
        }
        if have < need {
            let since = *game.short_at.entry(stamp).or_insert(now);
            if !sleeping {
                w.short_longest = w.short_longest.max(now - since);
            }
        } else {
            game.short_at.remove(&stamp);
        }
        lasts[j] = lasts[j].max(crate::works::last(stamp));
    }
    for (j, w) in m.works.iter_mut().enumerate() {
        w.since = (lasts[j] > 0).then(|| now - lasts[j]);
    }
    (m.inns_dry, m.drink, m.jobs_asleep) = (inns_dry, drink, asleep_jobs);
    (m.inns_all, m.drink_serving, m.drink_least) = (inns_all, drink_serving, drink_least.unwrap_or(0));
    (m.ready, m.coming, m.taken) = crate::people::peasants(l, player as i64);
    for k in 0..2 {
        let n = crops[k].2.max(1) as f32;
        m.crops[k] = (crops[k].0 / n, crops[k].1 / n);
    }
    // The largest free square near each anchor with a point.
    let home = game.home.unwrap_or((200, 200));
    let mut points: Vec<Option<(i32, i32)>> = anchors[..core::PLACE_ANCHORS].to_vec();
    if sp.hands {
        points.extend(MORE_ANCHORS.iter().map(|&a| anchors[a]));
    }
    // (Free: on the map, walkable, no building, no standing tree, not stone or iron ground. Made
    // again only when one of those changes: the buildings, the walk bits, the trees.)
    let standing = crate::nature::standing();
    let mut key = layout::signature(l) ^ walks.key().rotate_left(29) ^ ((home.0 as u64) << 40) ^ ((home.1 as u64) << 50) ^ r_home as u64;
    for &(x, y) in &standing {
        key = (key ^ (x as u64 * 400 + y as u64)).wrapping_mul(0x100000001b3);
    }
    if game.squares.as_ref().is_none_or(|c| c.0 != key) {
        let trees: std::collections::HashSet<(i64, i64)> = standing.into_iter().collect();
        let rock = crate::land::F_STONE | crate::land::F_IRON;
        let free = |x: i32, y: i32| {
            crate::land::on_map(x, y)
                && crate::land::building_at(x, y) == 0
                && crate::land::walk(x, y) != 0
                && crate::land::flags(x, y) as u32 & rock == 0
                && !trees.contains(&(x as i64, y as i64))
        };
        game.squares = Some((key, info::squares(home, r_home, free)));
    }
    let rooms = info::rooms(&game.squares.as_ref().expect("made above").1, NEAR, &points);
    for (a, r) in rooms.into_iter().enumerate() {
        match a.checked_sub(core::PLACE_ANCHORS) {
            None => m.room[a] = r,
            Some(k) => t.more_anchor[k][4] = r,
        }
    }
}

/// How many more buildings of special-ground type `ty` could stand at home now: its ground's
/// sites in the home box nearest home first, each taken when it is free of buildings (and of the
/// policy's gap), the game allows it (`placement`) and it does not overlap one taken before; at
/// most `core::SITES_CAP`. Game thread.
#[allow(clippy::too_many_arguments)]
fn count_sites(l: &Layout, player: u32, ty: i32, home: (i32, i32), r_home: i32, grounds: &Grounds, b: &[(i64, i32, i32)], gap: i32) -> i64 {
    let size = unsafe {
        let size_of: unsafe extern "thiscall" fn(u32, i32) -> i32 = std::mem::transmute(l.fn_building_size as usize);
        size_of(l.map, ty).max(1)
    };
    let gap = gap_for(ty, b, gap);
    let area = home_box(home, r_home);
    let sites = grounds.sites(ty, size, area);
    let mut order: Vec<(i32, i32, i32)> = sites.iter().map(|&(x, y)| ((x - home.0).abs().max((y - home.1).abs()), y, x)).collect();
    order.sort_unstable();
    let free = |x: i32, y: i32| (y..y + size).all(|v| (x..x + size).all(|u| crate::land::on_map(u, v) && crate::land::building_at(u, v) == 0));
    let mut taken: Vec<(i32, i32)> = Vec::new();
    for (_, y, x) in order {
        if taken.len() as i64 >= core::SITES_CAP {
            break;
        }
        if taken.iter().any(|&(u, v)| (u - x).abs() < size && (v - y).abs() < size) || !free(x, y) || !gap_ok(x, y, size, gap) {
            continue;
        }
        if let Ok(Placement::Allowed(_)) = unsafe { placement(l, player as i32, ty, x, y) } {
            taken.push((x, y));
        }
    }
    taken.len() as i64
}

/// Where a build of type index `t` with `anchor` starts looking.
fn anchor_at(sp: &Space, anchors: &Anchors, b: &[(i64, i32, i32)], home: (i32, i32), t: usize, anchor: usize) -> Option<(i32, i32)> {
    if anchor == core::A_SAME {
        let kind = sp.types[t].1;
        nearest(home, b.iter().filter(|r| r.0 == kind).map(|r| (r.1, r.2)))
    } else {
        anchors[anchor]
    }
}

/// Tiles of special ground, for the types that need it: a quarry's footprint holds stone
/// (`land::F_STONE`), an iron mine's iron (`F_IRON`), a farm's (wheat, hops, apples, dairy) oasis
/// or grass (ground 16 or 128); which tiles that leaves: `fits`. Summed-area tables over the map,
/// made once a game.
pub struct Grounds {
    sat: [Vec<i32>; 3],
    /// Per (type, home box): the tiles of home where the type's ground lets it stand (`fits`), by
    /// y then x; made the first time the type is looked for. Whether a building stands there is
    /// looked up each time (the map's building tiles), so the lists stay right as buildings come
    /// and go.
    sites: std::cell::RefCell<Sites>,
}

type Sites = BTreeMap<(i32, (i32, i32, i32, i32)), std::sync::Arc<Vec<(i32, i32)>>>;

/// Above this many tiles of its ground in home a type is looked for in rings, as an ordinary one
/// (out to all of home): sorting a long list each time costs more than the rings, which stop at
/// the first allowed tile, and ground that plentiful is seldom all taken.
const SITES_MAX: usize = 2000;

const SAT_N: usize = crate::land::SIZE as usize + 1;

/// Types placed only touching one of their own kind: (type, kind, whether the first may go
/// anywhere). A stockpile always touches one (the start's); a granary and an armoury once there is
/// one ("Needs to be placed adjacent to the armory."; measured 2026-12-09 round an armoury: the
/// same edge rule as a stockpile's, 28 of 28 tiles).
const BESIDE: [(i32, i64, bool); 3] = [(52, PILE, false), (80, GRANARY, true), (81, ARMOURY, true)];

fn need(ty: i32) -> Option<usize> {
    core::need(ty)
}

/// The gap a policy build of `ty` keeps: none for a type placed beside its own kind (`BESIDE`:
/// it must touch one), else `gap`.
fn gap_for(ty: i32, b: &[(i64, i32, i32)], gap: i32) -> i32 {
    if beside_kind(ty, b).is_some() {
        0
    } else {
        gap
    }
}

/// `core::gap_clear` on the game's buildings layer. Game thread.
fn gap_ok(x: i32, y: i32, size: i32, gap: i32) -> bool {
    core::gap_clear(x, y, size, gap, |u, v| crate::land::on_map(u, v).then(|| crate::land::building_at(u, v)))
}

/// A build ordered in the last few ticks (not on the map yet) on the footprint or, with a gap,
/// within it.
fn taken_near(now: i64, x: i32, y: i32, size: i32, gap: i32) -> bool {
    if gap > 0 {
        crate::actions::taken(now, x - gap, y - gap, size + 2 * gap)
    } else {
        crate::actions::taken(now, x, y, size)
    }
}

impl Grounds {
    fn read() -> Grounds {
        let mut sat = [vec![0i32; SAT_N * SAT_N], vec![0i32; SAT_N * SAT_N], vec![0i32; SAT_N * SAT_N]];
        for y in 0..crate::land::SIZE {
            for x in 0..crate::land::SIZE {
                let mut is = [false; 3];
                if crate::land::on_map(x, y) {
                    let f = crate::land::flags(x, y) as u32;
                    let g = crate::land::ground(x, y);
                    is = [f & crate::land::F_STONE != 0, f & crate::land::F_IRON != 0, g == 16 || g == 128];
                }
                let (i, up, left, diag) = ((y as usize + 1) * SAT_N + x as usize + 1, y as usize * SAT_N + x as usize + 1, (y as usize + 1) * SAT_N + x as usize, y as usize * SAT_N + x as usize);
                for k in 0..3 {
                    sat[k][i] = is[k] as i32 + sat[k][up] + sat[k][left] - sat[k][diag];
                }
            }
        }
        Grounds { sat, sites: Default::default() }
    }

    /// Tiles of ground `k` in [x0, x1] x [y0, y1] (clipped to the map).
    fn count(&self, k: usize, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
        let m = crate::land::SIZE - 1;
        let (x0, y0, x1, y1) = (x0.clamp(0, m) as usize, y0.clamp(0, m) as usize, x1.clamp(0, m) as usize, y1.clamp(0, m) as usize);
        if x0 > x1 || y0 > y1 {
            return 0;
        }
        let s = &self.sat[k];
        s[(y1 + 1) * SAT_N + x1 + 1] - s[y0 * SAT_N + x1 + 1] - s[(y1 + 1) * SAT_N + x0] + s[y0 * SAT_N + x0]
    }

    /// Any tile of ground `k` in [x0, x1] x [y0, y1] (clipped to the map).
    fn any(&self, k: usize, x0: i32, y0: i32, x1: i32, y1: i32) -> bool {
        self.count(k, x0, y0, x1, y1) > 0
    }

    /// Whether the ground lets type `ty` (of `size`) stand with its tile at (x, y). The tile is the
    /// footprint's top-left corner. Measured 2026-12-09 against the game's own sites on the whole
    /// map at the start (`sites_awlub.json`, made with `check`): a farm (wheat, hops, apples,
    /// dairy) is allowed exactly where its whole footprint is oasis or grass (216, 24, 96 tiles:
    /// the same sets); a quarry's or iron mine's footprint holds some stone or iron at every one of
    /// its sites (60 of 238 such tiles, 36 of 100: the game wants a whole core, which this does not
    /// try to say). Always true for a type with no special ground.
    fn sites(&self, ty: i32, size: i32, area: (i32, i32, i32, i32)) -> std::sync::Arc<Vec<(i32, i32)>> {
        let mut m = self.sites.borrow_mut();
        m.entry((ty, area))
            .or_insert_with(|| {
                let (x0, y0, x1, y1) = area;
                std::sync::Arc::new((y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))).filter(|&(x, y)| crate::land::on_map(x, y) && self.fits(ty, size, x, y)).collect())
            })
            .clone()
    }

    fn fits(&self, ty: i32, size: i32, x: i32, y: i32) -> bool {
        match need(ty) {
            None => true,
            Some(2) => self.count(2, x, y, x + size - 1, y + size - 1) == size * size,
            Some(k) => self.any(k, x, y, x + size - 1, y + size - 1),
        }
    }
}

/// The high ground: tiles a walker cannot reach from the keep (`core::high_tiles` over the map,
/// with the keep's breadth-first walk of `land::from_keep`, the one `map`'s `steps_keep` uses, and
/// the game's walking regions). Read once a game, at the first reading with a keep: buildings
/// placed later do not change it (a tile under one is skipped by the search as any built tile).
pub struct High {
    /// Nearest to home first; the first is the `high` anchor's tile.
    tiles: Vec<(i32, i32)>,
    /// By y * 400 + x.
    on: std::sync::Arc<Vec<bool>>,
}

thread_local! {
    /// With `policy econ9 on`: the high ground's tiles (`High::on`), which a build looked for
    /// from any anchor but `high` keeps off. Before, a build near its own kind or near trees at
    /// the foot of a plateau could land on it, where no peasant comes: the job stayed open for
    /// the rest of the game (seen in econ8's games, mech/staff_check.py). Game thread.
    static KEEP_OFF: std::cell::RefCell<Option<std::sync::Arc<Vec<bool>>>> = const { std::cell::RefCell::new(None) };
}

/// A footprint (top-left `x`, `y`, `size` a side) with a tile on the ground builds keep off.
fn kept_off(x: i32, y: i32, size: i32) -> bool {
    use crate::land::SIZE;
    KEEP_OFF.with(|k| {
        k.borrow().as_ref().is_some_and(|on| (y..y + size).any(|v| (x..x + size).any(|u| (0..SIZE).contains(&u) && (0..SIZE).contains(&v) && on[(v * SIZE + u) as usize])))
    })
}

/// A `high` search asks the game about at most this many tiles: as many as a search that finds
/// nothing within `NEAR` of an anchor (81 x 81). Past it, no tile (remembered as any failure).
const HIGH_ASK_MAX: u64 = ((2 * NEAR + 1) * (2 * NEAR + 1)) as u64;

impl High {
    fn read(l: &Layout, player: u32, home: (i32, i32)) -> High {
        use crate::land::{on_map, region, SIZE};
        let reach = crate::land::from_keep(l, player as i64);
        // (Other players' bases: the regions of the tiles within `core::BASE_REACH` of their
        // keeps, campfires, stockpiles and granaries: a keep's floor is a region of its own,
        // walled off from the ground round it.)
        let mut others: Vec<i64> = (1..=l.max_player as i64).filter(|&p| p != player as i64).flat_map(|p| crate::land::base_tiles(l, p, core::BASE_REACH)).map(|(x, y)| region(x, y)).filter(|&r| r != 0).collect();
        others.sort_unstable();
        others.dedup();
        let tiles = core::high_tiles((0..SIZE).flat_map(|y| (0..SIZE).map(move |x| (x, y))).filter(|&(x, y)| on_map(x, y)).map(|(x, y)| (x, y, region(x, y), reach[(y * SIZE + x) as usize] >= 0)), home, &others);
        let mut on = vec![false; (SIZE * SIZE) as usize];
        for &(x, y) in &tiles {
            on[(y * SIZE + x) as usize] = true;
        }
        High { tiles, on: std::sync::Arc::new(on) }
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        (0..crate::land::SIZE).contains(&x) && (0..crate::land::SIZE).contains(&y) && self.on[(y * crate::land::SIZE + x) as usize]
    }
}

/// The allowed tile of the high ground nearest to home for `ty` (its top-left tile on that
/// ground): beside its own kind when it must be (`beside_kind`: those of its kind's tiles' edges
/// that lie on high ground), on its special ground when it needs some (`Grounds::fits`), else any
/// free tile; nearest to home first. Not limited to home nor to `NEAR`. Game thread.
#[allow(clippy::too_many_arguments)]
fn search_high(l: &Layout, player: u32, ty: i32, high: &High, grounds: &Grounds, home: (i32, i32), b: &[(i64, i32, i32)], gap: i32, stats: &mut Stats) -> Option<(i32, i32)> {
    let t0 = Instant::now();
    let size = unsafe {
        let size_of: unsafe extern "thiscall" fn(u32, i32) -> i32 = std::mem::transmute(l.fn_building_size as usize);
        size_of(l.map, ty).max(1)
    };
    let found = if let Some(kind) = beside_kind(ty, b) {
        search_beside(l, player, ty, kind, size, home, &|x, y| high.contains(x, y), b, stats)
    } else {
        let special = need(ty).is_some();
        let now = Ty::I32.read(l.tick).unwrap_or(0);
        let free = |x: i32, y: i32| (y..y + size).all(|v| (x..x + size).all(|u| crate::land::on_map(u, v) && crate::land::building_at(u, v) == 0));
        let mut asked = 0u64;
        let mut found = None;
        for &(x, y) in &high.tiles {
            if (special && !grounds.fits(ty, size, x, y)) || !free(x, y) || !gap_ok(x, y, size, gap) {
                stats.skipped += 1;
                continue;
            }
            if asked == HIGH_ASK_MAX {
                break;
            }
            asked += 1;
            stats.placements += 1;
            if let Ok(Placement::Allowed(size)) = unsafe { placement(l, player as i32, ty, x, y) } {
                if !taken_near(now, x, y, size, gap) {
                    found = Some((x, y));
                    break;
                }
            }
        }
        found
    };
    stats.searches += 1;
    stats.high_searches += 1;
    stats.search_ns += t0.elapsed().as_nanos() as u64;
    if found.is_none() {
        *stats.failed.entry(ty).or_insert(0) += 1;
        stats.high_failed += 1;
    }
    found
}

/// The tiles of ring `r` round (0, 0) (those `r` tiles off on either axis), by rows then columns:
/// calls `f` with each (dx, dy); stops when it returns true.
fn ring(r: i32, mut f: impl FnMut(i32, i32) -> bool) -> bool {
    for dy in -r..=r {
        if dy.abs() == r {
            for dx in -r..=r {
                if f(dx, dy) {
                    return true;
                }
            }
        } else if f(-r, dy) || (r > 0 && f(r, dy)) {
            return true;
        }
    }
    false
}

/// The nearest tile to `from` (moved into home first) where the game allows `ty` now, within
/// `NEAR` tiles and inside home; rings outwards, each in a fixed order. Game thread.
///
/// With the prefilter (`grounds` given), tiles the game would refuse anyway are not asked about:
/// a tile with a building on it (a footprint holds its own tile, whichever way it lies), a tile
/// where its footprint is not on the special ground its type needs (`Grounds::fits`; such a type is
/// looked for over all of home, not only within `NEAR`: its tiles are few). A type that must
/// touch its own kind (`BESIDE`) is looked for only beside those (`search_beside`): anywhere in
/// home, not only within `NEAR`. `policy prefilter off` asks about every tile within `NEAR`
/// (for checking; a type placed beside its own kind may then find nothing where the search beside
/// it finds a tile further off).
#[allow(clippy::too_many_arguments)]
fn resolve(l: &Layout, player: u32, ty: i32, from: (i32, i32), home: (i32, i32), r_home: i32, grounds: Option<&Grounds>, b: &[(i64, i32, i32)], gap: i32, zone: (i32, i32), stats: &mut Stats) -> Option<(i32, i32)> {
    let t0 = Instant::now();
    let r = search(l, player, ty, from, home, r_home, grounds, b, gap, zone, stats);
    stats.searches += 1;
    stats.search_ns += t0.elapsed().as_nanos() as u64;
    if r.is_none() {
        *stats.failed.entry(ty).or_insert(0) += 1;
    }
    r
}

#[allow(clippy::too_many_arguments)]
///
/// `zone` (side, reach; `policy hands on`): only tiles on that side of the anchor's start and at
/// least that many rings out (`core::in_zone`); (0, 0): every tile, as before. Types placed
/// beside their own kind keep their rule.
fn search(l: &Layout, player: u32, ty: i32, from: (i32, i32), home: (i32, i32), r_home: i32, grounds: Option<&Grounds>, b: &[(i64, i32, i32)], gap: i32, zone: (i32, i32), stats: &mut Stats) -> Option<(i32, i32)> {
    search_with(l, player, ty, from, home, r_home, grounds, b, gap, zone, stats, &mut |_, _, _| {})
}

/// `search`, telling `refused` of every tile asked of the game and refused (x, y, size).
#[allow(clippy::too_many_arguments)]
fn search_with(l: &Layout, player: u32, ty: i32, from: (i32, i32), home: (i32, i32), r_home: i32, grounds: Option<&Grounds>, b: &[(i64, i32, i32)], gap: i32, zone: (i32, i32), stats: &mut Stats, refused: &mut dyn FnMut(i32, i32, i32)) -> Option<(i32, i32)> {
    let filter = grounds.is_some();
    let special = grounds.and_then(|g| need(ty).map(|k| (g, k)));
    let size = unsafe {
        let size_of: unsafe extern "thiscall" fn(u32, i32) -> i32 = std::mem::transmute(l.fn_building_size as usize);
        size_of(l.map, ty).max(1)
    };
    if filter {
        if let Some(kind) = beside_kind(ty, b) {
            let (x0, y0, x1, y1) = home_box(home, r_home);
            let inside = |x: i32, y: i32| (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
            return search_beside(l, player, ty, kind, size, start(from, home, r_home), &|x, y| inside(x, y) && !kept_off(x, y, size), b, stats);
        }
    }
    let gap = gap_for(ty, b, gap);
    let (x0, x1) = ((home.0 - r_home).max(0), (home.0 + r_home).min(400));
    let (y0, y1) = ((home.1 - r_home).max(0), (home.1 + r_home).min(400));
    if x0 > x1 || y0 > y1 {
        return None;
    }
    let (ax, ay) = (from.0.clamp(x0, x1), from.1.clamp(y0, y1));
    // A type that needs special ground is looked for on that ground anywhere in home (its tiles are
    // few, and the game is asked only about those), so its search does not depend on the anchor
    // beyond which tile is nearest; others within `NEAR`.
    let reach = match special {
        Some(_) => (ax - x0).max(x1 - ax).max(ay - y0).max(y1 - ay),
        None => NEAR,
    };
    let now = Ty::I32.read(l.tick).unwrap_or(0);
    let free = |x: i32, y: i32| !kept_off(x, y, size) && (y..y + size).all(|v| (x..x + size).all(|u| crate::land::on_map(u, v) && crate::land::building_at(u, v) == 0));
    if let Some((g, _)) = special {
        // Its ground's tiles in home, in the rings' order (nearest on either axis, then by y, x).
        let sites = g.sites(ty, size, (x0, y0, x1, y1));
        if sites.len() <= SITES_MAX {
            let mut order: Vec<(i32, i32, i32)> = sites.iter().map(|&(x, y)| ((x - ax).abs().max((y - ay).abs()), y, x)).collect();
            order.sort_unstable();
            stats.skipped += (((x1 - x0 + 1) * (y1 - y0 + 1)) as usize - sites.len()) as u64;
            for (_, y, x) in order {
                if !core::in_zone(x - ax, y - ay, zone.0, zone.1) || !free(x, y) || !gap_ok(x, y, size, gap) {
                    stats.skipped += 1;
                    continue;
                }
                stats.placements += 1;
                match unsafe { placement(l, player as i32, ty, x, y) } {
                    Ok(Placement::Allowed(size)) if !taken_near(now, x, y, size, gap) => return Some((x, y)),
                    Ok(Placement::Allowed(_)) => {}
                    _ => refused(x, y, size),
                }
            }
            return None;
        }
    }
    let mut found = None;
    let first = core::REACHES.get(zone.1 as usize).map_or(0, |r| r.1);
    for r in first..=reach {
        let hit = ring(r, |dx, dy| {
            let (x, y) = (ax + dx, ay + dy);
            if x < x0 || x > x1 || y < y0 || y > y1 || !core::in_zone(dx, dy, zone.0, 0) {
                return false;
            }
            if let Some((g, _)) = special {
                if !g.fits(ty, size, x, y) || !free(x, y) {
                    stats.skipped += 1;
                    return false;
                }
            } else if filter && crate::land::on_map(x, y) && crate::land::building_at(x, y) != 0 {
                stats.skipped += 1;
                return false;
            }
            if kept_off(x, y, size) || !gap_ok(x, y, size, gap) {
                stats.skipped += 1;
                return false;
            }
            stats.placements += 1;
            match unsafe { placement(l, player as i32, ty, x, y) } {
                Ok(Placement::Allowed(size)) if !taken_near(now, x, y, size, gap) => {
                    found = Some((x, y));
                    return true;
                }
                Ok(Placement::Allowed(_)) => {}
                _ => refused(x, y, size),
            }
            false
        });
        if hit {
            break;
        }
    }
    found
}

/// The kind a type must be placed beside now, if it must (`BESIDE`; a granary only once there is
/// one).
fn beside_kind(ty: i32, b: &[(i64, i32, i32)]) -> Option<i64> {
    BESIDE.iter().find(|x| x.0 == ty).and_then(|&(_, kind, first_free)| (!(first_free && !b.iter().any(|r| r.0 == kind))).then_some(kind))
}

/// The box of home: (x0, y0, x1, y1), as `search` clips it.
fn home_box(home: (i32, i32), r_home: i32) -> (i32, i32, i32, i32) {
    ((home.0 - r_home).max(0), (home.1 - r_home).max(0), (home.0 + r_home).min(400), (home.1 + r_home).min(400))
}

/// Where a search from `from` starts: moved into home.
fn start(from: (i32, i32), home: (i32, i32), r_home: i32) -> (i32, i32) {
    let (x0, y0, x1, y1) = home_box(home, r_home);
    (from.0.clamp(x0, x1.max(x0)), from.1.clamp(y0, y1.max(y0)))
}

/// The search for a type the game places only touching its own kind (stockpile; granary, armoury after the
/// first). Measured 2026-12-09 (`check 52` and `check 80` on every tile around a stockpile and a
/// granary): the game's tile is the footprint's top-left corner (as for a woodcutter's hut), and a
/// tile is allowed (where the ground is free) exactly when the new size x size footprint shares at
/// least one tile of edge with one of the kind's footprints; touching at a corner only, or a tile
/// further off, is refused. So the candidates are the top-left tiles of every footprint that shares
/// an edge with a tile of the kind (the map's building tiles of the player's records of the kind),
/// `inside` the searched ground (home; for `high` the high ground), whose footprint holds no
/// building and is on the map; they are asked nearest to `a` (the anchor's start) first (then by y,
/// x). None of them allowed: no tile anywhere on that ground, whatever the anchor.
#[allow(clippy::too_many_arguments)]
fn search_beside(l: &Layout, player: u32, ty: i32, kind: i64, size: i32, a: (i32, i32), inside: &dyn Fn(i32, i32) -> bool, b: &[(i64, i32, i32)], stats: &mut Stats) -> Option<(i32, i32)> {
    use crate::land::{building_at, on_map};
    let mine = |id: i64| {
        id > 0 && {
            let r = l.buildings + id as u32 * l.building_stride;
            w16(r + l.building.owner) == player as i64 && w16(r + l.building.kind) == kind
        }
    };
    // The kind's tiles: around each record, as far as a footprint of the kind reaches.
    let reach = size.max(6) + 1;
    let mut own = std::collections::BTreeSet::new();
    for &(_, x, y) in b.iter().filter(|r| r.0 == kind) {
        for ty_ in y - 2..=y + reach {
            for tx in x - 2..=x + reach {
                if on_map(tx, ty_) && mine(building_at(tx, ty_)) {
                    own.insert((tx, ty_));
                }
            }
        }
    }
    let mut cand = std::collections::BTreeSet::new();
    for &(ox, oy) in &own {
        let sides = [((0, -1), (ox - size + 1..=ox).map(|x| (x, oy - size)).collect::<Vec<_>>()), ((0, 1), (ox - size + 1..=ox).map(|x| (x, oy + 1)).collect()), ((-1, 0), (oy - size + 1..=oy).map(|y| (ox - size, y)).collect()), ((1, 0), (oy - size + 1..=oy).map(|y| (ox + 1, y)).collect())];
        for ((dx, dy), tiles) in sides {
            if own.contains(&(ox + dx, oy + dy)) {
                continue;
            }
            cand.extend(tiles);
        }
    }
    let free = |x: i32, y: i32| (y..y + size).all(|v| (x..x + size).all(|u| on_map(u, v) && building_at(u, v) == 0));
    let mut order: Vec<(i64, i32, i32)> = cand
        .into_iter()
        .filter(|&(x, y)| {
            let ok = inside(x, y) && free(x, y);
            stats.skipped += !ok as u64;
            ok
        })
        .map(|(x, y)| (d2((x, y), a), y, x))
        .collect();
    order.sort_unstable();
    let now = Ty::I32.read(l.tick).unwrap_or(0);
    for (_, y, x) in order {
        stats.placements += 1;
        if let Ok(Placement::Allowed(size)) = unsafe { placement(l, player as i32, ty, x, y) } {
            if !crate::actions::taken(now, x, y, size) {
                return Some((x, y));
            }
        }
    }
    None
}

/// For a remembered failure: its anchor (None when its search does not depend on the anchor: a type
/// placed beside its own kind, or, with the prefilter, one on special ground, searched over all of
/// home) and its key now (`core::FailKey`; its `gone` and `kin` do not depend on `prefilter`).
#[allow(clippy::too_many_arguments)]
fn fail_key(game: &Game, ty: i32, b: &[(i64, i32, i32)], anchor: usize, from: (i32, i32), home: (i32, i32), r_home: i32, prefilter: bool) -> (Option<usize>, core::FailKey) {
    let kin = |kind: i64| {
        let pieces = b.iter().filter(|r| r.0 == kind).count() as i64;
        pieces * 1000 + if kind == PILE { game.empty_piles } else { 0 }
    };
    // `high` searches its own ground, the same whatever the start: kept under its own anchor.
    if anchor == A_HIGH {
        return (Some(A_HIGH), core::FailKey { from: None, gone: game.gone, kin: beside_kind(ty, b).map_or(0, kin) });
    }
    match beside_kind(ty, b) {
        Some(kind) => (None, core::FailKey { from: None, gone: game.gone, kin: kin(kind) }),
        // On special ground the search covers all of home: no tile there is none for any anchor.
        None if prefilter && need(ty).is_some() => (None, core::FailKey { from: None, gone: game.gone, kin: 0 }),
        None => (Some(anchor), core::FailKey { from: Some(start(from, home, r_home)), gone: game.gone, kin: 0 }),
    }
}

/// Take out of the mask the builds whose search is known to fail now (`core::Failures`): the same
/// for policy and teacher. Returns how many.
fn drop_known(spec: &Spec, game: &mut Game, anchors: &Anchors, b: &[(i64, i32, i32)], r_home: i32, tick: i64, mask: &mut [bool]) -> u64 {
    let home = game.home.unwrap_or((200, 200));
    let mut n = 0;
    for (i, a) in spec.acts.iter().enumerate() {
        let Act::Build { t, anchor } = *a else { continue };
        if !mask[i] {
            continue;
        }
        let Some(from) = anchor_at(&spec.space, anchors, b, home, t, anchor) else { continue };
        let (_, key) = fail_key(game, spec.space.types[t].0, b, anchor, from, home, r_home, false);
        let from = if anchor == A_HIGH { None } else { Some(start(from, home, r_home)) };
        if game.fails.known(t, anchor, from, key.gone, key.kin, tick) {
            mask[i] = false;
            n += 1;
        }
    }
    n
}

/// With the prefilter: take out of the mask the builds of a type whose search does not depend on
/// the anchor (on special ground, or placed beside its own kind) and that has no allowed tile left
/// anywhere in home. Asked again at each decision unless remembered (`drop_known` has then taken
/// them out already), so that once a remembered failure expires the next decision finds out again
/// without a build being drawn and dropped; a type that has a tile costs one placement check or a
/// few. Returns how many builds.
///
/// The same for such a type's `high` build, on its own: no tile on the high ground (whatever there
/// is in home) takes out that build only, and no tile in home leaves it in.
#[allow(clippy::too_many_arguments)]
fn drop_nowhere(l: &Layout, player: u32, spec: &Spec, game: &mut Game, b: &[(i64, i32, i32)], r_home: i32, tick: i64, gap: i32, mask: &mut [bool], stats: &mut Stats) -> u64 {
    let t0 = Instant::now();
    let home = game.home.unwrap_or((200, 200));
    let mut n = 0;
    for (t, &(ty, _)) in spec.space.types.iter().enumerate() {
        if need(ty).is_none() && beside_kind(ty, b).is_none() {
            continue;
        }
        let at: Vec<usize> = spec.acts.iter().enumerate().filter(|&(i, a)| mask[i] && matches!(*a, Act::Build { t: x, anchor } if x == t && anchor != A_HIGH)).map(|(i, _)| i).collect();
        if !at.is_empty() {
            let grounds = game.grounds.get_or_insert_with(Grounds::read);
            stats.nowhere_checks += 1;
            if search(l, player, ty, home, home, r_home, Some(grounds), b, gap, (0, 0), stats).is_none() {
                let (_, key) = fail_key(game, ty, b, 0, home, home, r_home, true);
                game.fails.remember(t, None, key, tick);
                for i in at {
                    mask[i] = false;
                    n += 1;
                }
            }
        }
        let Some(hi) = core::build_index(&spec.space, t, A_HIGH).filter(|&i| mask[i]) else { continue };
        let grounds = game.grounds.get_or_insert_with(Grounds::read);
        let Some(high) = game.high.as_ref() else { continue };
        stats.nowhere_checks += 1;
        if search_high(l, player, ty, high, grounds, home, b, gap, stats).is_none() {
            let (_, key) = fail_key(game, ty, b, A_HIGH, home, home, r_home, true);
            game.fails.remember(t, Some(A_HIGH), key, tick);
            mask[hi] = false;
            n += 1;
        }
    }
    stats.nowhere_ns += t0.elapsed().as_nanos() as u64;
    n
}

/// `policy dropwhy`: why build (t, anchor) found no tile. First the same search again, noting the
/// tiles the game refused: "no_candidate" (no tile at this anchor/side/reach/gap to ask about),
/// "units_all" / "units_some" (all / some of the refused footprints had a unit standing in them),
/// "found_on_second_search"; else, searched again with fewer limits:
/// "zone" (a tile at this anchor with side and reach any), "gap" (one with gap 0 too), "other_anchor"
/// (none at this anchor, one from another anchor's start), "nowhere" (none from any anchor),
/// "no_anchor"; `high` and types placed beside their own kind: "searched_all" (their search
/// covers their whole ground). Reads only.
#[allow(clippy::too_many_arguments)]
fn drop_why(l: &Layout, player: u32, spec: &Spec, game: &Game, anchors: &Anchors, b: &[(i64, i32, i32)], home: (i32, i32), r_home: i32, t: usize, anchor: usize, from: Option<(i32, i32)>, gap: i32) -> &'static str {
    let ty = spec.space.types[t].0;
    let Some(from) = from else { return "no_anchor" };
    if anchor == A_HIGH || beside_kind(ty, b).is_some() {
        return "searched_all";
    }
    let mut st = Stats::default();
    let g = game.grounds.as_ref();
    // The search as it was made (side, reach, gap in force): its candidates, and which of those the
    // game refused with a unit standing in the footprint.
    let units = unit_tiles(l);
    let (mut asked, mut with_unit) = (0u64, 0u64);
    let zone = (game.side, game.reach);
    let again = search_with(l, player, ty, from, home, r_home, g, b, gap, zone, &mut st, &mut |x, y, size| {
        asked += 1;
        with_unit += (y..y + size).any(|v| (x..x + size).any(|u| units.contains(&(u, v)))) as u64;
    });
    if again.is_some() {
        return "found_on_second_search";
    }
    if st.placements == 0 {
        return "no_candidate";
    }
    if with_unit > 0 {
        return if with_unit == asked { "units_all" } else { "units_some" };
    }
    if search(l, player, ty, from, home, r_home, g, b, gap, (0, 0), &mut st).is_some() {
        return "zone";
    }
    if gap != 0 && search(l, player, ty, from, home, r_home, g, b, 0, (0, 0), &mut st).is_some() {
        return "gap";
    }
    for a in 0..core::PLACE_ANCHORS {
        if let Some(f) = anchor_at(&spec.space, anchors, b, home, t, a).filter(|_| a != anchor) {
            if search(l, player, ty, f, home, r_home, g, b, 0, (0, 0), &mut st).is_some() {
                return "other_anchor";
            }
        }
    }
    "nowhere"
}

/// `policy dropwhy`: make the dropped searches due by `tick` again (reads only).
fn recheck_drops(l: &Layout, s: &mut State, tick: i64) {
    let Ok(player) = crate::server::local_player(l) else { return };
    let due: Vec<_> = s.game.recheck.iter().copied().filter(|r| r.0 <= tick).collect();
    if due.is_empty() {
        return;
    }
    s.game.recheck.retain(|r| r.0 > tick);
    let b = own(l, player);
    let home = s.game.home.unwrap_or((200, 200));
    let mut st = Stats::default();
    for (_, ty, from, zone, gap, why) in due {
        let found = search(l, player, ty, from, home, s.home, s.game.grounds.as_ref(), &b, gap, zone, &mut st).is_some();
        let e = s.stats.drops_later.entry(why).or_insert((0, 0));
        if found {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }
}

/// The tiles a live unit (any player's, animals too) stands on.
fn unit_tiles(l: &Layout) -> std::collections::HashSet<(i32, i32)> {
    let mut out = std::collections::HashSet::new();
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) == 2 {
            out.insert((w16(u + l.unit.x) as i32, w16(u + l.unit.y) as i32));
        }
    }
    out
}

/// Remember that build (t, anchor) from `from` found no tile.
#[allow(clippy::too_many_arguments)]
fn remember(spec: &Spec, game: &mut Game, b: &[(i64, i32, i32)], t: usize, anchor: usize, from: (i32, i32), r_home: i32, tick: i64, prefilter: bool) {
    let home = game.home.unwrap_or((200, 200));
    let (a, key) = fail_key(game, spec.space.types[t].0, b, anchor, from, home, r_home, prefilter);
    game.fails.remember(t, a, key, tick);
}

fn good_of(l: &'static Layout, id: u32) -> Option<&'static shc_core::addresses::Good> {
    l.goods.iter().find(|g| g.id == id)
}

/// Write out the records whose checks are done (all of them when `all`), in order.
fn flush(l: &Layout, s: &mut State, tick: i64, all: bool) {
    let player = crate::server::local_player(l).ok();
    while let Some((rec, check)) = s.game.out.front_mut() {
        if let Some(c) = *check {
            if tick < c.due() && !all {
                break;
            }
            let ok = match (c, player) {
                (_, None) => false,
                (Check::Build { kind, x, y, .. }, Some(p)) => crate::building::find(l, p, kind, x as i64, y as i64, None, true).is_some(),
                (Check::Market { good, sell, before, .. }, Some(_)) => {
                    let (b, so) = crate::ledger::bought_sold(good);
                    (if sell { so } else { b }) > before
                }
                (Check::Sleep { kind, on, .. }, Some(p)) => {
                    (l.addr(p, l.sleep_flags + kind).and_then(|a| Ty::U8.read(a)) == Some(1)) == on
                }
            };
            if !ok {
                rec.accepted = false;
                rec.code = match c {
                    Check::Build { .. } => Refusal::NotPlaced,
                    Check::Market { .. } => Refusal::NoTrade,
                    Check::Sleep { .. } => Refusal::NoChange,
                } as u16;
            }
            *check = None;
        }
        let (rec, _) = s.game.out.pop_front().expect("front");
        if rec.source == 0 {
            let k = kind_name(s.spec.as_ref().map_or(Act::Nothing, |sp| sp.acts[rec.action as usize]));
            if !rec.accepted {
                *s.stats.refused.entry(format!("{k}:{}", core::REFUSALS[rec.code as usize])).or_insert(0) += 1;
            }
        }
        write(s, &rec);
    }
}

fn write(s: &mut State, rec: &Record) {
    let path = if s.watch.is_some() { s.watch.clone() } else { s.record.clone() };
    let Some(path) = path else { return };
    let Some(spec) = s.spec.as_ref() else { return };
    if !s.game.opened {
        s.game.opened = true;
        let header = Header {
            hash: spec.hash,
            n_obs: spec.names.len() as u32,
            n_act: spec.acts.len() as u32,
            every: s.every,
            teacher: s.watch.is_some(),
            seed: s.seed,
            home: s.home as u32,
            greedy: s.greedy,
        };
        match std::fs::File::create(&path) {
            Ok(f) => {
                let mut f = std::io::BufWriter::new(f);
                if f.write_all(&header.encode()).is_ok() {
                    s.game.file = Some(f);
                }
            }
            Err(e) => s.stats.error = Some(format!("cannot write {path}: {e}")),
        }
    }
    if let Some(f) = s.game.file.as_mut() {
        let mut b = Vec::new();
        rec.encode(&mut b);
        if f.write_all(&b).is_err() {
            s.stats.error = Some(format!("writing {path} failed"));
        }
        s.stats.records += 1;
    }
}

/// The game is over for the policy: every record out, the file closed.
fn finish(s: &mut State) {
    if s.game.finished {
        return;
    }
    // (Checks not yet due are judged now; the game thread calls with the game still there.)
    if let Ok(l) = layout() {
        let tick = Ty::I32.read(l.tick).unwrap_or(0);
        flush(l, s, tick, true);
    } else {
        s.game.out.clear();
    }
    if let Some(n) = s.game.noop.take() {
        if !s.game.acted {
            write(s, &n);
            s.stats.noops += 1;
        }
    }
    if let Some(mut f) = s.game.file.take() {
        let _ = f.flush();
    }
    s.game.finished = true;
}

fn layout() -> Result<&'static Layout, String> {
    let (fp, _) = crate::mem::image().ok_or("could not read the game's PE header")?;
    let build = fp.build().ok_or("unknown game build")?;
    Ok(shc_core::addresses::layout(build))
}

/// One look of the tick hook (after the game's tick step, before the plan's actions of the
/// tick). Returns result lines for the plan's results. Game thread.
pub fn tick(l: &'static Layout, tick: i64) {
    if !ACTIVE.load(Ordering::Acquire) || !crate::schedule::armed() {
        return;
    }
    let lines = with(|s| -> Vec<String> {
        if s.game.finished || tick < s.game.seen {
            return Vec::new();
        }
        s.game.seen = tick;
        let info = s.spec.as_ref().is_some_and(|sp| sp.space.info).then_some(s.home);
        s.game.every = s.every.max(1) as i64;
        s.game.until = s.until as i64;
        detail::keep_totals(l, &mut s.game, tick, info);
        if !s.game.recheck.is_empty() {
            recheck_drops(l, s, tick);
        }
        if !s.game.out.is_empty() {
            flush(l, s, tick, false);
        }
        if tick >= s.until as i64 {
            finish(s);
            return Vec::new();
        }
        if tick <= 0 || tick % s.every.max(1) as i64 != 0 {
            return Vec::new();
        }
        let Ok(player) = crate::server::local_player(l) else { return Vec::new() };
        if s.watch.is_some() {
            if let Some(n) = s.game.noop.take() {
                if !s.game.acted {
                    s.game.out.push_back((n, None));
                    s.stats.noops += 1;
                    flush(l, s, tick, false);
                }
            }
            s.game.acted = false;
            if let Some(spec) = s.spec.as_ref() {
                let (mut town, anchors, b) = read_town(l, player, spec, &mut s.game, s.home, &mut s.stats);
                let mut mask = core::mask(&spec.acts, &town);
                s.stats.known_failed += drop_known(spec, &mut s.game, &anchors, &b, s.home, town.tick, &mut mask);
                if s.prefilter {
                    let n = drop_nowhere(l, player, spec, &mut s.game, &b, s.home, town.tick, 0, &mut mask, &mut s.stats);
                    s.stats.nowhere += n;
                    s.stats.known_failed += n;
                }
                let obs = observe_masked(&spec.space, &spec.acts, &mask, &mut town);
                s.game.noop = Some(record(&town, obs, mask, 0, 0.0, 2));
            }
            return Vec::new();
        }
        if s.on {
            return decide(l, s, player).into_iter().collect();
        }
        Vec::new()
    });
    for line in lines {
        crate::schedule::push_result(line);
    }
}

fn record(t: &Town, obs: Vec<f32>, mask: Vec<bool>, action: usize, logp: f32, source: u8) -> Record {
    Record {
        tick: t.tick as u32,
        gold: t.gold.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        people: t.people as i32,
        action: action as u32,
        logp,
        source,
        accepted: true,
        code: Refusal::None as u16,
        x: -1,
        y: -1,
        dropped: 0,
        flags: 0,
        off: core::NO_OFF,
        obs,
        mask,
    }
}

/// The game action for an entry of the list (a build at its resolved tile).
fn action_of(l: &'static Layout, sp: &Space, a: Act, tile: Option<(i32, i32)>) -> Option<(Action, String)> {
    Some(match a {
        Act::Nothing => return None,
        Act::Build { t, .. } => {
            let (x, y) = tile?;
            let ty = sp.types[t].0;
            (Action::Build { ty, x, y, near: 0 }, format!("build {ty} {x} {y}"))
        }
        Act::Tax(v) => (Action::Tax(v), format!("tax {v}")),
        Act::Rations(v) => (Action::Rations(v), format!("rations {v}")),
        Act::Market { sell, g, n } => {
            let good = good_of(l, sp.goods[g].1)?;
            (Action::Market { side: sell as i32, good, batches: n }, format!("market {} {} {n}", if sell { "sell" } else { "buy" }, good.name))
        }
        Act::Sleep { k, on } => (Action::Sleep { kind: sp.sleep[k], on }, format!("sleep {} {}", sp.sleep[k], if on { "on" } else { "off" })),
        // (Not the game's: `decide` sets it.)
        Act::Gap(_) | Act::Side(_) | Act::Reach(_) => return None,
        Act::Delete { t, which } => {
            let ty = sp.types[t].0;
            (Action::DeleteOf { ty, which }, format!("deleteof {ty} {}", crate::hands::WHICH[which]))
        }
        Act::Make { t, p } => {
            let (ty, kind) = sp.types[t];
            let good = *crate::hands::products(kind).get(p)?;
            (Action::Make { ty, good }, format!("make {ty} {}", good_of(l, good)?.name))
        }
    })
}

/// What to look at a few ticks after an action, to know whether the game took it.
fn check_of(l: &Layout, a: &Action, out: &Outcome, tick: i64) -> Option<Check> {
    let due = tick + CHECK_AFTER;
    match (a, out) {
        (Action::Build { ty, .. }, Outcome::Build { x, y, .. }) => Some(Check::Build { kind: crate::why::kind_of(l, *ty), x: *x, y: *y, due }),
        (Action::Market { side, good, .. }, _) => {
            let (b, s) = crate::ledger::bought_sold(good.id);
            Some(Check::Market { good: good.id, sell: *side == 1, before: if *side == 1 { s } else { b }, due })
        }
        (Action::Sleep { kind, on }, _) => Some(Check::Sleep { kind: *kind, on: *on, due }),
        _ => None,
    }
}

/// One decision of the network. Game thread. The result line for the plan's results.
fn decide(l: &'static Layout, s: &mut State, player: u32) -> Option<String> {
    let t0 = Instant::now();
    let (Some(spec), Some(net)) = (s.spec.as_ref(), s.net.as_ref()) else { return None };
    let (mut town, anchors, b) = read_town(l, player, spec, &mut s.game, s.home, &mut s.stats);
    let mut mask = core::mask(&spec.acts, &town);
    s.stats.known_failed += drop_known(spec, &mut s.game, &anchors, &b, s.home, town.tick, &mut mask);
    if s.prefilter {
        let gap = s.game.gap;
        let n = drop_nowhere(l, player, spec, &mut s.game, &b, s.home, town.tick, gap, &mut mask, &mut s.stats);
        s.stats.nowhere += n;
        s.stats.known_failed += n;
    }
    let obs = observe_masked(&spec.space, &spec.acts, &mask, &mut town);
    let (logits, groups) = net.forward_all(&obs);
    let scores = match &s.tree {
        Some(tree) if net.groups > 0 => core::Scores::Tree { leaf: &logits, groups: &groups, tree, beta: net.beta as f64 },
        _ => core::Scores::Flat(&logits),
    };
    let mut rng = s.game.rng.take().unwrap_or(Rng(s.seed));
    let home = s.game.home.unwrap_or((200, 200));
    s.force_used |= s.force.is_some();
    let force = s.force.filter(|f| f.k == s.game.decisions);
    let mut tile = None;
    let gap = s.game.gap;
    let mut path: Vec<(usize, Vec<bool>)> = Vec::new();
    let (a, dropped, flags) = core::draw_path(&scores, &mut mask, &mut rng, s.greedy, force.map(|f| f.a), |a, mask, remember_it| {
        tile = None;
        if let Act::Delete { t, which } = spec.acts[a] {
            // (The game's delete tool must take the building the rule picks; when it will not,
            // not offered again this decision.)
            let kind = spec.space.types[t].1;
            let ok = crate::hands::pick(l, player, kind, which).is_some_and(|id| crate::actions::delete_check(l, id).is_ok());
            if !ok {
                mask[a] = false;
                if DROP_WHY.load(Ordering::Relaxed) {
                    let why = match crate::hands::pick(l, player, kind, which) {
                        None => "no building picked".to_string(),
                        Some(id) => crate::actions::delete_check(l, id).err().unwrap_or_default().replace(&id.to_string(), "N"),
                    };
                    *s.stats.delete_drops.entry((kind, which, why)).or_insert(0) += 1;
                }
            }
            return ok;
        }
        let Act::Build { t, anchor } = spec.acts[a] else { return true };
        let ty = spec.space.types[t].0;
        let from = anchor_at(&spec.space, &anchors, &b, home, t, anchor);
        let found = if anchor == A_HIGH {
            let grounds = s.game.grounds.get_or_insert_with(Grounds::read);
            match (from, s.game.high.as_ref()) {
                (Some(_), Some(high)) => search_high(l, player, ty, high, grounds, home, &b, gap, &mut s.stats),
                _ => None,
            }
        } else {
            if s.prefilter && s.game.grounds.is_none() {
                s.game.grounds = Some(Grounds::read());
            }
            let grounds = if s.prefilter { s.game.grounds.as_ref() } else { None };
            let zone = (s.game.side, s.game.reach);
            from.and_then(|from| resolve(l, player, ty, from, home, s.home, grounds, &b, gap, zone, &mut s.stats))
        };
        tile = found;
        if found.is_none() && remember_it && DROP_WHY.load(Ordering::Relaxed) {
            let why = drop_why(l, player, spec, &s.game, &anchors, &b, home, s.home, t, anchor, from, gap);
            let key = from.map(|f| fail_key(&s.game, ty, &b, anchor, f, home, s.home, s.prefilter).1);
            let zone = (s.game.side, s.game.reach);
            let mem = match (s.game.last_drop.get(&(t, anchor)), key) {
                (None, _) | (_, None) => "first",
                (Some(&(at, _, ..)), _) if town.tick - at >= core::FORGET_AFTER => "expired",
                (Some(&(_, k, g, sd, rc)), Some(now)) => {
                    if (g, sd, rc) != (gap, zone.0, zone.1) {
                        "settings_changed"
                    } else if k.gone != now.gone {
                        "building_gone"
                    } else if k.kin != now.kin {
                        "kin_changed"
                    } else if k.from != now.from {
                        "anchor_moved"
                    } else {
                        "same_key"
                    }
                }
            };
            if let Some(k) = key {
                s.game.last_drop.insert((t, anchor), (town.tick, k, gap, zone.0, zone.1));
            }
            *s.stats.drops.entry((ty, ANCHORS[anchor], zone.0, zone.1, gap, why, mem)).or_insert(0) += 1;
            if let (Some(f), false) = (from, anchor == A_HIGH || beside_kind(ty, &b).is_some()) {
                s.game.recheck.push((town.tick + RECHECK_AFTER, ty, f, zone, gap, why));
            }
        }
        if found.is_none() && remember_it {
            mask[a] = false;
            if let Some(from) = from {
                // (Not offered again until what the answer depends on changes; a type
                // placed beside its own kind: at no anchor.)
                remember(spec, &mut s.game, &b, t, anchor, from, s.home, town.tick, s.prefilter);
                s.stats.known_failed += drop_known(spec, &mut s.game, &anchors, &b, s.home, town.tick, mask);
            }
        }
        found.is_some()
    }, &mut path);
    if let Some(f) = force {
        if flags & core::FLAG_FORCED != 0 {
            s.stats.forced += 1;
        } else {
            s.stats.force_not_possible += 1;
        }
        if let Some(seed) = f.reseed {
            rng = Rng(seed);
        }
    }
    s.game.decisions += 1;
    s.game.rng = Some(rng);
    match spec.acts[a] {
        Act::Gap(n) => set_gap(&mut s.game, n),
        Act::Side(n) => {
            let r = s.game.reach;
            set_zone(&mut s.game, n, r)
        }
        Act::Reach(n) => {
            let d = s.game.side;
            set_zone(&mut s.game, d, n)
        }
        _ => {}
    }
    let decided = spec.acts[a];
    let lp = scores.logp(&mask, a) as f32;
    if spec.space.v9 && !s.greedy {
        // (Each dropped draw as a record of its own, before the decision's: `core::FLAG_DROPPED`.)
        for (d, before) in path {
            let lp = scores.logp(&before, d) as f32;
            let mut r = record(&town, obs.clone(), before, d, lp, core::SOURCE_DROPPED);
            (r.accepted, r.code, r.flags) = (false, Refusal::Placement as u16, core::FLAG_DROPPED);
            s.game.out.push_back((r, None));
        }
    }
    let mut rec = record(&town, obs, mask, a, lp, 0);
    rec.dropped = dropped;
    rec.flags = flags;
    *s.stats.chosen.entry(kind_name(spec.acts[a])).or_insert(0) += 1;
    s.stats.dropped += dropped as u64;
    s.stats.decisions += 1;
    let mut line = None;
    let mut check = None;
    if let Some((action, cmd)) = action_of(l, &spec.space, spec.acts[a], tile) {
        if let Some((x, y)) = tile {
            (rec.x, rec.y, rec.off) = (x as i16, y as i16, 0);
        }
        let o = Obj::new().int("tick", town.tick).raw("cmd", &string(&cmd)).int("policy", a as i64);
        line = Some(match action.apply(l) {
            Ok(out) => {
                if let (Action::Build { ty, .. }, Outcome::Build { x, y, .. }) = (&action, &out) {
                    s.game.last = Some((*x, *y));
                    crate::people::placed(l, *ty, *x, *y, town.tick as u32, town.tick as u32);
                }
                check = check_of(l, &action, &out, town.tick);
                o.bool("ok", true).raw("reply", &out.json()).finish()
            }
            Err(e) => {
                rec.accepted = false;
                rec.code = core::refusal(&e) as u16;
                o.bool("ok", false).str("error", &e).raw("why", &crate::why::json(l, Some(&action), &e)).finish()
            }
        });
    }
    if rec.accepted {
        moved(&mut s.game, decided, town.tick);
    }
    s.game.out.push_back((rec, check));
    let ns = t0.elapsed().as_nanos() as u64;
    s.stats.decide_ns += ns;
    s.stats.max_decide_ns = s.stats.max_decide_ns.max(ns);
    line
}

// ---- teacher mode: the plan's actions ----

/// What was read before a plan's action ran.
pub struct Watched {
    town: Town,
    obs: Vec<f32>,
    mask: Vec<bool>,
    /// A build's type index and each anchor's resolved tile.
    build: Option<(usize, Anchors)>,
}

fn is_setup(a: &Action) -> bool {
    matches!(
        a,
        Action::Speed(_)
            | Action::NoRush(..)
            | Action::Pending { .. }
            | Action::Families(_)
            | Action::AiOff(_)
            | Action::Snapshot { .. }
            | Action::Save(_)
            | Action::Dump(_)
    )
}

/// Before the plan runs `a` (game thread): in teacher mode, read the town as a decision would.
/// None when not watching, when `a` is not a player's action, or when it cannot run now (a
/// build that cannot be paid for: the plan tries it again later).
pub fn before(l: &'static Layout, a: &Action) -> Option<Box<Watched>> {
    if !ACTIVE.load(Ordering::Acquire) || is_setup(a) {
        return None;
    }
    let player = crate::server::local_player(l).ok()?;
    with(|s| {
        if s.watch.is_none() || s.game.finished {
            return None;
        }
        let spec = s.spec.as_ref()?;
        let tick = Ty::I32.read(l.tick).unwrap_or(0);
        if tick >= s.until as i64 {
            return None;
        }
        let mut t_index = None;
        match a {
            Action::Build { ty, .. } => {
                let afford = unsafe {
                    let f: unsafe extern "thiscall" fn(u32, i32, i32, i32) -> i32 = std::mem::transmute(l.fn_can_afford as usize);
                    f(l.costs, *ty, player as i32, 0) != 0
                };
                if !afford {
                    return None;
                }
                t_index = Some(spec.space.types.iter().position(|t| t.0 == *ty)?);
            }
            Action::Market { .. } => {
                if !own(l, player).iter().any(|r| r.0 == l.market_kind as i64) {
                    return None;
                }
            }
            Action::Tax(_) | Action::Rations(_) | Action::Sleep { .. } | Action::Gap(_) => {}
            Action::DeleteOf { .. } | Action::Make { .. } | Action::Side(_) | Action::Reach(_) if spec.space.hands => {}
            _ => return None,
        }
        let (mut town, anchors, b) = read_town(l, player, spec, &mut s.game, s.home, &mut s.stats);
        let mut mask = core::mask(&spec.acts, &town);
        s.stats.known_failed += drop_known(spec, &mut s.game, &anchors, &b, s.home, town.tick, &mut mask);
        if s.prefilter {
            let n = drop_nowhere(l, player, spec, &mut s.game, &b, s.home, town.tick, 0, &mut mask, &mut s.stats);
            s.stats.nowhere += n;
            s.stats.known_failed += n;
        }
        let obs = observe_masked(&spec.space, &spec.acts, &mask, &mut town);
        let home = s.game.home.unwrap_or((200, 200));
        if (s.prefilter || spec.space.has_high()) && t_index.is_some() && s.game.grounds.is_none() {
            s.game.grounds = Some(Grounds::read());
        }
        // (Out of the game state while the game state is changed below; put back after.)
        let kept = s.game.grounds.take();
        let grounds = if s.prefilter { kept.as_ref() } else { None };
        // (Every allowed anchor's tile, as a decision would find it; one that finds none is
        // remembered and taken out of the record's mask, as in a decision.)
        let build = t_index.map(|t| {
            let mut tiles = [None; N_ANCHORS];
            for anchor in 0..ANCHORS.len() {
                let Some(i) = core::build_index(&spec.space, t, anchor) else { continue };
                if !mask[i] {
                    continue;
                }
                let from = anchor_at(&spec.space, &anchors, &b, home, t, anchor);
                tiles[anchor] = if anchor == A_HIGH {
                    match (from, s.game.high.as_ref(), kept.as_ref()) {
                        (Some(_), Some(high), Some(g)) => search_high(l, player, spec.space.types[t].0, high, g, home, &b, 0, &mut s.stats),
                        _ => None,
                    }
                } else {
                    let zone = (s.game.side, s.game.reach);
                    from.and_then(|from| resolve(l, player, spec.space.types[t].0, from, home, s.home, grounds, &b, 0, zone, &mut s.stats))
                };
                if let (None, Some(from)) = (tiles[anchor], from) {
                    mask[i] = false;
                    remember(spec, &mut s.game, &b, t, anchor, from, s.home, town.tick, s.prefilter);
                    s.stats.known_failed += drop_known(spec, &mut s.game, &anchors, &b, s.home, town.tick, &mut mask);
                }
            }
            (t, tiles)
        });
        s.game.grounds = kept;
        Some(Box::new(Watched { town, obs, mask, build }))
    })
}

/// After the plan ran `a` (game thread): keep the last building's tile; in teacher mode write
/// the record (or count why there is none).
pub fn after(l: &'static Layout, a: &Action, w: Option<Box<Watched>>, r: &Result<Outcome, String>) {
    if !ACTIVE.load(Ordering::Acquire) || is_setup(a) {
        return;
    }
    with(|s| {
        if let (Action::Build { .. }, Ok(Outcome::Build { x, y, .. })) = (a, r) {
            s.game.last = Some((*x, *y));
        }
        if s.watch.is_none() || s.game.finished {
            return;
        }
        let tick = Ty::I32.read(l.tick).unwrap_or(0);
        if tick >= s.until as i64 {
            return;
        }
        let Ok(out) = r else { return };
        s.stats.executed += 1;
        s.game.acted = true;
        let Some(spec) = s.spec.as_ref() else { return };
        let unmapped = |s: &mut Stats, why: &str| *s.unmapped.entry(why.to_string()).or_insert(0) += 1;
        let Some(w) = w else {
            let why = match a {
                Action::Build { ty, .. } if !spec.space.types.iter().any(|t| t.0 == *ty) => format!("build type {ty} is not in the list"),
                Action::Build { .. } => "build: not read before it ran".into(),
                Action::Delete { .. } => "delete".into(),
                Action::CommandAt { id, .. } => format!("commandat {id} (delete 29 / production choice 33)"),
                Action::Command { id, .. } => format!("command {id}"),
                Action::CommandAs { .. } => "commandas".into(),
                _ => "not read before it ran".into(),
            };
            unmapped(&mut s.stats, &why);
            return;
        };
        let find = |want: Act| spec.acts.iter().position(|&b| b == want);
        let mut flags = 0u8;
        let mut xy = (-1i16, -1i16);
        let mut off = core::NO_OFF;
        let index = match (a, out) {
            (Action::Build { .. }, Outcome::Build { x, y, .. }) => {
                let (t, tiles) = w.build.expect("a build has its type");
                let home = s.game.home.unwrap_or((200, 200));
                if (x - home.0).abs().max((y - home.1).abs()) > s.home {
                    flags |= 2;
                    s.stats.outside_home += 1;
                }
                xy = (*x as i16, *y as i16);
                let best = tiles
                    .iter()
                    .enumerate()
                    .filter_map(|(i, t)| t.map(|p| (i, (p.0 - x).abs().max((p.1 - y).abs()))))
                    .min_by_key(|&(i, d)| (d, i));
                match best {
                    Some((anchor, d)) => {
                        off = d.clamp(0, core::NO_OFF as i32 - 1) as u16;
                        if d == 0 {
                            s.stats.exact += 1;
                        } else {
                            flags |= 4;
                            s.stats.off_by += d as u64;
                        }
                        find(Act::Build { t, anchor })
                    }
                    None => {
                        unmapped(&mut s.stats, "build: no anchor has a tile for its type");
                        return;
                    }
                }
            }
            (Action::Tax(v), _) => find(Act::Tax(*v)),
            (Action::Rations(v), _) => find(Act::Rations(*v)),
            (Action::Market { side, good, batches }, _) => {
                let Some(g) = spec.space.goods.iter().position(|x| x.1 == good.id) else {
                    unmapped(&mut s.stats, &format!("market good {} is not in the list", good.name));
                    return;
                };
                let n = core::BATCHES.iter().copied().min_by_key(|&n| ((n - batches).abs(), n)).unwrap_or(1);
                find(Act::Market { sell: *side == 1, g, n })
            }
            (Action::Sleep { kind, on }, _) => {
                let Some(k) = spec.space.sleep.iter().position(|x| x == kind) else {
                    unmapped(&mut s.stats, &format!("sleep kind {kind} is not in the list"));
                    return;
                };
                find(Act::Sleep { k, on: *on })
            }
            (Action::Gap(n), _) => find(Act::Gap(*n)),
            (Action::Side(n), _) => find(Act::Side(*n)),
            (Action::Reach(n), _) => find(Act::Reach(*n)),
            (Action::DeleteOf { ty, which }, _) => spec.space.types.iter().position(|t| t.0 == *ty).and_then(|t| find(Act::Delete { t, which: *which })),
            (Action::Make { ty, good }, _) => spec.space.types.iter().position(|t| t.0 == *ty).and_then(|t| {
                let p = crate::hands::products(spec.space.types[t].1).iter().position(|g| g == good)?;
                find(Act::Make { t, p })
            }),
            _ => None,
        };
        let Some(index) = index else {
            unmapped(&mut s.stats, "no entry in the list");
            return;
        };
        if !w.mask[index] {
            s.stats.outside_mask += 1;
        }
        *s.stats.mapped.entry(kind_name(spec.acts[index])).or_insert(0) += 1;
        let mut rec = record(&w.town, w.obs, w.mask, index, 0.0, 1);
        (rec.x, rec.y, rec.flags, rec.off) = (xy.0, xy.1, flags, off);
        let check = check_of(l, a, out, tick);
        moved(&mut s.game, spec.acts[index], w.town.tick);
        s.game.out.push_back((rec, check));
    });
}

// ---- commands ----

/// `policy ...` (pipe thread).
pub fn command(args: &[&str]) -> Result<String, String> {
    let l = layout()?;
    let num = |i: usize, what: &str| -> Result<i64, String> {
        let a = args.get(i).ok_or_else(|| format!("missing {what}"))?;
        shc_core::protocol::parse_int(a).ok_or_else(|| format!("not a number for {what}: {a:?}"))
    };
    let onoff = |i: usize| match args.get(i).copied() {
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        o => Err(format!("on or off, not {o:?}")),
    };
    match args.first().copied() {
        None => Ok(status()),
        Some("space") | Some("spec") => {
            if args.len() > 1 {
                let mut space = parse_space(l, &args[1..])?;
                if let Some(types) = with(|s| s.high.clone()) {
                    space.high = space.high_of(&types)?;
                }
                space.army = army_on();
                space.layout = with(|s| s.layout);
                space.wealth = wealth_on();
                space.info = with(|s| s.info);
                space.hands = with(|s| s.hands);
                space.view = with(|s| s.view);
                space.pictures = with(|s| s.pictures.clone());
                space.ground = with(|s| s.ground);
                space.jobs = with(|s| s.jobs);
                space.v9 = with(|s| s.v9);
                let kinds: Vec<(i32, i64)> = space.types.clone();
                let got = crate::gamethread::run(move || kinds.iter().map(|t| (t.0, t.1, crate::why::kind_of(l, t.0))).collect::<Vec<_>>())?;
                if let Some(bad) = got.iter().find(|g| g.1 != g.2) {
                    return Err(format!("type {} makes kind {}, not {}", bad.0, bad.2, bad.1));
                }
                // (Read for the info inputs; the lists do not depend on them unless info is on.)
                let kinds: Vec<(i32, i64)> = space.types.clone();
                let facts = crate::gamethread::run(move || {
                    kinds
                        .iter()
                        .map(|&(ty, kind)| {
                            let size = unsafe {
                                let f: unsafe extern "thiscall" fn(u32, i32) -> i32 = std::mem::transmute(l.fn_building_size as usize);
                                f(l.map, ty).max(1)
                            };
                            let cost: [i64; 5] = std::array::from_fn(|i| Ty::I32.read(l.building_costs + kind as u32 * 20 + 4 * i as u32).unwrap_or(0));
                            (crate::actions::takes_workers(l, kind as u32) != Some(false), size, cost)
                        })
                        .collect::<Vec<_>>()
                })?;
                space.workers = facts.iter().map(|f| f.0).collect();
                space.sizes = facts.iter().map(|f| f.1).collect();
                space.costs = facts.iter().map(|f| f.2).collect();
                set_space(space);
            }
            spec_json()
        }
        Some("load") => {
            let path = args.get(1).ok_or("policy load PATH")?;
            let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
            with(|s| {
                let spec = s.spec.as_ref().ok_or("set the action list first (policy space ...)")?;
                let net = Net::parse(&bytes, spec.names.len(), spec.acts.len(), spec.hash)?;
                let tree = if net.groups > 0 {
                    let tree = core::Tree::of(&spec.texts);
                    if tree.groups() != net.groups {
                        return Err(format!("the weights have {} group outputs; this action list's tree has {} ({} kinds, {} groups)", net.groups, tree.groups(), tree.kinds.len(), tree.mids.len()));
                    }
                    Some(tree)
                } else {
                    None
                };
                let r = Obj::new().bool("ok", true).int("n_obs", net.n_obs as i64).int("hash", net.hash as i64).int("h1", net.h1 as i64).int("h2", net.h2 as i64).int("params", net.p.len() as i64);
                // (A flat file's reply is as before trees.)
                let r = if net.groups > 0 { r.str("net", "tree").int("groups", net.groups as i64).raw("beta", &format!("{}", net.beta)) } else { r };
                let r = r.finish();
                s.net = Some(net);
                s.tree = tree;
                Ok(r)
            })
        }
        Some("every") => {
            let k = num(1, "ticks")?;
            if !(1..=24_000).contains(&k) {
                return Err("every takes 1..=24000 ticks".into());
            }
            with(|s| s.every = k as u32);
            Ok(status())
        }
        Some("until") => {
            let t = num(1, "tick")?;
            if !(1..=10_000_000).contains(&t) {
                return Err("until takes a tick, 1..=10000000".into());
            }
            with(|s| s.until = t as u32);
            Ok(status())
        }
        Some("seed") => {
            let v = num(1, "seed")?;
            with(|s| s.seed = v as u64);
            Ok(status())
        }
        Some("greedy") => {
            let on = onoff(1)?;
            with(|s| s.greedy = on);
            Ok(status())
        }
        Some("home") => {
            let r = num(1, "tiles")?;
            if !(1..=400).contains(&r) {
                return Err("home takes 1..=400 tiles".into());
            }
            with(|s| s.home = r as i32);
            Ok(status())
        }
        Some("record") => {
            let p = args.get(1).ok_or("policy record PATH | off")?;
            with(|s| s.record = (*p != "off").then(|| p.to_string()));
            Ok(status())
        }
        Some("watch") => {
            let p = args.get(1).ok_or("policy watch PATH | off")?;
            with(|s| -> Result<(), String> {
                if *p != "off" {
                    if s.on {
                        return Err("the policy is on: policy off first (watching is for plans)".into());
                    }
                    s.spec.as_ref().ok_or("set the action list first (policy space ...)")?;
                    s.watch = Some(p.to_string());
                } else {
                    s.watch = None;
                }
                Ok(())
            })?;
            activate(l)?;
            Ok(status())
        }
        Some("on") | Some("off") => {
            let on = args[0] == "on";
            with(|s| -> Result<(), String> {
                if on {
                    s.spec.as_ref().ok_or("set the action list first (policy space ...)")?;
                    s.net.as_ref().ok_or("load weights first (policy load PATH)")?;
                    if s.watch.is_some() {
                        return Err("watching: policy watch off first".into());
                    }
                }
                s.on = on;
                Ok(())
            })?;
            activate(l)?;
            Ok(status())
        }
        Some("exact") => {
            let on = onoff(1)?;
            EXACT.store(on, Ordering::Release);
            Ok(status())
        }
        Some("prefilter") => {
            let on = onoff(1)?;
            with(|s| s.prefilter = on);
            Ok(status())
        }
        Some("gap") => {
            // (The setting, and the game's gap from now: a game starts at the setting.)
            let n = match args.get(1).copied() {
                Some("0") => 0,
                Some("1") => 1,
                Some("2") => 2,
                _ => return Err("policy gap 0|1|2".into()),
            };
            with(|s| {
                s.gap = n;
                set_gap(&mut s.game, n);
            });
            Ok(status())
        }
        Some("dropwhy") => {
            DROP_WHY.store(onoff(1)?, Ordering::Release);
            Ok(status())
        }
        Some("layout" | "view") if args.get(1) == Some(&"every") => {
            let n: i64 = args.get(2).and_then(|v| v.parse().ok()).filter(|&n| n >= 0).ok_or_else(|| "policy view|layout every N: N ticks, 0 or more (0: every reading)".to_string())?;
            (if args[0] == "view" { &VIEW_EVERY } else { &LAYOUT_EVERY }).store(n, Ordering::Release);
            // (What is held was made at the old period: made again at the next reading.)
            with(|s| (s.game.view_held, s.game.layout_held) = (None, None));
            Ok(status())
        }
        Some("layout") => {
            let on = onoff(1)?;
            // (As `policy army`: a spec already set is made again.)
            let space = with(|s| {
                s.layout = on;
                s.spec.as_ref().filter(|sp| sp.space.layout != on).map(|sp| Space { layout: on, ..sp.space.clone() })
            });
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("army") => {
            let on = onoff(1)?;
            // (As `policy high`: a spec already set is made again.)
            ARMY.store(on, Ordering::Release);
            let space = with(|s| s.spec.as_ref().filter(|sp| sp.space.army != on).map(|sp| Space { army: on, ..sp.space.clone() }));
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("info") => {
            let on = onoff(1)?;
            let space = with(|s| {
                s.info = on;
                s.spec.as_ref().filter(|sp| sp.space.info != on).map(|sp| Space { info: on, ..sp.space.clone() })
            });
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("view") => {
            let on = onoff(1)?;
            let mut pictures: Vec<usize> = Vec::new();
            for a in &args[2..] {
                let i = view::picture_index(a).ok_or_else(|| format!("policy view on [ANCHOR...]: not an anchor with a place: {a:?}"))?;
                if !pictures.contains(&i) {
                    pictures.push(i);
                }
            }
            if !on && !pictures.is_empty() {
                return Err("policy view off takes no anchors".into());
            }
            pictures.sort_unstable();
            crate::nature::MARKING.store(on, Ordering::Release);
            let space = with(|s| {
                (s.view, s.pictures) = (on, pictures.clone());
                s.spec
                    .as_ref()
                    .filter(|sp| sp.space.view != on || sp.space.pictures != pictures)
                    .map(|sp| Space { view: on, pictures: pictures.clone(), ..sp.space.clone() })
            });
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("ground") if args.get(1).copied() == Some("show") => {
            let sp = with(|s| s.spec.as_ref().map(|sp| sp.space.clone())).ok_or("no action list yet: policy space ...")?;
            crate::gamethread::run(move || -> Result<String, String> {
                let player = crate::server::local_player(l)?;
                Ok(ground_show(l, player, &sp))
            })?
        }
        Some("ground") => {
            let on = onoff(1)?;
            let space = with(|s| {
                s.ground = on;
                s.spec.as_ref().filter(|sp| sp.space.ground != on).map(|sp| Space { ground: on, ..sp.space.clone() })
            });
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("jobs") => {
            let on = onoff(1)?;
            let space = with(|s| {
                s.jobs = on;
                s.spec.as_ref().filter(|sp| sp.space.jobs != on).map(|sp| Space { jobs: on, ..sp.space.clone() })
            });
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("econ9") => {
            let on = onoff(1)?;
            let space = with(|s| {
                s.v9 = on;
                s.spec.as_ref().filter(|sp| sp.space.v9 != on).map(|sp| Space { v9: on, ..sp.space.clone() })
            });
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("hands") => {
            let on = onoff(1)?;
            let space = with(|s| {
                s.hands = on;
                s.spec.as_ref().filter(|sp| sp.space.hands != on).map(|sp| Space { hands: on, ..sp.space.clone() })
            });
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("wealth") => {
            let on = onoff(1)?;
            WEALTH.store(on, Ordering::Release);
            let space = with(|s| s.spec.as_ref().filter(|sp| sp.space.wealth != on).map(|sp| Space { wealth: on, ..sp.space.clone() }));
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("high") => {
            let on = onoff(1)?;
            let types: Vec<i32> = args[2..].iter().map(|a| a.parse().map_err(|_| format!("policy high off | on [TYPE...]: not a build type: {a:?}"))).collect::<Result<_, _>>()?;
            if !on && !types.is_empty() {
                return Err("policy high off takes no types".into());
            }
            // (The action list changes with it: a spec already set is made again, which drops
            // weights made for the other list and turns the policy off, as `policy space` does.
            // The types are checked against it; without one, when it is set.)
            let space = with(|s| -> Result<Option<Space>, String> {
                let space = match s.spec.as_ref() {
                    Some(sp) => {
                        let high = if on { sp.space.high_of(&types)? } else { Vec::new() };
                        (high != sp.space.high).then(|| Space { high, ..sp.space.clone() })
                    }
                    None => None,
                };
                s.high = on.then_some(types);
                Ok(space)
            })?;
            if let Some(space) = space {
                set_space(space);
            }
            Ok(status())
        }
        Some("force") => {
            if args.get(1).copied() == Some("off") {
                with(|s| (s.force, s.force_used) = (None, false));
                return Ok(status());
            }
            let usage = "policy force K A [reseed S] | off";
            let k = num(1, "decision number K")?;
            let a = num(2, "action index A")?;
            let reseed = match args.get(3).copied() {
                None => None,
                Some("reseed") => Some(num(4, "seed")? as u64),
                Some(o) => return Err(format!("{usage}: not {o:?}")),
            };
            if k < 0 || a < 0 || args.len() > if reseed.is_some() { 5 } else { 3 } {
                return Err(usage.into());
            }
            with(|s| -> Result<(), String> {
                if let Some(n) = s.spec.as_ref().map(|sp| sp.acts.len()) {
                    if a as usize >= n {
                        return Err(format!("action {a}: the list has {n} actions"));
                    }
                }
                (s.force, s.force_used) = (Some(core::Force { k: k as u64, a: a as usize, reseed }), false);
                Ok(())
            })?;
            Ok(status())
        }
        Some("stats") => Ok(stats_json()),
        Some("spotcheck") => {
            let ty = num(1, "building type")? as i32;
            let step = if args.len() > 2 { num(2, "step")?.clamp(1, 50) as i32 } else { 4 };
            let r_home = with(|s| s.home);
            crate::gamethread::run(move || -> Result<String, String> {
                let player = crate::server::local_player(l)?;
                let b = own(l, player);
                let home = b.iter().find(|r| r.0 == PILE).or(b.iter().find(|r| r.0 == KEEP)).map(|r| (r.1, r.2)).ok_or("no stockpile or keep: no game?")?;
                Ok(detail::spotcheck(l, player, home, r_home, ty, step))
            })?
        }
        Some(o) => Err(format!("policy takes space, spec, load, every, until, seed, greedy, home, record, watch, on, off, prefilter, gap, layout, wealth, info, hands, view, ground, high, army, force, stats or spotcheck, not {o:?}")),
    }
}

/// The tick hook in, and the fast flag as the settings say.
fn activate(l: &'static Layout) -> Result<(), String> {
    let active = with(|s| s.on || s.watch.is_some());
    if active {
        crate::gamethread::run(move || crate::schedule::install(l))??;
    }
    ACTIVE.store(active, Ordering::Release);
    Ok(())
}

/// `types T:K,... goods NAME,... sleep K,...`
fn parse_space(l: &'static Layout, args: &[&str]) -> Result<Space, String> {
    let usage = "policy space types TYPE:KIND,... goods NAME,... sleep KIND,...";
    let mut s = Space::default();
    let mut i = 0;
    while i < args.len() {
        let list = args.get(i + 1).ok_or(usage)?;
        let items = list.split(',').filter(|x| !x.is_empty());
        match args[i] {
            "types" => {
                for it in items {
                    let (t, k) = it.split_once(':').ok_or_else(|| format!("{it:?}: TYPE:KIND"))?;
                    let t: i32 = t.parse().map_err(|_| format!("bad type {t:?}"))?;
                    let k: i64 = k.parse().map_err(|_| format!("bad kind {k:?}"))?;
                    if l.unsupported_build_types.iter().any(|&(a, b)| (a as i32..=b as i32).contains(&t)) {
                        return Err(format!("building type {t} needs extra parameters that are not mapped"));
                    }
                    s.types.push((t, k));
                }
            }
            "goods" => {
                for it in items {
                    let g = crate::server::good_arg(l, it)?;
                    if g.id == l.good_gold {
                        return Err("gold is not traded".into());
                    }
                    s.goods.push((g.name.to_string(), g.id));
                }
            }
            "sleep" => {
                for it in items {
                    let k: u32 = it.parse().map_err(|_| format!("bad kind {it:?}"))?;
                    if k >= l.sleep_kinds {
                        return Err(format!("sleep kinds are 0..{}", l.sleep_kinds));
                    }
                    s.sleep.push(k);
                }
            }
            o => return Err(format!("{usage}: not {o:?}")),
        }
        i += 2;
    }
    if s.types.is_empty() {
        return Err(usage.into());
    }
    let mut seen = s.types.iter().map(|t| t.0).collect::<Vec<_>>();
    seen.sort();
    seen.dedup();
    if seen.len() != s.types.len() {
        return Err("a type is given twice".into());
    }
    Ok(s)
}

fn set_space(space: Space) {
    let acts = core::actions(&space);
    let texts: Vec<String> = acts.iter().map(|&a| core::text(&space, a)).collect();
    let names = core::obs_names(&space);
    let hash = core::spec_hash(&names, &texts);
    with(|s| {
        if s.spec.as_ref().is_some_and(|old| old.hash != hash) {
            s.net = None; // weights for another list
            s.tree = None;
            s.on = false;
        }
        s.spec = Some(Spec { space, acts, texts, names, hash });
    });
    ACTIVE.store(with(|s| s.on || s.watch.is_some()), Ordering::Release);
}

fn spec_json() -> Result<String, String> {
    with(|s| {
        let spec = s.spec.as_ref().ok_or("no action list yet: policy space types T:K,... goods NAME,... sleep K,...")?;
        let o = Obj::new()
            .bool("ok", true)
            .int("n_obs", spec.names.len() as i64)
            .int("n_act", spec.acts.len() as i64)
            .int("every", s.every as i64)
            .int("until", s.until as i64)
            .int("home", s.home as i64)
            .int("near", NEAR as i64)
            .int("hash", spec.hash as i64)
            .raw("anchors", &array(ANCHORS.iter().enumerate().filter(|&(i, _)| i < BASE_ANCHORS || (i == A_HIGH && spec.space.has_high()) || (MORE_ANCHORS.contains(&i) && spec.space.hands)).map(|(_, a)| string(a))))
            .raw("pictures", &array(if spec.space.view { view::anchors(&spec.space) } else { Vec::new() }.into_iter().map(|i| string(ANCHORS[i]))))
            .raw("obs", &array(spec.names.iter().map(|n| string(n))))
            .raw("actions", &array(spec.texts.iter().map(|t| string(t))));
        // (The `high` types, only with it on: off, the reply is as before it existed.)
        Ok(if spec.space.has_high() { o.raw("high", &array(spec.space.high.iter().map(|&t| spec.space.types[t].0.to_string()))) } else { o }.finish())
    })
}

fn status() -> String {
    with(|s| {
        let o = Obj::new()
            .bool("ok", true)
            .bool("on", s.on)
            .bool("watching", s.watch.is_some())
            .bool("spec", s.spec.is_some())
            .bool("weights", s.net.is_some())
            .str("net", match &s.net {
                None => "none",
                Some(n) if n.groups > 0 => "tree",
                Some(_) => "flat",
            })
            .raw("beta", &s.net.as_ref().filter(|n| n.groups > 0).map_or("null".into(), |n| format!("{}", n.beta)))
            .int("every", s.every as i64)
            .int("until", s.until as i64)
            .int("seed", s.seed as i64)
            .bool("greedy", s.greedy)
            .bool("prefilter", s.prefilter)
            .int("gap", s.gap as i64)
            .int("home", s.home as i64);
        let o = match &s.high {
            None => o.bool("high", false),
            Some(types) if types.is_empty() => o.str("high", "all"),
            Some(types) => o.raw("high", &array(types.iter().map(|t| t.to_string()))),
        };
        let o = o.bool("army", army_on()).bool("layout", s.layout).bool("wealth", wealth_on()).bool("info", s.info).bool("hands", s.hands).bool("view", s.view).bool("ground", s.ground).bool("jobs", s.jobs).bool("econ9", s.v9).raw("pictures", &array(s.pictures.iter().map(|&i| string(ANCHORS[i]))));
        let o = o.int("view_every", VIEW_EVERY.load(Ordering::Acquire)).int("layout_every", LAYOUT_EVERY.load(Ordering::Acquire));
        let o = match s.force {
            Some(f) => o.raw(
                "force",
                &Obj::new().int("k", f.k as i64).int("a", f.a as i64).raw("reseed", &f.reseed.map_or("null".to_string(), |v| v.to_string())).bool("used", s.force_used).finish(),
            ),
            None => o.raw("force", "null"),
        };
        let o = match (&s.record, &s.watch) {
            (_, Some(w)) => o.str("file", w),
            (Some(r), None) => o.str("file", r),
            _ => o.raw("file", "null"),
        };
        o.finish()
    })
}

fn stats_json() -> String {
    with(|s| {
        let st = &s.stats;
        let map = |m: &BTreeMap<&'static str, u64>| {
            let mut o = Obj::new();
            for (k, v) in m {
                o = o.int(k, *v as i64);
            }
            o.finish()
        };
        let smap = |m: &BTreeMap<String, u64>| {
            let mut o = Obj::new();
            for (k, v) in m {
                o = o.int(k, *v as i64);
            }
            o.finish()
        };
        let o = Obj::new()
            .bool("ok", true)
            .int("decisions", st.decisions as i64)
            .int("decide_us", (st.decide_ns / 1000) as i64)
            .int("read_us", (st.read_ns / 1000) as i64)
            .int("view_us", (st.view_ns / 1000) as i64)
            .int("walks_us", (st.walks_ns / 1000) as i64)
            .int("found_us", (st.found_ns / 1000) as i64)
            .int("held", st.held as i64)
            .raw("view_parts_us", &format!("[{}]", st.view_parts.iter().map(|n| (n / 1000).to_string()).collect::<Vec<_>>().join(",")))
            .int("max_decide_us", (st.max_decide_ns / 1000) as i64)
            .int("searches", st.searches as i64)
            .int("search_us", (st.search_ns / 1000) as i64)
            .int("placement_checks", st.placements as i64)
            .int("tiles_skipped", st.skipped as i64)
            .raw("searches_failed", &{
                let mut o = Obj::new();
                for (k, v) in &st.failed {
                    o = o.int(&k.to_string(), *v as i64);
                }
                o.finish()
            })
            .int("dropped_builds", st.dropped as i64)
            .raw("drops_later", &{
                let mut o = Obj::new();
                for (k, v) in &st.drops_later {
                    o = o.raw(k, &format!("[{},{}]", v.0, v.1));
                }
                o.finish()
            })
            .raw("delete_drops", &array(st.delete_drops.iter().map(|(k, n)| format!("[{},{},{},{}]", k.0, k.1, string(&k.2), n))))
            .raw("drops", &array(st.drops.iter().map(|(k, n)| format!("[{},{},{},{},{},{},{},{}]", k.0, string(k.1), k.2, k.3, k.4, string(k.5), string(k.6), n))))
            .int("known_failed", st.known_failed as i64)
            .int("nowhere", st.nowhere as i64)
            .int("nowhere_checks", st.nowhere_checks as i64)
            .int("nowhere_us", (st.nowhere_ns / 1000) as i64)
            .int("remembered", s.game.fails.len() as i64)
            .raw("chosen", &map(&st.chosen))
            .raw("refused", &smap(&st.refused))
            .int("records", st.records as i64)
            .int("plan_actions", st.executed as i64)
            .raw("mapped", &map(&st.mapped))
            .raw("unmapped", &smap(&st.unmapped))
            .int("outside_mask", st.outside_mask as i64)
            .int("anchor_exact", st.exact as i64)
            .int("anchor_off_tiles", st.off_by as i64)
            .int("outside_home", st.outside_home as i64)
            .int("nothing_records", st.noops as i64)
            .int("obs_reads", st.reads as i64)
            .raw("obs_us", &{
                let mut o = Obj::new();
                for (k, name) in OBS_GROUPS.iter().enumerate() {
                    o = o.int(name, (st.obs_ns[k] / 1000) as i64);
                }
                o.finish()
            })
            .bool("finished", s.game.finished);
        let o = if s.spec.as_ref().is_some_and(|sp| sp.space.has_high()) {
            let (tiles, at) = s.game.high.as_ref().map_or((0, None), |h| (h.tiles.len(), h.tiles.first().copied()));
            o.raw(
                "high",
                &Obj::new()
                    .int("tiles", tiles as i64)
                    .raw("anchor", &at.map_or("null".to_string(), |(x, y)| format!("[{x},{y}]")))
                    .int("searches", st.high_searches as i64)
                    .int("failed", st.high_failed as i64)
                    .finish(),
            )
        } else {
            o
        };
        let o = if s.spec.as_ref().is_some_and(|sp| sp.space.layout) {
            o.raw(
                "layout",
                &Obj::new()
                    .int("gap", s.game.gap as i64)
                    .int("reads", st.layout_reads as i64)
                    .int("searches", st.layout_searches as i64)
                    .int("us", (st.layout_ns / 1000) as i64)
                    .finish(),
            )
        } else {
            o
        };
        let o = if s.spec.as_ref().is_some_and(|sp| sp.space.info) {
            o.raw("info", &Obj::new().int("reads", st.info_reads as i64).int("sites_counts", st.info_sites as i64).int("us", (st.info_ns / 1000) as i64).finish())
        } else {
            o
        };
        let o = if st.forced + st.force_not_possible > 0 { o.int("forced", st.forced as i64).int("force_not_possible", st.force_not_possible as i64) } else { o };
        match &st.error {
            Some(e) => o.str("error", e).finish(),
            None => o.finish(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::refresh_due;
    #[test]
    fn held_inputs_are_made_again_at_the_first_reading_of_each_period_and_always_with_the_setting_off() {
        // Off: every reading.
        assert!(refresh_due(Some(0), 0, 50));
        // Every 200, decisions every 50: ticks 0, 200, 400 make them, the rest hold.
        let mut held = None;
        let made: Vec<i64> = (0..10)
            .map(|k| k * 50)
            .filter(|&t| {
                let due = refresh_due(held, 200, t);
                if due {
                    held = Some(t.div_euclid(200));
                }
                due
            })
            .collect();
        assert_eq!(made, vec![0, 200, 400]);
        // A reading that skips a multiple (decisions every 150) makes them at the first one after.
        assert!(refresh_due(Some(0), 200, 300));
        assert!(!refresh_due(Some(1), 200, 350));
    }

    use super::{gap_for, ring, ARMOURY, GRANARY, PILE};
    use crate::policy::core::gap_clear;

    /// A toy buildings layer: 12 x 12, record ids on tiles, off the map past the edge.
    fn layer(buildings: &[(i64, i32, i32, i32)]) -> impl Fn(i32, i32) -> Option<i64> + '_ {
        move |x, y| {
            if !(0..12).contains(&x) || !(0..12).contains(&y) {
                return None;
            }
            Some(buildings.iter().find(|b| (b.1..b.1 + b.3).contains(&x) && (b.2..b.2 + b.3).contains(&y)).map_or(0, |b| b.0))
        }
    }

    /// The search's ring loop on the toy layer: the first tile from (ax, ay) whose footprint is
    /// free and keeps the gap.
    fn nearest(at: &impl Fn(i32, i32) -> Option<i64>, ax: i32, ay: i32, size: i32, gap: i32) -> Option<(i32, i32)> {
        let free = |x: i32, y: i32| (y..y + size).all(|v| (x..x + size).all(|u| at(u, v) == Some(0)));
        let mut found = None;
        for r in 0..12 {
            if ring(r, |dx, dy| {
                let (x, y) = (ax + dx, ay + dy);
                let ok = free(x, y) && gap_clear(x, y, size, gap, at);
                if ok {
                    found = Some((x, y));
                }
                ok
            }) {
                break;
            }
        }
        found
    }

    #[test]
    fn gap_zero_changes_nothing() {
        let b = [(7, 4, 4, 3)];
        let at = layer(&b);
        for (x, y) in [(1, 4), (7, 4), (4, 1), (7, 7), (0, 0)] {
            assert!(gap_clear(x, y, 3, 0, &at));
        }
        // (The plain search takes the tile touching the building.)
        assert_eq!(nearest(&at, 7, 4, 3, 0), Some((7, 4)));
    }

    #[test]
    fn gap_one_refuses_a_site_touching_a_building_and_takes_the_next_nearest() {
        // A 3 x 3 building at (4..6, 4..6).
        let b = [(7, 4, 4, 3)];
        let at = layer(&b);
        // Touching an edge, or only a corner: refused with gap 1.
        assert!(!gap_clear(7, 4, 3, 1, &at));
        assert!(!gap_clear(7, 7, 3, 1, &at));
        assert!(!gap_clear(1, 1, 3, 1, &at));
        // One free tile between: allowed with gap 1, refused with gap 2.
        assert!(gap_clear(8, 4, 3, 1, &at));
        assert!(!gap_clear(8, 4, 3, 2, &at));
        assert!(gap_clear(9, 4, 2, 2, &at));
        // The map's edge does not count.
        assert!(gap_clear(0, 9, 3, 2, &at));
        // From (7, 4): gap 0 takes (7, 4) itself; gap 1 the nearest site one tile off the building.
        assert_eq!(nearest(&at, 7, 4, 3, 1), Some((8, 3)));
        let got = nearest(&at, 7, 4, 3, 1).unwrap();
        assert!(gap_clear(got.0, got.1, 3, 1, &at) && !gap_clear(got.0, got.1, 3, 2, &at));
        // Two buildings with no room between them for a gap: the search goes past them.
        let b2 = [(7, 4, 4, 3), (8, 8, 4, 3)];
        let at2 = layer(&b2);
        let plain = nearest(&at2, 7, 7, 1, 0).unwrap();
        assert_eq!(plain, (7, 7));
        assert!(!gap_clear(7, 7, 1, 1, &at2));
        let got = nearest(&at2, 7, 7, 1, 1).unwrap();
        assert!(got != plain && gap_clear(got.0, got.1, 1, 1, &at2));
    }

    #[test]
    fn types_placed_beside_their_own_kind_keep_no_gap() {
        let town = [(41, 200, 300), (PILE, 210, 300), (GRANARY, 215, 300), (ARMOURY, 220, 300)];
        // Stockpile, granary (one stands), armoury (one stands): their own rule, whatever the gap.
        for ty in [52, 80, 81] {
            assert_eq!(gap_for(ty, &town, 2), 0);
        }
        // The first granary and the first armoury may go anywhere: they keep the gap.
        assert_eq!(gap_for(80, &[(41, 200, 300), (PILE, 210, 300)], 2), 2);
        assert_eq!(gap_for(81, &[(41, 200, 300), (PILE, 210, 300)], 1), 1);
        // Any other type keeps it.
        for ty in [54, 51, 77, 90] {
            assert_eq!(gap_for(ty, &town, 1), 1);
        }
    }

    #[test]
    fn ring_gives_the_old_square_loop_s_tiles_in_its_order() {
        for r in 0..6i32 {
            let mut old = Vec::new();
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) == r {
                        old.push((dx, dy));
                    }
                }
            }
            let mut new = Vec::new();
            ring(r, |dx, dy| {
                new.push((dx, dy));
                false
            });
            assert_eq!(new, old, "ring {r}");
        }
        let mut n = 0;
        assert!(ring(3, |_, _| {
            n += 1;
            n == 5
        }));
        assert_eq!(n, 5);
    }
}
