//! Research aids for the determinism work: the game's creation counter (stamps), its random
//! cursors, the minimap's redraw state and the map's ambient-effect tile list around every tick
//! of a game, and dumps of the data section to a file.

use std::sync::Mutex;

use crate::mem::Ty;

/// The game's global creation counter: every building, unit and effect takes its value as its
/// stamp and adds one.
pub const STAMP: u32 = 0x00D1_9F04;
/// The random generator: two cursors into a table of 20,000 numbers.
pub const RNG: u32 = 0x00EF_B0D0;
/// The minimap: +0x34 progress of a redraw pass (0..100 by 2), +0x38 passes still wanted.
pub const MINIMAP: u32 = 0x00C6_0BE0;
/// The map's list of tiles where ambient effects may appear: count, then the tiles.
pub const LIST_N: u32 = 0x00FB_B5E8 + 0x0055_291C;
pub const LIST: u32 = 0x00FB_B5E8 + 0x0055_292C;
const KEEP: usize = 600;

#[derive(Clone, Copy, Default)]
struct Row {
    tick: i64,
    stamp: i64,
    rng_a: i64,
    rng_b: i64,
    mm34: i64,
    mm38: i64,
    list: i64,
    hash: u64,
}

struct Book {
    rows: Vec<Row>,
    events: Vec<Row>,
    last_hash: u64,
}

static BOOK: Mutex<Book> = Mutex::new(Book { rows: Vec::new(), events: Vec::new(), last_hash: 0 });

fn list_hash() -> (i64, u64) {
    let n = Ty::I32.read(LIST_N).unwrap_or(0).clamp(0, 1000);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for i in 0..n as u32 {
        let v = Ty::I32.read(LIST + 4 * i).unwrap_or(0) as u64;
        h = (h ^ v).wrapping_mul(0x0000_0100_0000_01b3);
    }
    (n, h)
}

fn row(tick: i64) -> Row {
    let r = |a: u32| Ty::I32.read(a).unwrap_or(-1);
    let (list, hash) = list_hash();
    Row {
        tick,
        stamp: r(STAMP),
        rng_a: r(RNG + 0x9C48),
        rng_b: r(RNG + 0x9C4C),
        mm34: r(MINIMAP + 0x34),
        mm38: r(MINIMAP + 0x38),
        list,
        hash,
    }
}

/// Tick hook, before the game's tick step.
pub fn before(tick: i64) {
    let x = row(tick);
    let Ok(mut b) = BOOK.lock() else { return };
    if tick <= 0 {
        b.rows.clear();
        b.events.clear();
        b.last_hash = 0;
    }
    if b.rows.len() < KEEP {
        b.rows.push(x);
    }
    if x.hash != b.last_hash && b.events.len() < 10_000 {
        b.last_hash = x.hash;
        b.events.push(x);
    }
}

pub fn after() {}

fn fmt(r: &Row) -> String {
    format!("[{},{},{},{},{},{},{},\"{:x}\"]", r.tick, r.stamp, r.rng_a, r.rng_b, r.mm34, r.mm38, r.list, r.hash)
}

/// {"trace": rows of the first ticks, "events": rows where the effect list changed}; a row is
/// [tick, stamp counter, random cursor A, cursor B, minimap progress, passes wanted, list size, list hash].
pub fn json() -> (String, String) {
    let Ok(b) = BOOK.lock() else { return ("[]".into(), "[]".into()) };
    (shc_core::json::array(b.rows.iter().map(fmt)), shc_core::json::array(b.events.iter().map(fmt)))
}

/// Write the data section to %TEMP%\shcdet\TAG.bin.
pub fn dump(tag: &str) -> Result<String, String> {
    let (at, size) = crate::schedule::data_section().ok_or("no data section")?;
    let dir = std::env::temp_dir().join("shcdet");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{tag}.bin"));
    let bytes = unsafe { std::slice::from_raw_parts(at as usize as *const u8, size as usize) };
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}
