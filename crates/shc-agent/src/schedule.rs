//! The plan: actions that run on exact game ticks.
//!
//! The game's update calls its tick step (`fn_tick`) from one place (`tick_call`, `call rel32`).
//! `install` points that one call at [`tick_hook`], which calls the game's tick step and then
//! runs the actions planned for the tick that just ended, still on the game thread and before
//! the next tick. The game is deterministic (the same start and the same commands on the same
//! ticks give the same game at any speed), so a plan replays exactly. `uninstall` puts the call
//! back.
//!
//! A plan is armed or not. `at` adds actions; `restart` disarms, starts the map and arms again
//! before the first tick, so a plan written before a restart runs from tick 0 of the new game.
//! An action whose tick has already passed when the hook sees it is recorded as missed, never
//! run late.
//!
//! The queue is the plan's other half: ordered steps with no ticks. Each tick, after the timed
//! actions, the step at the head of each lane runs if the game allows it now, and otherwise
//! waits there: a building is placed on the first tick its cost is in the stores, as a player
//! clicking as soon as they can would. A step the game refuses for another reason (the ground is
//! taken) is recorded as failed and the lane moves on. So a build order is an order, not a
//! timetable: changing one step does not break the timing of the rest. What the queue did is
//! recorded with the tick it happened on, and `at` those ticks replays the same game.

use std::collections::{BTreeMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering};
use std::sync::Mutex;

use shc_core::addresses::Layout;
use shc_core::json::{string, Obj};

use crate::actions::Action;
use crate::mem::Ty;

/// Results kept (the oldest go first).
const KEEP: usize = 200_000;

struct Entry {
    text: String,
    action: Action,
    /// The tick a building that could not be paid for was first due (it waits for its cost).
    since: Option<u32>,
}

/// Lanes of the queue: each runs its own steps in order, all lanes side by side.
pub const LANES: usize = 8;
/// Ticks a step may wait at the head of its lane before it is dropped as failed (5 months).
const PATIENCE: u32 = 4000;

/// One queued step.
pub enum Step {
    /// A player action: runs when the game allows it.
    Do(Action),
    /// Wait until the game reaches this tick.
    Tick(u32),
    /// Wait until something a player reads off the screen is as asked.
    When { what: What, mode: Mode, n: i64 },
}

