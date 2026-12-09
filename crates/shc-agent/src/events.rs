//! The game's events, as the scribe announces them: plague, bandits, lions, wolves, rabbits, a
//! drought, blights, a fair, a jester, a wedding, an invasion...
//!
//! In 1.1 these are the map's own script: the map carries a list of events, each with a month and
//! a year and an action, and the game's event step (0x4AF330, called once a game tick from the
//! tick step at 0x454C14 with `this` = 0xD1B550) runs each one whose date has come and marks it
//! done (the jump table at 0x4B26C8 has the 31 actions; the speech files Random_Events1..13.wav
//! are played from them). The list: its length at +0x5AC, records of 0xE4 bytes from +0x5B0:
//! month +0x5B0, year +0x5B4, trigger +0x5B8, done +0x5BC (u16), action +0x5C4.
//!
//! So a map with an empty list has no events at all. The agent logs each event the step marks
//! done, with the tick it saw it and its action number, and counts them.

use std::sync::Mutex;

use shc_core::json::{array, Obj};

const SCRIPT: u32 = 0x00D1_B550;
const COUNT: u32 = 0x5AC;
const FIRST: u32 = 0x5B0;
const STRIDE: u32 = 0xE4;
const MONTH: u32 = 0x0;
const YEAR: u32 = 0x4;
const TRIGGER: u32 = 0x8;
const DONE: u32 = 0xC;
const ACTION: u32 = 0x14;
/// Events looked at (the list's length is read; this bounds a bad read).
const MAX: i64 = 200;
/// Ticks between looks.
pub const EVERY: i64 = 8;

fn w16(addr: u32) -> i64 {
    unsafe { (addr as *const i16).read_unaligned() as i64 }
}

fn w32(addr: u32) -> i64 {
    unsafe { (addr as *const i32).read_unaligned() as i64 }
}

struct Book {
    tick: i64,
    done: Vec<bool>,
    /// [tick, event number, action, trigger, month, year]
    log: Vec<[i64; 6]>,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

/// Forget the last game (the events seen). Called when a new game starts (`schedule::disarm`), so nothing
/// the plan looks at before the new game's first tick is left over from the game before.
/// Also when a saved game is loaded: what is booked belongs to another game.
pub fn reset() {
    if let Ok(mut g) = BOOK.lock() {
        *g = None;
    }
}

fn count() -> i64 {
    w32(SCRIPT + COUNT).clamp(0, MAX)
}

fn rec(i: i64) -> u32 {
    SCRIPT + FIRST + i as u32 * STRIDE
}

/// Game thread; every tick (acts on every `EVERY`-th).
pub fn tick(tick: i64) {
    let Ok(mut g) = BOOK.lock() else { return };
    if !matches!(g.as_ref(), Some(b) if tick >= b.tick) || tick <= 1 {
        let n = count();
        *g = Some(Book { tick, done: (0..n).map(|i| w16(rec(i) + DONE) != 0).collect(), log: Vec::new() });
    }
    if tick % EVERY != 0 {
        return;
    }
    let b = g.as_mut().unwrap();
    b.tick = tick;
    let n = count();
    if b.done.len() != n as usize {
        b.done.resize(n as usize, false);
    }
    for i in 0..n {
        let r = rec(i);
        let done = w16(r + DONE) != 0;
        if done && !b.done[i as usize] {
            b.log.push([tick, i, w32(r + ACTION), w32(r + TRIGGER), w32(r + MONTH), w32(r + YEAR)]);
        }
        b.done[i as usize] = done;
    }
}

/// Events logged so far this game.
pub fn logged() -> i64 {
    BOOK.lock().ok().and_then(|g| g.as_ref().map(|b| b.log.len() as i64)).unwrap_or(0)
}

/// `snapshot events`: {"scripted": events the map has, "pending": not yet run, "log": [[tick,
/// event, action, trigger, month, year]...], "list": [[month, year, trigger, action, done]...]}.
pub fn json() -> String {
    let n = count();
    let list = array((0..n).map(|i| {
        let r = rec(i);
        format!("[{},{},{},{},{}]", w32(r + MONTH), w32(r + YEAR), w32(r + TRIGGER), w32(r + ACTION), w16(r + DONE))
    }));
    let pending = (0..n).filter(|&i| w16(rec(i) + DONE) == 0).count() as i64;
    let log = BOOK
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|b| array(b.log.iter().map(|e| format!("[{},{},{},{},{},{}]", e[0], e[1], e[2], e[3], e[4], e[5])))))
        .unwrap_or_else(|| "[]".into());
    Obj::new().int("scripted", n).int("pending", pending).raw("log", &log).raw("list", &list).finish()
}

