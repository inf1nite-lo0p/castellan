//! Fingerprints of the game's state through a game, to tell whether two plays of one plan are
//! the same game, and if not, from which tick and in what they differ.
//!
//! Gold and people at the end say little: two games can part early and end alike, and an end
//! that differs does not say where it began. So every `EVERY` ticks the agent hashes four things
//! and keeps the four numbers with the tick:
//!
//! * goods: every player's stock and goods on the way;
//! * buildings: for every record in use, its kind, owner, place, stamp, workers and store amount;
//! * units: for every living unit of any player (animals too), its kind, owner, stamp, place,
//!   goods in hand, workplace and task step;
//! * raw (every `RAW_EVERY` ticks, 0 between): all the bytes of the building and unit tables,
//!   to catch a difference in a field the lists above leave out, except a unit's place on the
//!   screen (`UNIT_DRAWN`), which the drawing writes from the camera.
//!
//! Two plays are the same game when all their rows match.

use std::sync::Mutex;

use shc_core::addresses::Layout;

pub const EVERY: i64 = 200;
pub const RAW_EVERY: i64 = 1200;
const PLAYERS: u32 = 8;
/// Bytes of a unit record that only the drawing writes (offset, length): left out of `raw`.
const UNIT_DRAWN: &[(usize, usize)] = &[(0x24C, 8), (0x2D4, 8)];
/// The same for a building record (read by the drawing at 0x4DE2BF and 0x4E0B7C).
const BUILDING_DRAWN: &[(usize, usize)] = &[(0xD0, 2)];

struct Book {
    tick: i64,
    rows: Vec<[u64; 5]>,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn word(&mut self, v: u64) {
        // One multiply for each 8 bytes (FNV's shape; a byte at a time would be 8 times slower).
        self.0 = (self.0 ^ v).wrapping_mul(0x0000_0100_0000_01b3);
        self.0 ^= self.0 >> 29;
    }
    fn bytes(&mut self, addr: u32, len: u32) {
        let mut a = addr;
        let end = addr + len / 8 * 8;
        while a < end {
            self.word(unsafe { (a as *const u64).read_unaligned() });
            a += 8;
        }
    }
}

fn w16(addr: u32) -> u64 {
    unsafe { (addr as *const u16).read_unaligned() as u64 }
}

fn w32(addr: u32) -> u64 {
    unsafe { (addr as *const u32).read_unaligned() as u64 }
}

/// Game thread, every tick (it acts on every `EVERY`-th).
pub fn tick(l: &Layout, tick: i64) {
    let Ok(mut book) = BOOK.lock() else { return };
    if !matches!(book.as_ref(), Some(b) if tick > b.tick) || tick <= 1 {
        *book = Some(Book { tick, rows: Vec::new() });
    }
    let b = book.as_mut().unwrap();
    b.tick = tick;
    if tick % EVERY != 0 {
        return;
    }
    let mut goods = Fnv::new();
    for p in 1..=PLAYERS {
        for g in l.goods {
            if let (Some(a), Some(c)) = (l.addr(p, l.goods_stock + 4 * g.id), l.addr(p, l.goods_pending + 4 * g.id)) {
                goods.word(w32(a) | w32(c) << 32);
            }
        }
    }
    let last = (w32(l.buildings) as u32).min(10_000);
    let mut bld = Fnv::new();
    for id in 1..=last {
        let r = l.buildings + id * l.building_stride;
        let kind = w16(r + l.building.kind);
        if kind == 0 {
            continue;
        }
        bld.word(id as u64 | kind << 16 | w16(r + l.building.owner) << 32 | w16(r + l.building.x) << 48);
        bld.word(w16(r + l.building.y) | w32(r + l.building.stamp) << 16 | w16(r + l.building.workers_have) << 48);
        bld.word(w16(r + 0x198) | w16(r + 0x1A0) << 16);
    }
    let mut units = Fnv::new();
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) != 2 {
            continue;
        }
        units.word(id as u64 | w16(u + l.unit.kind) << 16 | w16(u + l.unit.owner) << 32 | w16(u + l.unit.x) << 48);
        units.word(w16(u + l.unit.y) | w32(u + l.unit.stamp) << 16 | w16(u + 0x648) << 48);
        units.word(w16(u + 0x658) | w16(u + 0x580) << 16 | w16(u + 0x5F6) << 32);
    }
    let mut raw = Fnv::new();
    if tick % RAW_EVERY == 0 {
        let mut rec = vec![0u8; l.building_stride as usize];
        let mut tail = Vec::new();
        for id in 0..=last {
            let b = l.buildings + id * l.building_stride;
            unsafe { std::ptr::copy_nonoverlapping(b as usize as *const u8, rec.as_mut_ptr(), rec.len()) };
            for &(at, n) in BUILDING_DRAWN {
                rec[at..at + n].fill(0);
            }
            tail.extend_from_slice(&rec);
        }
        for c in tail.chunks_exact(8) {
            raw.word(u64::from_le_bytes(c.try_into().unwrap()));
        }
        // Units: all but where the drawing keeps each unit's place on the screen (written by the
        // frame's drawing at 0x4DC0A1.. from the view origin 0x99BD00, so it differs with the
        // camera and with when frames fall; determinism.md).
        let mut rec = vec![0u8; l.unit_stride as usize];
        for id in 0..l.unit_count {
            let u = l.units + id * l.unit_stride;
            unsafe { std::ptr::copy_nonoverlapping(u as usize as *const u8, rec.as_mut_ptr(), rec.len()) };
            for &(at, n) in UNIT_DRAWN {
                rec[at..at + n].fill(0);
            }
            for c in rec.chunks_exact(8) {
                raw.word(u64::from_le_bytes(c.try_into().unwrap()));
            }
        }
    } else {
        raw.0 = 0;
    }
    b.rows.push([tick as u64, goods.0, bld.0, units.0, raw.0]);
}

/// Rows `[tick, "goods", "buildings", "units", "raw"]` (hashes as hex; raw "0" between its ticks).
pub fn json() -> String {
    let Ok(book) = BOOK.lock() else { return "[]".into() };
    let Some(b) = book.as_ref() else { return "[]".into() };
    let rows: Vec<String> = b
        .rows
        .iter()
        .map(|r| format!("[{},\"{:x}\",\"{:x}\",\"{:x}\",\"{:x}\"]", r[0], r[1], r[2], r[3], r[4]))
        .collect();
    shc_core::json::array(rows)
}

/// Forget this game's record (a saved game was loaded: what is booked belongs to another game).
pub fn reset() {
    if let Ok(mut book) = BOOK.lock() {
        *book = None;
    }
}