/// What a `wait` step looks at: numbers a player sees at a glance.
#[derive(Clone, Copy)]
pub enum What {
    /// The stock of a good (gold too).
    Good(u32),
    People,
    /// The popularity number, 0..=100.
    Popularity,
    /// All the food in the granary.
    Food,
    /// The popularity report's total: the points popularity moves by each month.
    Mood,
    /// Housing not yet lived in (housing less people).
    Beds,
    /// The player's buildings with fewer workers than they take (the sign over a building with
    /// nobody to work it): all of them, or those of one kind.
    Unstaffed,
    UnstaffedOf(i64),
    /// Stockpile piles with nothing on them (a stockpile is four piles; a pile takes one good).
    Piles,
    /// Peasants with no job (the crowd at the campfire).
    Idle,
    /// Ale coverage and religion coverage in percent, as the popularity report has them.
    Ale,
    Blessed,
    /// One line of the popularity report, by its name there (food, tax, crowding, fear,
    /// religion, ale: points a month; work_speed: percent).
    Report(&'static str),
    /// Housing, and the jobs the player's buildings have and those with nobody in them.
    Housing,
    Jobs,
    JobsOpen,
    /// Room left in the granaries, in units of food, and in the armouries, in weapons.
    GranaryRoom,
    ArmoryRoom,
    /// How many buildings of one kind the player has.
    Built(i64),
    /// One field of one building, named by its kind and origin tile as the plan placed it
    /// (building.rs). No such building: nothing to read, so the wait holds.
    At { kind: i64, x: i64, y: i64, field: crate::building::Field },
    /// Trees standing, trees near your woodcutter's huts, animals (nature.rs).
    Nature(crate::nature::Count),
    /// A number of the economy book (econ.rs `WAITS`): food months left, food eaten and ale this
    /// month and last, taxes, the exact popularity and its change, events, the campfire.
    Econ(&'static str),
}

/// A granary's and an armoury's record keep what they hold at the same place as a pile. A granary
/// takes 250 units of food and an armoury 50 weapons, of any kinds (found 2026-12-09: a granary
/// with 78 cheese + 89 apples said 167, and stopped at 250 with 86 cheese + 164 bread; an armoury
/// stopped at 50 with 25 bows + 25 spears).
const GRANARY: (i64, i64) = (19, 250);
const ARMORY: (i64, i64) = (11, 50);

fn room(l: &Layout, player: u32, (kind, holds): (i64, i64)) -> i64 {
    let mut n = 0;
    own(l, player, |rec, k| {
        if k == kind {
            n += holds - word(rec + PILE_AMOUNT).clamp(0, holds);
        }
    });
    n
}

/// A 16-bit value of the game's own tables, read in place. Only for addresses inside the
/// building and unit tables (fixed arrays in the game's data section): the checked reads of
/// `mem` cost a system call each, far too much for a look through every record on game ticks
/// (2,500 unit records every 8th tick added 5 s to a 7 s game).
fn word(addr: u32) -> i64 {
    unsafe { (addr as *const i16).read_unaligned() as i64 }
}

/// Each of `player`'s building records: its address and kind. Reads two words a record and
/// leaves the rest to the caller (a wait looks every few ticks of a whole game).
fn own(l: &Layout, player: u32, mut each: impl FnMut(u32, i64)) {
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    for id in 1..=last {
        let rec = l.buildings + id * l.building_stride;
        if word(rec + l.building.owner) == player as i64 {
            each(rec, word(rec + l.building.kind));
        }
    }
}

fn unstaffed(l: &Layout, player: u32, of: Option<i64>) -> i64 {
    let mut n = 0;
    own(l, player, |rec, k| {
        if of.map_or(true, |want| want == k) {
            if word(rec + l.building.workers_have) < word(rec + l.building.workers_need) {
                n += 1;
            }
        }
    });
    n
}

impl What {
    /// Looks that go through every building or unit: a wait takes them every 8th tick only.
    fn scans(self) -> bool {
        matches!(
            self,
            What::Unstaffed
                | What::UnstaffedOf(_)
                | What::Piles
                | What::Idle
                | What::GranaryRoom
                | What::ArmoryRoom
                | What::Jobs
                | What::JobsOpen
                | What::Built(_)
                | What::Nature(_)
        )
    }
}

/// A stockpile pile's record: its kind, and where it keeps how much is on it (0 = empty; found
/// 2026-12-09: three wood piles of 27 + 48 + 17 with 92 wood in the stores, capacity at +0x19C).
const PILE_KIND: i64 = 10;
const PILE_AMOUNT: u32 = 0x198;
const PEASANT: i64 = 1;

/// How a `wait` step compares what it looks at with its number.
#[derive(Clone, Copy)]
pub enum Mode {
    /// At least the number.
    AtLeast,
    /// Under the number.
    Below,
    /// Risen by the number since the step came to the head of its lane.
    Up,
    /// Fallen by the number since then.
    Down,
    /// Not changed for this many ticks.
    Still,
}

pub(crate) fn look(l: &Layout, player: u32, what: What) -> Option<i64> {
    let field = |name: &str| l.addr(player, l.field(name)?.offset).and_then(|a| Ty::I32.read(a));
    match what {
        What::Good(id) => Some(crate::server::stock(l, player, id).1),
        What::People => field("people"),
        // (The `popularity` in the state reply is a copy for the display that stays 0: the real
        // one is 0..10000, shown to the player as 0..100.)
        What::Popularity => Some(crate::econ::popularity(l, player) / 100),
        // The granary's four foods, added up (the popularity report's own food field is not a count).
        What::Food => Some(
            l.goods
                .iter()
                .filter(|g| matches!(g.name, "bread" | "cheese" | "meat" | "apples"))
                .map(|g| crate::server::stock(l, player, g.id).1.max(0))
                .sum(),
        ),
        What::Mood => crate::server::mood(l, player),
        What::Beds => Some(field("housing")? - field("people")?),
        What::Unstaffed => Some(unstaffed(l, player, None)),
        What::UnstaffedOf(kind) => Some(unstaffed(l, player, Some(kind))),
        What::Piles => {
            let mut n = 0;
            own(l, player, |rec, k| {
                if k == PILE_KIND && word(rec + PILE_AMOUNT) == 0 {
                    n += 1;
                }
            });
            Some(n)
        }
        What::Idle => Some(
            (1..l.unit_count)
                .map(|id| l.units + id * l.unit_stride)
                .filter(|&u| word(u + l.unit.state) != 0 && word(u + l.unit.kind) == PEASANT && word(u + l.unit.owner) == player as i64)
                .count() as i64,
        ),
        What::Ale => crate::server::report(l, player, "ale_coverage"),
        What::Blessed => l.addr(player, l.popularity.religion).and_then(|a| Ty::I32.read(a)),
        What::Report(name) => crate::server::report(l, player, name),
        What::Housing => field("housing"),
        What::Jobs | What::JobsOpen => {
            let mut n = 0;
            own(l, player, |rec, _| {
                let need = word(rec + l.building.workers_need).max(0);
                n += if matches!(what, What::Jobs) { need } else { (need - word(rec + l.building.workers_have)).max(0) };
            });
            Some(n)
        }
        What::GranaryRoom => Some(room(l, player, GRANARY)),
        What::ArmoryRoom => Some(room(l, player, ARMORY)),
        What::Built(kind) => Some(crate::building::count(l, player, kind)),
        // Read in `run_queue`, which keeps where the building was found.
        What::At { .. } => None,
        What::Nature(c) => crate::nature::look(l, player, c),
        What::Econ(name) => crate::econ::look(l, player, name),
    }
}

struct Queued {
    text: String,
    step: Step,
    /// The tick it reached the head of its lane.
    since: Option<u32>,
    /// What a `wait ... up|down` step saw on that tick.
    base: Option<i64>,
    /// What a `wait ... still` step last saw, and the tick it became that.
    same: Option<(i64, u32)>,
    /// The building record a `wait at:...` step found last.
    found: Option<u32>,
    /// What a `wait` step saw when its turn came, and the least and most it saw while it held.
    seen: Option<(i64, i64, i64)>,
}

#[derive(Default)]
struct Plan {
    armed: bool,
    /// By (tick, order added).
    pending: BTreeMap<(u32, u64), Entry>,
    next: u64,
    /// JSON lines: {"tick", "cmd", "ok", ...reply or "error"}.
    results: Vec<String>,
    /// Results dropped from the front once over `KEEP`.
    dropped: usize,
    /// The queue's lanes (see the module notes).
    lanes: Vec<VecDeque<Queued>>,
    /// Ticks a queued step may wait before it is dropped; `None` = `PATIENCE`.
    patience: Option<u32>,
    /// The tick the queue last placed a building.
    last_build: Option<u32>,
    /// Repeating rules (see `Rule`).
    rules: Vec<Rule>,
}

static PLAN: Mutex<Option<Plan>> = Mutex::new(None);
static LAYOUT: AtomicPtr<Layout> = AtomicPtr::new(std::ptr::null_mut());
/// The call's original target, 0 while not installed.
static ORIG: AtomicU32 = AtomicU32::new(0);
/// How many tick hooks are running (the game may pump messages inside its tick step).
static INSIDE: AtomicI32 = AtomicI32::new(0);

/// Set by the `norush` action: until the game's no-rush countdown ends, every tick takes any
/// troop out of play (the start's troops arrive over the first ticks; a multiplayer no-rush
/// game has none until it ends). Cleared when a new game starts.
static NORUSH: AtomicBool = AtomicBool::new(false);
/// Unit types the sweep also takes out (for experiments: hovels' families offline).
static EXTRA: Mutex<Vec<i16>> = Mutex::new(Vec::new());

/// A saved game: the game's whole data section as it stood at the end of one tick (after that
/// tick's timed actions, before the queue), with the little the agent keeps beside it.
///
/// The game keeps its state in fixed tables in its data section (25 MB in 1.1), so copying that
/// section back puts the game back at that tick, in a few milliseconds and without the lobby or
/// the map loading again. It is only valid in the game process that made it, and only while that
/// match is still the one running (loading swaps the memory of a running match).
struct Saved {
    tick: u32,
    data: Vec<u8>,
    norush: bool,
    extra: Vec<i16>,
    last_build: Option<u32>,
    /// Saved as the game went into its first tick (`at 0 save`), before the tick step, where
    /// every other save is made after it: such a save is loaded at the same point of a tick.
    before: bool,
}

/// How many saved games are kept (each is the size of the data section).
pub const SLOTS: usize = 4;
static SAVED: Mutex<Vec<Option<Saved>>> = Mutex::new(Vec::new());
/// Slot to save into / load from at the end of the next tick, or -1.
static SAVE_REQ: AtomicI32 = AtomicI32::new(-1);
static LOAD_REQ: AtomicI32 = AtomicI32::new(-1);
/// Saves and loads done so far (callers wait on these).
static SAVES: AtomicU32 = AtomicU32::new(0);
static LOADS: AtomicU32 = AtomicU32::new(0);

/// The game's writable data section: (address, size), from the headers of its image.
pub fn data_section() -> Option<(u32, u32)> {
    const BASE: u32 = 0x40_0000;
    let u32_at = |a: u32| Ty::I32.read(a).map(|v| v as u32);
    let pe = BASE + u32_at(BASE + 0x3C)?;
    if crate::mem::read(BASE, 2)? != b"MZ" || crate::mem::read(pe, 4)? != b"PE\0\0" {
        return None;
    }
    let head = crate::mem::read(pe + 4, 20)?;
    let sections = u16::from_le_bytes([head[2], head[3]]) as u32;
    let optional = u16::from_le_bytes([head[16], head[17]]) as u32;
    let table = pe + 24 + optional;
    for i in 0..sections {
        let s = crate::mem::read(table + 40 * i, 40)?;
        if &s[..6] == b".data\0" {
            let size = u32::from_le_bytes([s[8], s[9], s[10], s[11]]);
            let at = u32::from_le_bytes([s[12], s[13], s[14], s[15]]);
            return Some((BASE + at, size));
        }
    }
    None
}

/// Ask for a save into `slot` at the end of this tick (from a planned action) or of the next
/// one. Returns the number of saves done so far: it is done when `saves()` passes that.
pub fn request_save(slot: usize) -> Result<u32, String> {
    if slot >= SLOTS {
        return Err(format!("slots are 0..={}", SLOTS - 1));
    }
    if data_section().is_none() {
        return Err("cannot find the game's data section".into());
    }
    SAVE_REQ.store(slot as i32, Ordering::Release);
    Ok(SAVES.load(Ordering::Acquire))
}

/// Ask for `slot` to be loaded at the end of the next tick; like `request_save`.
pub fn request_load(slot: usize) -> Result<(u32, u32), String> {
    let g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Some(s)) = g.get(slot) else { return Err(format!("nothing is saved in slot {slot}")) };
    LOAD_REQ.store(slot as i32, Ordering::Release);
    Ok((LOADS.load(Ordering::Acquire), s.tick))
}

pub fn loads() -> u32 {
    LOADS.load(Ordering::Acquire)
}

/// [[slot, tick, bytes]...] of what is saved.
pub fn saved() -> String {
    let g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    shc_core::json::array(
        g.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|s| format!("[{i},{},{}]", s.tick, s.data.len()))),
    )
}

