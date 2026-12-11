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
    note_before(tick);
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

/// The stamp counter and both random cursors at one moment.
fn counters() -> [i32; 3] {
    let r = |a: u32| Ty::I32.read(a).unwrap_or(-1) as i32;
    [r(STAMP), r(RNG + 0x9C48), r(RNG + 0x9C4C)]
}

/// Round two: every tick of a game, the counters before the tick's step, and every change to them
/// between the end of one tick and the start of the next (made outside the simulation's step:
/// a frame, a message, the agent's own work after the step).
struct Ticks {
    /// [stamp, cursor A, cursor B] before each tick's step, by tick.
    rows: Vec<[i32; 3]>,
    /// The counters after the last tick's step (and that tick), or None.
    last: Option<(i64, [i32; 3])>,
    /// [tick, which (0 stamp, 1 A, 2 B), value after the last step, value now].
    between: Vec<[i64; 4]>,
}

static TICKS: Mutex<Ticks> = Mutex::new(Ticks { rows: Vec::new(), last: None, between: Vec::new() });
const MAX_TICKS: usize = 40_000;

fn note_before(tick: i64) {
    let c = counters();
    let Ok(mut t) = TICKS.lock() else { return };
    if tick <= 0 {
        t.rows.clear();
        t.between.clear();
    }
    if let Some((lt, lc)) = t.last {
        if lt + 1 == tick {
            for i in 0..3 {
                if lc[i] != c[i] && t.between.len() < 10_000 {
                    t.between.push([tick, i as i64, lc[i] as i64, c[i] as i64]);
                }
            }
        }
    }
    if tick >= 0 && (tick as usize) < MAX_TICKS {
        let n = tick as usize;
        if t.rows.len() <= n {
            t.rows.resize(n + 1, [-1; 3]);
        }
        t.rows[n] = c;
    }
}

/// Tick hook, after the game's tick step (and before the agent's own work).
pub fn after(tick: i64) {
    let c = counters();
    if let Ok(mut t) = TICKS.lock() {
        t.last = Some((tick, c));
    }
}

/// Tick hook, at its very end (after the agent's own work): the agent's own changes show as
/// `between` events too, so they are told apart by this second mark (which 3 = agent).
pub fn end(tick: i64) {
    let c = counters();
    if let Ok(mut t) = TICKS.lock() {
        if let Some((lt, lc)) = t.last {
            if lt == tick {
                for i in 0..3 {
                    if lc[i] != c[i] && t.between.len() < 10_000 {
                        t.between.push([tick, 3 + i as i64, lc[i] as i64, c[i] as i64]);
                    }
                }
            }
        }
        t.last = Some((tick, c));
    }
}

/// {"between": [[tick, which, was, now]...] (which 0..2: stamp, A, B changed between ticks;
/// 3..5: the same changed by the agent's work after the step), "rows": [[tick, stamp, A, B]] for
/// ticks t0..t1 (before each step)}.
pub fn ticks_json(t0: i64, t1: i64) -> String {
    let Ok(t) = TICKS.lock() else { return "{}".into() };
    let between = shc_core::json::array(t.between.iter().map(|b| format!("[{},{},{},{}]", b[0], b[1], b[2], b[3])));
    let rows = shc_core::json::array(
        (t0.max(0)..=t1.min(t.rows.len() as i64 - 1)).map(|i| {
            let r = t.rows[i as usize];
            format!("[{i},{},{},{}]", r[0], r[1], r[2])
        }),
    );
    format!("{{\"ok\":true,\"between\":{between},\"rows\":{rows},\"ticks\":{}}}", t.rows.len())
}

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
