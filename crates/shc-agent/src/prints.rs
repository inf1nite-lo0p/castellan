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
//!   to catch a difference in a field the lists above leave out. (If it differs between two
//!   plays whose other three always match, the tables hold something that is not game state,
//!   such as an address, and it should be ignored.)
//!
//! Two plays are the same game when all their rows match.

use std::sync::Mutex;

use shc_core::addresses::Layout;

pub const EVERY: i64 = 200;
pub const RAW_EVERY: i64 = 1200;
const PLAYERS: u32 = 8;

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
        raw.bytes(l.buildings, (last + 1) * l.building_stride);
        raw.bytes(l.units, l.unit_count * l.unit_stride);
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