/// Drop one saved game, or all (`None`).
pub fn drop_saved(slot: Option<usize>) {
    let mut g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    match slot {
        Some(i) if i < g.len() => g[i] = None,
        Some(_) => {}
        None => g.clear(),
    }
}

/// Time spent inside the game's tick step, and how many ran (for `perf`).
static TICK_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Upper edges (microseconds) of the gap buckets; the last bucket is everything longer.
pub const GAP_EDGES: [u64; 6] = [50, 200, 1000, 5000, 20000, 100000];
type Gaps = (Option<std::time::Instant>, [(u64, u64); 7]);
static GAPS: Mutex<Gaps> = Mutex::new((None, [(0, 0); 7]));

/// [[count, microseconds]...] of tick-to-tick gaps by bucket.
pub fn gaps() -> String {
    let g = GAPS.lock().unwrap_or_else(|e| e.into_inner());
    shc_core::json::array(g.1.iter().map(|(n, us)| format!("[{n},{us}]")))
}

/// (ticks run under the hook, nanoseconds spent in the game's tick step) since the agent loaded.
pub fn perf() -> (u64, u64) {
    (TICKS.load(Ordering::Relaxed), TICK_NS.load(Ordering::Relaxed))
}

/// Do the save that was asked for, if any. Game thread, between two ticks.
fn save_pending(l: &Layout, before: bool) {
    let slot = SAVE_REQ.swap(-1, Ordering::AcqRel);
    if slot < 0 {
        return;
    }
    let Some((at, size)) = data_section() else { return };
    let mut data = vec![0u8; size as usize];
    // The section is part of the game's image: always mapped.
    unsafe { std::ptr::copy_nonoverlapping(at as usize as *const u8, data.as_mut_ptr(), size as usize) };
    let s = Saved {
        tick: Ty::I32.read(l.tick).unwrap_or(0) as u32,
        data,
        norush: NORUSH.load(Ordering::Acquire),
        extra: EXTRA.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        last_build: with(|p| p.last_build),
        before,
    };
    let mut g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    if g.len() < SLOTS {
        g.resize_with(SLOTS, || None);
    }
    g[slot as usize] = Some(s);
    SAVES.fetch_add(1, Ordering::AcqRel);
}

/// The parts of the data section (`at`, `size`) a load leaves as they are, in order: the sound
/// system's (`Layout::sound`, `sound_globals`). They hold the Miles Sound System's handles and
/// the sound timer, which belong to the sound library's live state and not to the match: put
/// back, they are handles the library has since closed and freed (a load in a game whose music
/// had moved on to another track crashed in `AIL_close_stream` or in the heap).
fn live(at: u32, size: u32) -> Vec<(u32, u32)> {
    let l = LAYOUT.load(Ordering::Acquire);
    if l.is_null() {
        return Vec::new();
    }
    let l = unsafe { &*l };
    let mut v: Vec<(u32, u32)> = std::iter::once((l.sound, l.sound_size)).chain(l.sound_globals.iter().copied()).collect();
    v.retain(|&(a, n)| a >= at && a + n <= at + size);
    v.sort();
    v
}

/// Whether the game's sound system is running (`Layout::sound` + 8).
pub fn sound_on(l: &Layout) -> bool {
    Ty::I32.read(l.sound + 8).is_some_and(|v| v != 0)
}

/// Shut the game's sound system down for good (until the game is launched again), as the game
/// does at exit. Game thread only. With sound off nothing in a match uses the sound library or
/// draws a random number at a moment set by real time (the music's next track), so a game
/// loaded from a save, or started from the lobby, plays the same every time.
///
/// The sound system also set the system timer's resolution for the game (`timeBeginPeriod`, the
/// period it keeps in `sound_period`) and its shutdown gives it back: the game's waits then last
/// a 15.6 ms tick each, and a lobby start took 5.6 s instead of 3.7. So the same period is asked
/// for again here.
pub fn sound_off(l: &Layout) {
    if !sound_on(l) {
        // (Off already, maybe by an agent from before videos were made silent.)
        unsafe { bink_silent(l) };
        return;
    }
    let period = Ty::I32.read(l.sound_period).unwrap_or(0);
    unsafe {
        let f: unsafe extern "thiscall" fn(u32) = std::mem::transmute(l.fn_sound_shutdown as usize);
        f(l.sound);
    }
    if (1..=100).contains(&period) {
        if let Some(begin) = proc("winmm.dll", b"timeBeginPeriod\0") {
            let begin: unsafe extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(begin) };
            unsafe { begin(period as u32) };
        }
    }
    // The video player (Bink, binkw32.dll) was given the sound system's Miles driver at launch
    // for the videos' sound (0x409370: BinkSetSoundSystem(BinkOpenMiles, driver)); the next
    // video (the game plays one on the way back to the menu) opened its sound on the closed
    // driver and crashed in Mss32. Bink will not take another sound system once it has opened
    // a sound track, so its track-opening function is replaced by one that opens none (returns
    // 0, `stdcall`, 6 arguments): videos then play silent. The stub is in memory of its own, so
    // it outlives the agent.
    unsafe { bink_silent(l) };
}

/// Whether videos play without sound (`bink_silent` was done in this game process).
pub fn videos_silent(l: &Layout) -> bool {
    Ty::I32.read(l.bink_sound_open.1).is_some_and(|v| !(0x3000_0000..0x3010_0000).contains(&(v as u32)))
}

unsafe fn bink_silent(l: &Layout) {
    let (call, slot) = l.bink_sound_open;
    let call_bytes = [0xFF, 0x15, slot as u8, (slot >> 8) as u8, (slot >> 16) as u8, (slot >> 24) as u8];
    if crate::mem::read(call, 6).as_deref() != Some(&call_bytes[..]) {
        crate::log::line("sound off: binkw32 is not the expected build; videos keep their sound");
        return;
    }
    // Done already (the slot holds a stub, not binkw32's own opener)?
    match Ty::I32.read(slot) {
        Some(v) if (0x3000_0000..0x3010_0000).contains(&(v as u32)) => {}
        v => {
            crate::log::line(&format!("sound off: videos are silent already ({v:x?})"));
            return;
        }
    }
    let stub = shc_core::win::VirtualAllocEx(
        shc_core::win::GetCurrentProcess(),
        std::ptr::null_mut(),
        16,
        shc_core::win::MEM_COMMIT | shc_core::win::MEM_RESERVE,
        0x40, // PAGE_EXECUTE_READWRITE
    );
    if stub.is_null() {
        return;
    }
    // xor eax, eax; ret 0x18
    std::ptr::copy_nonoverlapping([0x33u8, 0xC0, 0xC2, 0x18, 0x00].as_ptr(), stub as *mut u8, 5);
    let ok = crate::mem::write(slot, &(stub as u32).to_le_bytes());
    crate::log::line(&format!("sound off: videos made silent ({ok})"));
}

