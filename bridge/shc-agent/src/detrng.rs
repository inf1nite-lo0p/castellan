//! Research (determinism round two): who draws from the game's random generator, and whether
//! it happens inside the simulation's per-tick update or outside it (a frame, a message).
//!
//! The generator (0xEFB0D0) has two cursors: A (`0x46C670`, number at +2) and B (`0x46C6A0`,
//! number at +0). Both functions are replaced by stubs that note the caller and then do exactly
//! what the original does. The main loop's call of the per-tick update (`0x454970` at
//! `0x57AB1F`) is wrapped so a draw can be told to be inside it or not.
//!
//! `det rng on|off`; `det rng` lists draws outside the update ([tick, cursor, caller, count]) and,
//! per caller, the draws inside it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;

use crate::mem::Ty;

const FN_A: u32 = 0x0046_C670;
const FN_B: u32 = 0x0046_C6A0;
const UPDATE_CALL: u32 = 0x0057_AB1F;
const FN_UPDATE: u32 = 0x0045_4970;
const TICK: u32 = 0x00D8_1614;
/// The first bytes of both functions (A, B): `mov eax, [ecx+0x9C48|0x9C4C]`, then the next 5 bytes.
const HEAD_A: [u8; 6] = [0x8B, 0x81, 0x48, 0x9C, 0x00, 0x00];
const HEAD_B: [u8; 6] = [0x8B, 0x81, 0x4C, 0x9C, 0x00, 0x00];

static ON: AtomicBool = AtomicBool::new(false);
static IN_UPDATE: AtomicI32 = AtomicI32::new(0);

#[derive(Default)]
struct Book {
    /// (tick, cursor 0 A / 1 B, caller) -> count, outside the update.
    outside: Vec<(i64, u8, u32, u32)>,
    /// (cursor, caller) -> draws inside the update.
    inside: HashMap<(u8, u32), u64>,
    last_tick: i64,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

#[no_mangle]
extern "C" fn shc_det_rng_note(kind: u32, caller: u32) {
    let tick = Ty::I32.read(TICK).unwrap_or(-1);
    let inside = IN_UPDATE.load(Ordering::Relaxed) > 0;
    let Ok(mut g) = BOOK.lock() else { return };
    let b = g.get_or_insert_with(Book::default);
    if tick < b.last_tick {
        // a new game
        b.outside.clear();
        b.inside.clear();
    }
    b.last_tick = tick;
    if inside {
        *b.inside.entry((kind as u8, caller)).or_insert(0) += 1;
    } else if let Some(last) = b.outside.last_mut().filter(|o| o.0 == tick && o.1 == kind as u8 && o.2 == caller) {
        last.3 += 1;
    } else if b.outside.len() < 200_000 {
        b.outside.push((tick, kind as u8, caller, 1));
    }
}

// The stubs: note (cursor, return address), then the original body.
std::arch::global_asm!(
    ".globl _shc_det_rng_a",
    "_shc_det_rng_a:",
    "push ecx",
    "push dword ptr [esp+4]",
    "push 0",
    "call _shc_det_rng_note",
    "add esp, 8",
    "pop ecx",
    "mov eax, dword ptr [ecx+0x9c48]",
    "mov dx, word ptr [ecx+eax*2+8]",
    "inc eax",
    "cmp eax, 0x4e20",
    "mov word ptr [ecx+2], dx",
    "mov dword ptr [ecx+0x9c48], eax",
    "jl 2f",
    "mov dword ptr [ecx+0x9c48], 0",
    "2:",
    "ret",
    ".globl _shc_det_rng_b",
    "_shc_det_rng_b:",
    "push ecx",
    "push dword ptr [esp+4]",
    "push 1",
    "call _shc_det_rng_note",
    "add esp, 8",
    "pop ecx",
    "mov eax, dword ptr [ecx+0x9c4c]",
    "mov dx, word ptr [ecx+eax*2+8]",
    "inc eax",
    "cmp eax, 0x4e20",
    "mov word ptr [ecx], dx",
    "mov dword ptr [ecx+0x9c4c], eax",
    "jl 3f",
    "mov dword ptr [ecx+0x9c4c], 0",
    "3:",
    "ret",
);

extern "C" {
    fn shc_det_rng_a();
    fn shc_det_rng_b();
}

unsafe extern "thiscall" fn update_wrap(this: u32) {
    IN_UPDATE.fetch_add(1, Ordering::AcqRel);
    let f: unsafe extern "thiscall" fn(u32) = std::mem::transmute(FN_UPDATE as usize);
    f(this);
    IN_UPDATE.fetch_sub(1, Ordering::AcqRel);
}

fn jmp(site: u32, to: u32) -> [u8; 6] {
    let r = ((to as i64 - (site as i64 + 5)) as i32).to_le_bytes();
    [0xE9, r[0], r[1], r[2], r[3], 0x90]
}

fn call(site: u32, to: u32) -> [u8; 5] {
    let r = ((to as i64 - (site as i64 + 5)) as i32).to_le_bytes();
    [0xE8, r[0], r[1], r[2], r[3]]
}

/// Game thread only.
pub fn set(on: bool) -> Result<(), String> {
    if on == ON.load(Ordering::Acquire) {
        return Ok(());
    }
    if on {
        let a = crate::mem::read(FN_A, 6).ok_or("cannot read A")?;
        let b = crate::mem::read(FN_B, 6).ok_or("cannot read B")?;
        let c = crate::mem::read(UPDATE_CALL, 5).ok_or("cannot read the update call")?;
        if a[..] != HEAD_A[..] || b[..] != HEAD_B[..] || c[..] != call(UPDATE_CALL, FN_UPDATE)[..] {
            return Err(format!("unexpected code: {a:02x?} {b:02x?} {c:02x?}"));
        }
        crate::schedule::patch(UPDATE_CALL, &call(UPDATE_CALL, update_wrap as usize as u32))?;
        crate::schedule::patch(FN_A, &jmp(FN_A, shc_det_rng_a as usize as u32))?;
        crate::schedule::patch(FN_B, &jmp(FN_B, shc_det_rng_b as usize as u32))?;
    } else {
        crate::schedule::patch(FN_A, &HEAD_A)?;
        crate::schedule::patch(FN_B, &HEAD_B)?;
        crate::schedule::patch(UPDATE_CALL, &call(UPDATE_CALL, FN_UPDATE))?;
    }
    ON.store(on, Ordering::Release);
    Ok(())
}

pub fn json() -> String {
    let Ok(g) = BOOK.lock() else { return "{}".into() };
    let Some(b) = g.as_ref() else { return "{\"ok\":true,\"outside\":[],\"inside\":[]}".into() };
    let outside = shc_core::json::array(b.outside.iter().map(|o| format!("[{},{},{},{}]", o.0, o.1, o.2, o.3)));
    let mut ins: Vec<_> = b.inside.iter().collect();
    ins.sort();
    let inside = shc_core::json::array(ins.iter().map(|((k, c), n)| format!("[{k},{c},{n}]")));
    format!("{{\"ok\":true,\"on\":{},\"outside\":{outside},\"inside\":{inside}}}", ON.load(Ordering::Acquire))
}
