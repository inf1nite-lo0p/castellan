//! Making a game depend only on its seed and the commands at their ticks, not on when frames
//! are drawn (atlas/mechanics/determinism.md).
//!
//! The map keeps a list of tiles where ambient effects may appear. The tick's effect step makes
//! effects from it, and every effect it makes draws one number from the game's random generator,
//! which the whole simulation shares. The game rebuilds that list at load and then only when the
//! minimap starts a redraw pass: that happens while drawing a frame, so the tick at which the
//! list changes (and with it which effects appear and how the random numbers fall from then on)
//! depends on real time, and on the minimap's progress left over from the previous game.
//!
//! The fix: the minimap's call is skipped (5 NOPs; the original bytes are checked first and put
//! back when the tick hook is removed), and the tick hook rebuilds the list itself at the start of
//! every `EVERY`-th tick (tick 0 included), the same way in every play.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use shc_core::addresses::Layout;

pub const EVERY: i64 = 200;
static ON: AtomicBool = AtomicBool::new(false);
/// `steady off` (for comparing with the game's own behaviour): the minimap's call stays.
static WANTED: AtomicBool = AtomicBool::new(true);
/// Research: no rebuild before this tick (`steady on FIRST`), to replay the game's own late
/// rebuilds on purpose. 0 normally.
static FIRST: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Whether the agent's own books (economy, people, events, works, building clocks) are emptied
/// when a new game starts, before the plan is armed (`steady books on|off`; on by default). Off
/// gives the old behaviour, where a rule looking at tick 0 saw the last game's numbers.
static FRESH_BOOKS: AtomicBool = AtomicBool::new(true);

pub fn fresh_books() -> bool {
    FRESH_BOOKS.load(Ordering::Acquire)
}

pub fn set_fresh_books(on: bool) {
    FRESH_BOOKS.store(on, Ordering::Release);
}

pub fn set_first(t: i64) {
    FIRST.store(t, Ordering::Release);
}

/// Turn the fix on or off (game thread). Takes effect at once if the tick hook is in.
pub fn set(l: &Layout, on: bool) -> Result<(), String> {
    WANTED.store(on, Ordering::Release);
    if !crate::schedule::installed() {
        return Ok(());
    }
    if on { install(l) } else { uninstall(l) }
}

pub fn is_on() -> bool {
    ON.load(Ordering::Acquire)
}
/// Rebuilds done and the time they took (nanoseconds), since the agent loaded (`perf`).
static REBUILDS: AtomicU64 = AtomicU64::new(0);
static REBUILD_NS: AtomicU64 = AtomicU64::new(0);

pub fn cost() -> (u64, u64) {
    (REBUILDS.load(Ordering::Relaxed), REBUILD_NS.load(Ordering::Relaxed))
}

fn call_bytes(l: &Layout) -> [u8; 5] {
    let rel = (l.fn_effect_tiles as i64 - (l.minimap_effect_tiles_call as i64 + 5)) as i32;
    let r = rel.to_le_bytes();
    [0xE8, r[0], r[1], r[2], r[3]]
}

/// Skip the minimap's rebuild. Game thread only.
pub fn install(l: &Layout) -> Result<(), String> {
    if ON.load(Ordering::Acquire) || !WANTED.load(Ordering::Acquire) {
        return Ok(());
    }
    let site = l.minimap_effect_tiles_call;
    let now = crate::mem::read(site, 5).ok_or("cannot read the minimap's effect-list call")?;
    if now[..] != call_bytes(l)[..] {
        return Err(format!("the minimap's effect-list call at {site:#x} is not as expected (found {now:02x?})"));
    }
    crate::schedule::patch(site, &[0x90; 5])?;
    ON.store(true, Ordering::Release);
    Ok(())
}

/// Put the minimap's call back. Game thread only.
pub fn uninstall(l: &Layout) -> Result<(), String> {
    if !ON.load(Ordering::Acquire) {
        return Ok(());
    }
    crate::schedule::patch(l.minimap_effect_tiles_call, &call_bytes(l))?;
    ON.store(false, Ordering::Release);
    Ok(())
}

/// Tick hook, before the game's tick step: rebuild the list on schedule.
pub fn tick(l: &Layout, tick: i64) {
    if !ON.load(Ordering::Acquire) || tick < FIRST.load(Ordering::Acquire) || tick % EVERY != 0 {
        return;
    }
    let t = std::time::Instant::now();
    unsafe {
        let rebuild: unsafe extern "thiscall" fn(u32) = std::mem::transmute(l.fn_effect_tiles as usize);
        rebuild(l.map);
    }
    REBUILDS.fetch_add(1, Ordering::Relaxed);
    REBUILD_NS.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
}