/// The address of an export of a module the game has loaded.
fn proc(module: &str, name: &[u8]) -> Option<usize> {
    unsafe {
        let m = shc_core::win::GetModuleHandleW(shc_core::win::wide(module).as_ptr());
        if m.is_null() {
            return None;
        }
        let f = shc_core::win::GetProcAddress(m, name.as_ptr());
        (!f.is_null()).then_some(f as usize)
    }
}

/// What differs between a saved game and the data section now (or another save), for finding state a load must
/// not put back: {"words": differing dwords, "pointers": how many of them hold an address in
/// private memory (heap) on either side, "groups": [[first, last, count, saved, now]...]} with
/// the pointer words grouped (gaps up to 16 bytes), at most `max` groups.
pub fn diff(slot: usize, max: usize, other: Option<usize>) -> Result<String, String> {
    let g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Some(s)) = g.get(slot) else { return Err(format!("nothing is saved in slot {slot}")) };
    let o = match other {
        Some(i) => Some(g.get(i).and_then(|x| x.as_ref()).ok_or_else(|| format!("nothing is saved in slot {i}"))?),
        None => None,
    };
    let (at, size) = data_section().ok_or("cannot find the game's data section")?;
    // Committed private regions (heaps, VirtualAlloc), sorted.
    let mut regions: Vec<(u32, u32)> = Vec::new();
    let mut a: usize = 0x10000;
    while a < 0x7FFF_0000 {
        let mut mbi = shc_core::win::MEMORY_BASIC_INFORMATION::default();
        let n = unsafe { shc_core::win::VirtualQuery(a as *const _, &mut mbi, std::mem::size_of_val(&mbi)) };
        if n == 0 || mbi.RegionSize == 0 {
            break;
        }
        if mbi.State == shc_core::win::MEM_COMMIT && mbi.Type == 0x20000 {
            regions.push((mbi.BaseAddress as u32, (mbi.BaseAddress + mbi.RegionSize) as u32));
        }
        a = mbi.BaseAddress + mbi.RegionSize;
    }
    let private = |v: u32| {
        let i = regions.partition_point(|r| r.0 <= v);
        i > 0 && v < regions[i - 1].1
    };
    // (Against another save instead of the game now, when asked.)
    let now = match o {
        Some(o) => o.data.clone(),
        None => {
            let mut now = vec![0u8; size as usize];
            unsafe { std::ptr::copy_nonoverlapping(at as usize as *const u8, now.as_mut_ptr(), size as usize) };
            now
        }
    };
    let w = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (mut words, mut pointers) = (0u64, 0u64);
    let mut groups: Vec<(u32, u32, u32, u32, u32)> = Vec::new();
    for i in (0..s.data.len().min(now.len()) - 3).step_by(4) {
        let (old, new) = (w(&s.data, i), w(&now, i));
        if old == new {
            continue;
        }
        words += 1;
        if !(private(old) || private(new)) {
            continue;
        }
        pointers += 1;
        let addr = at + i as u32;
        let full = groups.len() >= max;
        match groups.last_mut() {
            Some(g) if addr <= g.1 + 16 => {
                g.1 = addr;
                g.2 += 1;
            }
            _ if !full => groups.push((addr, addr, 1, old, new)),
            _ => {}
        }
    }
    let rows = groups.iter().map(|g| format!("[{},{},{},{},{}]", g.0, g.1, g.2, g.3, g.4));
    Ok(Obj::new()
        .bool("ok", true)
        .int("words", words as i64)
        .int("pointers", pointers as i64)
        .int("regions", regions.len() as i64)
        .raw("groups", &shc_core::json::array(rows))
        .finish())
}

/// Do the load that was asked for, if any: the game is back at the saved tick, and the plan as
/// it stands now (written since) is armed for it. Game thread, between two ticks.
///
/// `before`: the hook is before the tick step (only a save made there is loaded there; the
/// game then runs its tick step on the loaded state, as it did on the saved one). True when
/// a load was done.
fn load_pending(before: bool) -> bool {
    let slot = LOAD_REQ.load(Ordering::Acquire);
    if slot < 0 {
        return false;
    }
    let g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Some(s)) = g.get(slot as usize) else {
        LOAD_REQ.store(-1, Ordering::Release);
        return false;
    };
    if s.before != before {
        return false;
    }
    LOAD_REQ.store(-1, Ordering::Release);
    let Some((at, size)) = data_section() else { return false };
    if s.data.len() != size as usize {
        return false;
    }
    // Everything but the sound system's parts (see `live`).
    let mut from = at;
    for (a, n) in live(at, size) {
        let off = (from - at) as usize;
        unsafe { std::ptr::copy_nonoverlapping(s.data.as_ptr().add(off), from as usize as *mut u8, (a - from) as usize) };
        from = a + n;
    }
    let off = (from - at) as usize;
    unsafe { std::ptr::copy_nonoverlapping(s.data.as_ptr().add(off), from as usize as *mut u8, (at + size - from) as usize) };
    NORUSH.store(s.norush, Ordering::Release);
    *EXTRA.lock().unwrap_or_else(|e| e.into_inner()) = s.extra.clone();
    let last_build = s.last_build;
    with(|p| {
        p.last_build = last_build;
        // The loaded game is a new one for the rules too (they count firings by tick).
        p.rules.iter_mut().for_each(Rule::reset);
        p.lanes.iter_mut().flatten().for_each(|q| {
            (q.since, q.base, q.same, q.found) = (None, None, None, None);
        });
        p.armed = true;
    });
    // The agent's own records of the game it replaced (waits and rules read them).
    crate::ledger::reset();
    crate::works::reset();
    crate::building::reset();
    crate::hands::reset();
    crate::econ::reset();
    crate::prints::reset();
    crate::people::reset();
    crate::events::reset();
    crate::nature::reset();
    crate::policy::new_game();
    LOADS.fetch_add(1, Ordering::AcqRel);
    true
}

/// Start the no-rush sweep in this game, also taking out units of the `extra` types; returns
/// the units it took out now. Game thread only.
pub fn norush(l: &Layout, extra: Vec<i16>) -> i64 {
    *EXTRA.lock().unwrap_or_else(|e| e.into_inner()) = extra;
    NORUSH.store(true, Ordering::Release);
    show_bar(l);
    sweep(l)
}

/// Show the game's own "No Rush" bar (it hides itself when the countdown ends).
fn show_bar(l: &Layout) {
    unsafe {
        let show: unsafe extern "C" fn(i32, i32) = std::mem::transmute(l.fn_show_panel as usize);
        show(l.norush_panel, 1);
    }
}

/// Take every live troop out of play. Game thread only.
fn sweep(l: &Layout) -> i64 {
    let mut removed = 0;
    let extra = EXTRA.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for id in 1..l.unit_count {
        let rec = (l.units + id * l.unit_stride) as usize;
        // The unit table is a fixed part of the game's data: always mapped.
        unsafe {
            let state = (rec + l.unit.state as usize) as *mut i16;
            if state.read_volatile() == 0 {
                continue;
            }
            let kind = ((rec + l.unit.kind as usize) as *const i16).read_volatile();
            let troop = l.troop_units.iter().any(|&(lo, hi)| (lo..=hi).contains(&kind)) || extra.contains(&kind);
            if troop && state.read_volatile() != l.unit_remove {
                state.write_volatile(l.unit_remove);
                removed += 1;
            }
        }
    }
    removed
}

