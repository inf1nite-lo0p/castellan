//! Watching the commands the game runs. Every player action is a numbered command whose handler
//! the game calls through a table of function pointers; `install` points each entry at a thunk
//! that notes the command and its parameters and then calls the game's own handler. Only the
//! table (data) changes, never the game's code, and `uninstall` puts the entries back.
//!
//! A handler is called twice for a command: first to pack the caller's parameters (the mode
//! flag is 1), then to run it. Only the first call is noted: the parameters are then exactly
//! what the caller (the UI) filled in.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;

use shc_core::addresses::Layout;
use shc_core::win;

use crate::mem::Ty;

/// Table entries the thunks can cover.
const SLOTS: usize = 128;
/// Noted commands kept until read.
const KEEP: usize = 1000;

type Handler = unsafe extern "C" fn() -> u32;

/// One command the game ran.
#[derive(Clone, Debug)]
pub struct Seen {
    pub seq: u64,
    pub id: u32,
    pub params: [i32; 6],
    /// The game tick when it was noted.
    pub tick: i64,
    /// false: the handler packing its caller's parameters (the player's own command, as
    /// issued); true: the handler running it (any player's, in multiplayer when it arrives).
    pub run: bool,
    /// Packing only: the frame the queue will run it on (offline the current one; in
    /// multiplayer later, after the network delay) and the player it is for.
    pub run_frame: i64,
    pub player: i64,
    /// The frame counter when it was noted.
    pub frame: i64,
}

static ORIG: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static LAYOUT: AtomicPtr<Layout> = AtomicPtr::new(std::ptr::null_mut());
static ON: AtomicBool = AtomicBool::new(false);
static SEQ: AtomicU64 = AtomicU64::new(0);
static LOG: Mutex<VecDeque<Seen>> = Mutex::new(VecDeque::new());

unsafe extern "C" fn thunk<const ID: usize>() -> u32 {
    note(ID as u32);
    retarget();
    let orig: Handler = std::mem::transmute(ORIG[ID].load(Ordering::Acquire) as usize);
    orig()
}

macro_rules! thunks {
    ($($n:literal)*) => { [$(thunk::<$n> as Handler),*] };
}
static THUNKS: [Handler; SLOTS] = thunks!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120 121 122 123 124 125 126 127);

/// Note a handler call: packing the caller's parameters, or running the command. Never panics.
fn note(id: u32) {
    let l = LAYOUT.load(Ordering::Acquire);
    if l.is_null() {
        return;
    }
    let l: &Layout = unsafe { &*l };
    let run = Ty::I32.read(l.command_mode) != Some(1);
    let mut params = [0i32; 6];
    for (i, p) in params.iter_mut().enumerate() {
        *p = Ty::I32.read(l.command_params + 4 * i as u32).unwrap_or(0) as i32;
    }
    let (mut run_frame, mut player) = (-1, -1);
    if !run {
        if let Some(i) = Ty::I32.read(l.command_queue + l.queue_index) {
            let rec = l.command_queue + l.queue_records + (i as u32).wrapping_mul(l.queue_stride);
            run_frame = Ty::I32.read(rec).unwrap_or(-1);
            player = Ty::I32.read(rec + 4).unwrap_or(-1);
        }
    }
    let frame = Ty::I32.read(l.frame).unwrap_or(-1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut log) = LOG.lock() {
        if log.len() >= KEEP {
            log.pop_front();
        }
        log.push_back(Seen { seq, id, params, tick: Ty::I32.read(l.tick).unwrap_or(-1), run, run_frame, player, frame });
    }
}

/// Marks a command queued by `commandas` (in the queue record's player field, which offline
/// games do not use): the low byte is the player it is for.
pub const AS_PLAYER: i32 = 0x7E00_0000;

/// Offline, the game runs every command as the local player. When a command queued by
/// `commandas` runs, point the acting player (set by the runner just before the handler) at the
/// player it was queued for. Never panics.
fn retarget() {
    let l = LAYOUT.load(Ordering::Acquire);
    if l.is_null() {
        return;
    }
    let l: &Layout = unsafe { &*l };
    if Ty::I32.read(l.command_mode) == Some(1) {
        return; // packing, not running
    }
    let Some(i) = Ty::I32.read(l.command_queue + l.queue_index) else { return };
    let rec = l.command_queue + l.queue_records + (i as u32).wrapping_mul(l.queue_stride);
    let Some(p) = Ty::I32.read(rec + 4) else { return };
    let p = p as i32;
    if p & !0xFF == AS_PLAYER {
        unsafe { ((l.command_queue + l.queue_acting) as usize as *mut i32).write_volatile(p & 0xFF) };
    }
}

/// Point the handler table at the thunks (writable or copy-on-write data). Game thread only.
pub fn install(l: &'static Layout) -> Result<u32, String> {
    let n = l.command_count as usize;
    if n > SLOTS {
        return Err(format!("{n} commands, but only {SLOTS} thunks"));
    }
    if ON.load(Ordering::Acquire) {
        return Ok(n as u32);
    }
    let table = l.command_handlers;
    let mut info: win::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let got = unsafe { win::VirtualQuery(table as usize as *const _, &mut info, std::mem::size_of_val(&info)) };
    let end = info.BaseAddress as usize + info.RegionSize;
    if got == 0 || !matches!(info.Protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80) || end < table as usize + 4 * n {
        return Err("the command table is not writable data; not touching it".into());
    }
    LAYOUT.store(l as *const Layout as *mut Layout, Ordering::Release);
    for (i, slot) in ORIG.iter().enumerate().take(n) {
        let at = (table + 4 * i as u32) as usize as *mut u32;
        unsafe {
            let orig = at.read_volatile();
            if orig == 0 {
                continue;
            }
            slot.store(orig, Ordering::Release);
            at.write_volatile(THUNKS[i] as usize as u32);
        }
    }
    ON.store(true, Ordering::Release);
    Ok(n as u32)
}

/// Put the game's handlers back. Game thread only, so no thunk is running.
pub fn uninstall(l: &Layout) {
    if !ON.load(Ordering::Acquire) {
        return;
    }
    for (i, slot) in ORIG.iter().enumerate().take(l.command_count as usize) {
        let at = (l.command_handlers + 4 * i as u32) as usize as *mut u32;
        unsafe {
            if at.read_volatile() == THUNKS[i] as usize as u32 {
                at.write_volatile(slot.load(Ordering::Acquire));
            }
        }
    }
    ON.store(false, Ordering::Release);
}

pub fn watching() -> bool {
    ON.load(Ordering::Acquire)
}

/// The commands noted since the last call.
pub fn take() -> Vec<Seen> {
    LOG.lock().map(|mut l| l.drain(..).collect()).unwrap_or_default()
}