fn with<T>(f: impl FnOnce(&mut Plan) -> T) -> T {
    let mut g = PLAN.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Plan::default))
}

unsafe extern "thiscall" fn tick_hook(this: u32) {
    INSIDE.fetch_add(1, Ordering::AcqRel);
    let orig: unsafe extern "thiscall" fn(u32) = std::mem::transmute(ORIG.load(Ordering::Acquire) as usize);
    let l = LAYOUT.load(Ordering::Acquire);
    // `at 0 save N`: the game as it goes into its first tick. (Not earlier: when the plan is armed
    // the map is still loading, and a game put back to that point crashes.)
    if !l.is_null() && SAVE_REQ.load(Ordering::Acquire) >= 0 && Ty::I32.read((*l).tick) == Some(0) {
        let _ = catch_unwind(AssertUnwindSafe(|| save_pending(&*l, true)));
    }
    // A save from there is loaded there, and the plan runs its tick-0 part as a restart's arming
    // does before the first tick.
    if !l.is_null() && LOAD_REQ.load(Ordering::Acquire) >= 0 {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            if load_pending(true) {
                // (The ledger and the work records start afresh after this tick's step: the tick
                // number went back.)
                run_due(&*l);
                run_queue(&*l);
                run_rules(&*l);
            }
        }));
    }
    // The time from one tick to the next, in buckets: a short gap is the game simulating, a long
    // one is a frame in between (drawing, input, waiting).
    let now = std::time::Instant::now();
    if let Ok(mut g) = GAPS.lock() {
        if let Some(last) = g.0 {
            let us = now.duration_since(last).as_micros() as u64;
            let b = GAP_EDGES.iter().position(|&e| us < e).unwrap_or(GAP_EDGES.len());
            g.1[b].0 += 1;
            g.1[b].1 += us;
        }
        g.0 = Some(now);
    }
    let t0 = if l.is_null() { -1 } else { Ty::I32.read((*l).tick).unwrap_or(-1) };
    if !l.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| crate::steady::tick(&*l, t0)));
    }
    crate::det::before(t0);
    orig(this);
    crate::det::after(t0);
    TICK_NS.fetch_add(now.elapsed().as_nanos() as u64, Ordering::Relaxed);
    TICKS.fetch_add(1, Ordering::Relaxed);
    if !l.is_null() {
        // A panic must not cross into the game.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            load_pending(false);
            if let Some(tick) = Ty::I32.read((*l).tick) {
                crate::ledger::tick(&*l, tick);
                crate::works::tick(&*l, tick);
                crate::building::tick(&*l, tick);
                crate::hands::tick(&*l, tick);
                crate::prints::tick(&*l, tick);
                crate::nature::tick(&*l, tick);
                crate::econ::tick(&*l, tick);
                // (Before the plan's actions of the tick: a record file is closed before the
                // snapshot planned at its last tick.)
                crate::policy::tick(&*l, tick);
            }
            run_due(&*l);
            save_pending(&*l, false);
            run_queue(&*l);
            run_rules(&*l);
            if NORUSH.load(Ordering::Acquire) {
                let left = Ty::I32.read((*l).norush_left).unwrap_or(0);
                if left > 0 {
                    sweep(&*l);
                    if left % 200 == 0 {
                        show_bar(&*l); // in case a screen change hid it
                    }
                } else {
                    NORUSH.store(false, Ordering::Release);
                }
            }
        }));
    }
    crate::det::end(t0);
    INSIDE.fetch_sub(1, Ordering::AcqRel);
}

/// Run what is due at the current tick; record what was missed. Game thread only.
fn run_due(l: &'static Layout) {
    let Some(tick) = Ty::I32.read(l.tick) else { return };
    let tick = tick as u32;
    with(|p| {
        if !p.armed || p.pending.is_empty() {
            return;
        }
        let first = *p.pending.keys().next().expect("not empty");
        if first.0 > tick {
            return;
        }
        let later = p.pending.split_off(&(tick + 1, 0));
        let due = std::mem::replace(&mut p.pending, later);
        let patience = p.patience.unwrap_or(PATIENCE);
        for ((at, _), mut e) in due {
            let o = Obj::new().int("tick", at as i64).raw("cmd", &string(&e.text));
            let line = if at < tick {
                o.bool("ok", false)
                    .str("error", &format!("missed: the game was already at tick {tick}"))
                    .raw("why", "{\"code\":\"missed\"}")
                    .finish()
            } else {
                match apply(l, &e.action) {
                    Ok(out) => {
                        if let (Action::Build { ty, .. }, crate::actions::Outcome::Build { x, y, .. }) = (&e.action, &out) {
                            crate::people::placed(l, *ty, *x, *y, at, tick);
                        }
                        o.bool("ok", true).raw("reply", &out.json()).finish()
                    }
                    // A building on a tick is placed on the first tick from then that its cost
                    // is in the stores, as a player who decides to build and has to wait would.
                    // (And an order at the market, while no marketplace stands: a player has
                    // nothing to click until it does.)
                    Err(err)
                        if ((err.starts_with("cannot afford") && matches!(e.action, Action::Build { .. }))
                            || err.starts_with("you have no marketplace"))
                            && tick.saturating_sub(*e.since.get_or_insert(tick)) < patience =>
                    {
                        let order = p.next;
                        p.next += 1;
                        p.pending.insert((tick + 1, order), e);
                        continue;
                    }
                    Err(err) => o
                        .bool("ok", false)
                        .str("error", &err)
                        .raw("why", &crate::why::json(l, Some(&e.action), &err))
                        .finish(),
                }
            };
            p.results.push(line);
        }
        if p.results.len() > KEEP {
            let n = p.results.len() - KEEP;
            p.results.drain(..n);
            p.dropped += n;
        }
    });
}

/// Run the head of each queue lane if the game allows it now. Game thread only.
fn run_queue(l: &'static Layout) {
    let Some(tick) = Ty::I32.read(l.tick) else { return };
    let tick = tick as u32;
    with(|p| {
        if !p.armed || p.lanes.iter().all(|q| q.is_empty()) {
            return;
        }
        let patience = p.patience.unwrap_or(PATIENCE);
        let player = crate::server::local_player(l).ok();
        // A building is placed, and paid for, over the two ticks after its command: the next one
        // waits for that, so its checks see the ground and the stores as they will be (a granary
        // placed the very next tick is refused as "not adjacent" to the one before it).
        let mut built = p.last_build.is_some_and(|t| tick < t + 2);
        for lane in 0..p.lanes.len() {
            while let Some(mut q) = p.lanes[lane].pop_front() {
                let since = *q.since.get_or_insert(tick);
                let late = tick.saturating_sub(since) > patience;
                // Some(Ok/Err) = done (recorded), None = satisfied wait; `wait` = stay at the head.
                let mut wait = false;
                let done: Option<Result<String, String>> = match &q.step {
                    // A wait that is over is recorded like any step (so the trace has one line
                    // for each step of a lane), and takes none of the lane's time.
                    Step::Tick(t) => {
                        wait = tick < *t;
                        if wait { None } else { Some(Ok("{\"ok\":true}".to_string())) }
                    }
                    Step::When { what, mode, n } => {
                        // (Going through the buildings or units costs too much for every tick.)
                        let skip = what.scans() && tick % 8 != 0;
                        let now = match (*what, player) {
                            (_, None) => None,
                            _ if skip => None,
                            // The building is looked for through the records every 8th tick
                            // only; once found, its record is checked in place every tick.
                            (What::At { kind, x, y, field }, Some(pl)) => {
                                q.found = crate::building::find(l, pl, kind, x, y, q.found, tick % 8 == 0);
                                q.found.map(|id| crate::building::read(l, id, field))
                            }
                            (_, Some(pl)) => look(l, pl, *what),
                        };
                        let base = if skip { 0 } else { *q.base.get_or_insert(now.unwrap_or(0)) };
                        if let Some(v) = now {
                            let s = q.seen.get_or_insert((v, v, v));
                            s.1 = s.1.min(v);
                            s.2 = s.2.max(v);
                        }
                        if let (Mode::Still, Some(v)) = (mode, now) {
                            if q.same.map(|(old, _)| old) != Some(v) {
                                q.same = Some((v, tick));
                            }
                        }
                        wait = !now.is_some_and(|v| match mode {
                            Mode::AtLeast => v >= *n,
                            Mode::Below => v < *n,
                            Mode::Up => v - base >= *n,
                            Mode::Down => base - v >= *n,
                            Mode::Still => q.same.is_some_and(|(_, t)| (tick.saturating_sub(t) as i64) >= *n),
                        });
                        // No giving up: "when this is so, go on" holds its lane until it is so.
                        if !wait {
                            let (first, lo, hi) = q.seen.unwrap_or((0, 0, 0));
                            Some(Ok(format!(
                                "{{\"ok\":true,\"saw\":{},\"first\":{first},\"min\":{lo},\"max\":{hi}}}",
                                now.unwrap_or(0)
                            )))
                        } else {
                            None
                        }
                    }
                    Step::Do(a) => {
                        let build = matches!(a, Action::Build { .. });
                        if build && built {
                            wait = true;
                            None
                        } else {
                            match apply(l, a) {
                                Ok(out) => {
                                    if build {
                                        built = true;
                                        p.last_build = Some(tick);
                                        if let (Action::Build { ty, .. }, crate::actions::Outcome::Build { x, y, .. }) = (a, &out) {
                                            crate::people::placed(l, *ty, *x, *y, since, tick);
                                        }
                                    }
                                    Some(Ok(out.json()))
                                }
                                Err(e) if e.starts_with("cannot afford") && !late => {
                                    wait = true;
                                    None
                                }
                                Err(e) => Some(Err(e)),
                            }
                        }
                    }
                };
                let acted = matches!(&done, Some(Ok(_))) && matches!(&q.step, Step::Do(_));
                match done {
                    None if wait => {
                        p.lanes[lane].push_front(q);
                        break;
                    }
                    None => continue,
                    Some(r) => {
                        let o = Obj::new()
                            .int("tick", tick as i64)
                            .raw("cmd", &string(&q.text))
                            .int("lane", lane as i64)
                            .int("waited", tick.saturating_sub(since) as i64);
                        p.results.push(match r {
                            Ok(reply) => o.bool("ok", true).raw("reply", &reply).finish(),
                            Err(err) => {
                                let act = match &q.step {
                                    Step::Do(a) => Some(a),
                                    _ => None,
                                };
                                o.bool("ok", false).str("error", &err).raw("why", &crate::why::json(l, act, &err)).finish()
                            }
                        });
                    }
                }
                if acted {
                    break; // one action a tick in each lane; a refused step costs no time
                }
            }
        }
    });
}

/// Add a step to the end of a queue lane.
pub fn enqueue(lane: usize, text: String, step: Step) -> Result<usize, String> {
    if lane >= LANES {
        return Err(format!("lanes are 0..={}", LANES - 1));
    }
    let Some((text, step)) = caught(text, step) else { return Ok(0) };
    with(|p| {
        if p.lanes.len() < LANES {
            p.lanes.resize_with(LANES, VecDeque::new);
        }
        p.lanes[lane].push_back(Queued { text, step, since: None, base: None, same: None, found: None, seen: None });
        Ok(p.lanes[lane].len())
    })
}

/// How long a queued step may wait at the head of its lane before it is dropped as failed.
pub fn set_patience(ticks: u32) {
    with(|p| p.patience = Some(ticks));
}

/// Point the game's tick call at the hook. Game thread only.
pub fn install(l: &'static Layout) -> Result<(), String> {
    LAYOUT.store(l as *const Layout as *mut Layout, Ordering::Release);
    if ORIG.load(Ordering::Acquire) != 0 {
        return Ok(());
    }
    let site = l.tick_call;
    let bytes = crate::mem::read(site, 5).ok_or("cannot read the tick call")?;
    let rel = i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
    let target = (site as i64 + 5 + rel as i64) as u32;
    if bytes[0] != 0xE8 || target != l.fn_tick {
        return Err(format!(
            "the tick call at {site:#x} is not `call {:#x}` (found {bytes:02x?}); another tool may have changed it",
            l.fn_tick
        ));
    }
    crate::steady::install(l)?;
    ORIG.store(target, Ordering::Release);
    write_call(site, tick_hook as unsafe extern "thiscall" fn(u32) as usize as u32)
}

/// Put the game's tick call back. Game thread only; refuses while a hook is on the stack.
pub fn uninstall(l: &Layout) -> Result<(), String> {
    if ORIG.load(Ordering::Acquire) == 0 {
        return Ok(());
    }
    if INSIDE.load(Ordering::Acquire) != 0 {
        return Err("the tick hook is running; try again".into());
    }
    write_call(l.tick_call, l.fn_tick)?;
    ORIG.store(0, Ordering::Release);
    crate::detrng::set(false)?;
    crate::steady::uninstall(l)?;
    Ok(())
}

fn write_call(site: u32, to: u32) -> Result<(), String> {
    let rel = (to as i64 - (site as i64 + 5)) as i32;
    unsafe {
        let at = (site + 1) as usize as *mut core::ffi::c_void;
        let mut old = 0u32;
        if shc_core::win::VirtualProtect(at, 4, shc_core::win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(format!("VirtualProtect failed: {}", shc_core::win::GetLastError()));
        }
        // One aligned-enough 4-byte store on the only thread that runs this code.
        (at as *mut i32).write_unaligned(rel);
        let mut back = 0u32;
        shc_core::win::VirtualProtect(at, 4, old, &mut back);
        shc_core::win::FlushInstructionCache(shc_core::win::GetCurrentProcess(), at, 4);
    }
    Ok(())
}

/// Write `bytes` over the game's code at `site`. Game thread only.
pub fn patch(site: u32, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        let at = site as usize as *mut core::ffi::c_void;
        let n = bytes.len();
        let mut old = 0u32;
        if shc_core::win::VirtualProtect(at, n, shc_core::win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(format!("VirtualProtect failed: {}", shc_core::win::GetLastError()));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, n);
        let mut back = 0u32;
        shc_core::win::VirtualProtect(at, n, old, &mut back);
        shc_core::win::FlushInstructionCache(shc_core::win::GetCurrentProcess(), at, n);
    }
    Ok(())
}

/// Whether the hook is installed.
pub fn installed() -> bool {
    ORIG.load(Ordering::Acquire) != 0
}

/// Add an action for `tick`. Refused if the plan is armed and that tick has passed.
pub fn add(l: &Layout, tick: u32, text: String, action: Action) -> Result<usize, String> {
    let now = Ty::I32.read(l.tick).unwrap_or(0) as u32;
    with(|p| {
        if p.armed && tick <= now {
            return Err(format!("tick {tick} has passed (the game is at {now})"));
        }
        let n = p.next;
        p.next += 1;
        p.pending.insert((tick, n), Entry { text, action, since: None });
        Ok(p.pending.len())
    })
}

/// Drop every planned action and result, and disarm.
pub fn clear() {
    with(|p| *p = Plan::default());
}

/// Disarm and drop the results (a new game is starting). Game thread only.
pub fn disarm() -> usize {
    NORUSH.store(false, Ordering::Release);
    // The policy's generator, records and last building belong to one game (policy/mod.rs).
    crate::policy::new_game();
    // The plan is armed (and its rules and waits first look) before the new game's first tick,
    // when the agent's books still held the last game: a rule on `tax_last` fired at tick 0 on
    // the last game's tax day, so a game depended on what the window played before
    // (determinism.md, round two).
    if crate::steady::fresh_books() {
        crate::econ::reset();
        crate::people::reset();
        crate::events::reset();
        crate::works::reset();
        crate::building::reset();
        crate::hands::reset();
    }
    with(|p| {
        p.armed = false;
        p.last_build = None;
        p.rules.iter_mut().for_each(Rule::reset);
        p.results.clear();
        p.dropped = 0;
        p.pending.len()
    })
}

/// Whether the plan is armed (a game started by `restart`, or `plan arm`).
pub fn armed() -> bool {
    with(|p| p.armed)
}

/// Add a line to the results (the policy's actions, policy/mod.rs).
pub fn push_result(line: String) {
    with(|p| {
        p.results.push(line);
        if p.results.len() > KEEP {
            let n = p.results.len() - KEEP;
            p.results.drain(..n);
            p.dropped += n;
        }
    });
}

/// Run a plan's action, with the policy's teacher mode watching (policy/mod.rs).
fn apply(l: &'static Layout, a: &Action) -> Result<crate::actions::Outcome, String> {
    let w = crate::policy::before(l, a);
    let r = a.apply(l);
    crate::policy::after(l, a, w, &r);
    r
}

/// Arm the plan in the current game and run what is due now. Game thread only.
pub fn arm(l: &'static Layout) {
    with(|p| p.armed = true);
    run_due(l);
    run_queue(l);
    run_rules(l);
}

/// {"armed", "pending", "next": [[tick, cmd]...] (first 50)}.
pub fn status() -> String {
    with(|p| {
        let next: Vec<String> = p
            .pending
            .iter()
            .take(50)
            .map(|((t, _), e)| format!("[{t},{}]", string(&e.text)))
            .collect();
        Obj::new()
            .bool("ok", true)
            .bool("armed", p.armed)
            .bool("hooked", installed())
            .int("pending", p.pending.len() as i64)
            .raw("queued", &shc_core::json::array(p.lanes.iter().map(|q| q.len().to_string())))
            .int("rules", p.rules.len() as i64)
            .raw("next", &shc_core::json::array(next))
            .finish()
    })
}

/// Results from number `from` on (numbering counts dropped ones too), at most `max`.
pub fn results(from: usize, max: usize) -> String {
    with(|p| {
        let start = from.saturating_sub(p.dropped).min(p.results.len());
        let end = (start + max).min(p.results.len());
        Obj::new()
            .bool("ok", true)
            .int("from", (start + p.dropped) as i64)
            .int("next", (end + p.dropped) as i64)
            .int("pending", p.pending.len() as i64)
            .raw("results", &shc_core::json::array(p.results[start..end].iter().cloned()))
            .finish()
    })
}

// ---- Repeating rules ----
//
// A rule is a condition (what a `wait` step looks at, compared the same ways) with one or more
// actions and a cool-down: "whenever this is so, do that". While the plan is armed, a rule whose
// cool-down has passed looks at its condition on every 8th tick (a line of the popularity report:
// every 64th), after the timed actions and the queue. When it is so the rule fires: its actions run
// one a tick, in order, like a lane's (one that cannot be paid for yet waits for its cost, up to the
// queue's patience), and the rule looks again once `every` ticks have passed since it fired. `up` /
// `down` / `still` count from the rule's last firing (or from the start of the game). Every firing
// is a result line with the rule's id: the condition as a `wait ...` line, then each action with
// the tick it ran on, so the trace replays as timed actions.

/// Rules a plan may have, actions a rule may have, and the shortest cool-down.
pub const MAX_RULES: usize = 16;
pub const MAX_RULE_ACTIONS: usize = 8;
pub const MIN_EVERY: u32 = 20;
const LOOK_EVERY: u32 = 8;
const LOOK_REPORT_EVERY: u32 = 64;

/// The popularity report's line a look reads (as `look` reads it), if it reads the report.
fn report_line(what: What) -> Option<&'static str> {
    match what {
        What::Ale => Some("ale_coverage"),
        What::Mood => Some("total"),
        What::Report(name) => Some(name),
        _ => None,
    }
}

/// `report_value` for the other modules (econ.rs, people.rs).
pub(crate) fn report_value_pub(s: &str, name: &str) -> Option<i64> {
    report_value(s, name)
}

/// A line of the report's JSON, as `server::report` reads it.
fn report_value(s: &str, name: &str) -> Option<i64> {
    let key = format!("\"{name}\":");
    let at = s.find(&key)? + key.len();
    s[at..].split(|c| c == ',' || c == '}').next()?.trim().parse().ok()
}

struct Rule {
    id: u32,
    /// The condition as written (`WHAT [mode] N`).
    cond: String,
    what: What,
    mode: Mode,
    n: i64,
    every: u32,
    times: Option<u32>,
    acts: Vec<(String, Action)>,
    /// Firings so far, the tick of the last, what the condition saw then, and (for `still`) the
    /// value last seen and the tick it became that.
    fired: u32,
    last: Option<u32>,
    base: Option<i64>,
    same: Option<(i64, u32)>,
    /// The firing in progress: the action to run next and the tick it became due.
    at: Option<(usize, u32)>,
    /// What the condition saw at its first look once the cool-down had passed, and the least and
    /// most it saw from then until it fired.
    seen: Option<(i64, i64, i64)>,
}

impl Rule {
    fn reset(&mut self) {
        self.fired = 0;
        self.last = None;
        self.base = None;
        self.same = None;
        self.at = None;
        self.seen = None;
    }
}

thread_local! {
    /// While set, `enqueue` hands its step back here instead of queueing it: the `rule` command
    /// parses its condition and actions with the `queue` command's own parser.
    static CAPTURE: std::cell::RefCell<Option<Option<(String, Step)>>> = const { std::cell::RefCell::new(None) };
}

/// `enqueue`'s step, unless a capture is on (then it is kept for `capture` and None returned).
fn caught(text: String, step: Step) -> Option<(String, Step)> {
    CAPTURE.with(|c| match c.borrow_mut().as_mut() {
        Some(slot) => {
            *slot = Some((text, step));
            None
        }
        None => Some((text, step)),
    })
}

/// Run `f` (a `queue ...` command) and return the step it would have queued.
pub fn capture(f: impl FnOnce() -> Result<(), String>) -> Result<(String, Step), String> {
    CAPTURE.with(|c| *c.borrow_mut() = Some(None));
    let r = f();
    let got = CAPTURE.with(|c| c.borrow_mut().take()).flatten();
    r?;
    got.ok_or_else(|| "nothing was parsed".to_string())
}

/// Add a rule, or replace the one with the same id; `None` = the lowest free id. Returns the id.
pub fn add_rule(
    id: Option<u32>,
    every: u32,
    times: Option<u32>,
    cond: String,
    (what, mode, n): (What, Mode, i64),
    acts: Vec<(String, Action)>,
) -> Result<u32, String> {
    if every < MIN_EVERY {
        return Err(format!("a rule's cool-down is at least {MIN_EVERY} ticks"));
    }
    if acts.is_empty() || acts.len() > MAX_RULE_ACTIONS {
        return Err(format!("a rule has 1..={MAX_RULE_ACTIONS} actions"));
    }
    with(|p| {
        let id = id.unwrap_or_else(|| (0..).find(|i| !p.rules.iter().any(|r| r.id == *i)).unwrap_or(0));
        let rule = Rule { id, cond, what, mode, n, every, times, acts, fired: 0, last: None, base: None, same: None, at: None, seen: None };
        if let Some(r) = p.rules.iter_mut().find(|r| r.id == id) {
            *r = rule;
        } else if p.rules.len() >= MAX_RULES {
            return Err(format!("a plan has at most {MAX_RULES} rules"));
        } else {
            p.rules.push(rule);
        }
        Ok(id)
    })
}

/// Drop a rule; whether there was one.
pub fn drop_rule(id: u32) -> bool {
    with(|p| {
        let n = p.rules.len();
        p.rules.retain(|r| r.id != id);
        p.rules.len() != n
    })
}

/// {"rules": [{"id", "every", "times", "when", "do", "fired", "last"}...]}.
pub fn rules() -> String {
    with(|p| {
        let rows = p.rules.iter().map(|r| {
            let mut o = Obj::new().int("id", r.id as i64).int("every", r.every as i64);
            o = match r.times {
                Some(t) => o.int("times", t as i64),
                None => o.raw("times", "null"),
            };
            o = o
                .raw("when", &string(&r.cond))
                .raw("do", &shc_core::json::array(r.acts.iter().map(|(t, _)| string(t))))
                .int("fired", r.fired as i64);
            match r.last {
                Some(t) => o.int("last", t as i64),
                None => o.raw("last", "null"),
            }
            .finish()
        });
        Obj::new().bool("ok", true).bool("armed", p.armed).raw("rules", &shc_core::json::array(rows)).finish()
    })
}

/// Fire the rules that are due and run one action of each firing in progress. Game thread only.
fn run_rules(l: &'static Layout) {
    let Some(tick) = Ty::I32.read(l.tick) else { return };
    let tick = tick as u32;
    with(|p| {
        // (Between looks, only a firing in progress has anything to do.)
        if !p.armed || p.rules.is_empty() || (tick % LOOK_EVERY != 0 && p.rules.iter().all(|r| r.at.is_none())) {
            return;
        }
        let patience = p.patience.unwrap_or(PATIENCE);
        let player = crate::server::local_player(l).ok();
        let mut built = p.last_build.is_some_and(|t| tick < t + 2);
        let Plan { rules, last_build, results, .. } = p;
        // The popularity report, made once a tick for all the rules that read it.
        let mut pop: Option<Option<String>> = None;
        for r in rules.iter_mut() {
            if r.at.is_none() {
                if r.times.is_some_and(|t| r.fired >= t) {
                    continue;
                }
                let ready = r.last.map_or(true, |t| tick >= t + r.every);
                // (`still` keeps watching through the cool-down; the rest look only when ready.)
                if !ready && !matches!(r.mode, Mode::Still) {
                    continue;
                }
                // A rule looks every 8th tick, at the popularity report every 64th (a look costs:
                // 4 rules reading the report every 8th tick slowed a 24,000-tick game by a fifth).
                let report = report_line(r.what);
                if tick % if report.is_some() { LOOK_REPORT_EVERY } else { LOOK_EVERY } != 0 {
                    continue;
                }
                let v = match (player, report) {
                    (Some(pl), Some(name)) => {
                        let s = pop.get_or_insert_with(|| crate::server::popularity_json(l, pl).ok());
                        s.as_deref().and_then(|s| report_value(s, name))
                    }
                    // One building: rules look every 8th tick, so it is found afresh each time.
                    (Some(pl), None) if matches!(r.what, What::At { .. }) => match r.what {
                        What::At { kind, x, y, field } => crate::building::find(l, pl, kind, x, y, None, true)
                            .map(|id| crate::building::read(l, id, field)),
                        _ => None,
                    },
                    (Some(pl), None) => look(l, pl, r.what),
                    (None, _) => None,
                };
                let Some(v) = v else { continue };
                let base = *r.base.get_or_insert(v);
                if r.same.map(|(old, _)| old) != Some(v) {
                    r.same = Some((v, tick));
                }
                if ready {
                    let s = r.seen.get_or_insert((v, v, v));
                    s.1 = s.1.min(v);
                    s.2 = s.2.max(v);
                }
                let yes = ready
                    && match r.mode {
                        Mode::AtLeast => v >= r.n,
                        Mode::Below => v < r.n,
                        Mode::Up => v - base >= r.n,
                        Mode::Down => base - v >= r.n,
                        Mode::Still => r.same.is_some_and(|(_, t)| (tick.saturating_sub(t) as i64) >= r.n),
                    };
                if !yes {
                    continue;
                }
                r.fired += 1;
                r.last = Some(tick);
                r.base = Some(v);
                r.same = Some((v, tick));
                r.at = Some((0, tick));
                let (first, lo, hi) = r.seen.take().unwrap_or((v, v, v));
                results.push(
                    Obj::new()
                        .int("tick", tick as i64)
                        .raw("cmd", &string(&format!("wait {}", r.cond)))
                        .int("rule", r.id as i64)
                        .int("fire", r.fired as i64)
                        .bool("ok", true)
                        .raw("reply", &format!("{{\"ok\":true,\"saw\":{v},\"first\":{first},\"min\":{lo},\"max\":{hi}}}"))
                        .finish(),
                );
            }
            let Some((i, since)) = r.at else { continue };
            let (text, a) = &r.acts[i];
            let build = matches!(a, Action::Build { .. });
            let late = tick.saturating_sub(since) > patience;
            let done = if build && built {
                None
            } else {
                match apply(l, a) {
                    Ok(out) => {
                        if build {
                            built = true;
                            *last_build = Some(tick);
                            if let (Action::Build { ty, .. }, crate::actions::Outcome::Build { x, y, .. }) = (a, &out) {
                                crate::people::placed(l, *ty, *x, *y, since, tick);
                            }
                        }
                        Some(Ok(out.json()))
                    }
                    Err(e) if e.starts_with("cannot afford") && !late => None,
                    // A rule's order at the market while no marketplace stands is not given (the
                    // rule looks again at its next turn), as a player has nothing to click.
                    Err(e) if e.starts_with("you have no marketplace") => None,
                    Err(e) => Some(Err(e)),
                }
            };
            let Some(res) = done else { continue };
            let o = Obj::new()
                .int("tick", tick as i64)
                .raw("cmd", &string(text))
                .int("rule", r.id as i64)
                .int("fire", r.fired as i64)
                .int("waited", tick.saturating_sub(since) as i64);
            results.push(match res {
                Ok(reply) => o.bool("ok", true).raw("reply", &reply).finish(),
                Err(err) => o.bool("ok", false).str("error", &err).raw("why", &crate::why::json(l, Some(a), &err)).finish(),
            });
            r.at = if i + 1 < r.acts.len() { Some((i + 1, tick + 1)) } else { None };
        }
    });
}
