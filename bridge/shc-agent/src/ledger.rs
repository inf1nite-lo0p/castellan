//! Where each good came from and went, for the local player, kept tick by tick.
//!
//! The game shows a player the stock of a good; a player watching the town also sees why it
//! moves: carts arriving, a building going up, a trade, people eating. The stock number alone
//! does not say that, so the agent keeps the account: every tick it takes the change of each
//! good's stock and books it by what caused it.
//!
//! * `start`: starting goods arriving (the game's own "still to come" count went down by it).
//! * `bought` / `sold`: a change within a few ticks of a market action on that good.
//! * `built`: a fall within a few ticks of a building being placed that costs that good.
//! * `refunded`: a rise within a few ticks of a building being deleted (the game gives back part
//!   of what it cost).
//! * `made`: any other rise (workers bringing it in; for gold: taxes).
//! * `used`: any other fall (eaten, taken by a workshop, an inn; for gold: bribes).
//!
//! Booking by time is exact unless two causes move one good in the same few ticks (a cart of
//! wood arriving on the tick a hovel is paid for books to the building). The totals always
//! balance: start + made + bought + refunded - sold - built - used = the stock.

use std::sync::Mutex;

use shc_core::addresses::Layout;
use shc_core::json::Obj;

const GOODS: usize = 32;
/// Ticks after an action in which a change of its goods is booked to it.
const TRADE_TICKS: u32 = 4;
const BUILD_TICKS: u32 = 3;

#[derive(Clone, Copy, PartialEq)]
enum Cause {
    Trade,
    Build,
    Delete,
}

#[derive(Clone, Copy, Default)]
struct Line {
    start: i64,
    made: i64,
    bought: i64,
    sold: i64,
    built: i64,
    used: i64,
    refunded: i64,
}

struct Book {
    tick: i64,
    stock: [i64; GOODS],
    coming: [i64; GOODS],
    lines: [Line; GOODS],
    /// (good, last tick it counts, cause)
    expect: Vec<(u32, u32, Cause)>,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn read(addr: Option<u32>) -> i64 {
    // The player's block is a fixed table in the game's data section: read in place (this runs
    // on every game tick; a checked read is a system call).
    addr.map_or(0, |a| unsafe { (a as *const i32).read_unaligned() as i64 })
}

fn now(l: &Layout, player: u32) -> ([i64; GOODS], [i64; GOODS]) {
    let (mut stock, mut coming) = ([0; GOODS], [0; GOODS]);
    for g in l.goods {
        let i = g.id as usize;
        if i < GOODS {
            stock[i] = read(l.addr(player, l.goods_stock + 4 * g.id));
            coming[i] = read(l.addr(player, l.goods_pending + 4 * g.id));
        }
    }
    (stock, coming)
}

/// Book this tick's changes. Game thread, once a tick, before the plan acts.
pub fn tick(l: &Layout, tick: i64) {
    let Ok(player) = crate::server::local_player(l) else { return };
    let (stock, coming) = now(l, player);
    let Ok(mut book) = BOOK.lock() else { return };
    let b = match book.as_mut() {
        Some(b) if tick > b.tick => b,
        _ => {
            // A new game (or the first tick seen): what is there now is the opening balance.
            let mut lines = [Line::default(); GOODS];
            for i in 0..GOODS {
                lines[i].start = stock[i];
            }
            *book = Some(Book { tick, stock, coming, lines, expect: Vec::new() });
            return;
        }
    };
    b.expect.retain(|e| e.1 as i64 >= tick);
    for i in 0..GOODS {
        let d = stock[i] - b.stock[i];
        if d == 0 {
            continue;
        }
        let line = &mut b.lines[i];
        let cause = b.expect.iter().find(|e| e.0 as usize == i).map(|e| e.2);
        if d > 0 && b.coming[i] - coming[i] == d {
            line.start += d;
        } else {
            match (cause, d > 0) {
                (Some(Cause::Trade), true) => line.bought += d,
                (Some(Cause::Trade), false) => line.sold -= d,
                (Some(Cause::Build), false) => line.built -= d,
                (Some(Cause::Delete), true) => line.refunded += d,
                (_, true) => line.made += d,
                (_, false) => line.used -= d,
            }
        }
    }
    b.tick = tick;
    b.stock = stock;
    b.coming = coming;
}

fn expect(l: &Layout, goods: &[u32], ticks: u32, cause: Cause) {
    let tick = crate::mem::Ty::I32.read(l.tick).unwrap_or(0) as u32;
    if let Ok(mut book) = BOOK.lock() {
        if let Some(b) = book.as_mut() {
            for &g in goods {
                b.expect.retain(|e| !(e.0 == g && e.2 == cause));
                // A trade is the later cause when both are waiting on one good.
                let at = if cause == Cause::Trade { 0 } else { b.expect.len() };
                b.expect.insert(at, (g, tick + ticks, cause));
            }
        }
    }
}

/// A market action on `good` was just queued: it moves that good and gold.
pub fn traded(l: &Layout, good: u32) {
    expect(l, &[good, l.good_gold], TRADE_TICKS, Cause::Trade);
}

/// A building was just placed: it is paid for over the next ticks, in the goods buildings cost.
pub fn built(l: &Layout) {
    let goods: Vec<u32> = ["wood", "stone", "iron", "pitch", "gold"]
        .iter()
        .filter_map(|name| l.goods.iter().find(|g| g.name == *name).map(|g| g.id))
        .collect();
    expect(l, &goods, BUILD_TICKS, Cause::Build);
}

/// A building was just deleted: what the game gives back arrives over the next ticks.
pub fn deleted(l: &Layout) {
    let goods: Vec<u32> = ["wood", "stone", "iron", "pitch", "gold"]
        .iter()
        .filter_map(|name| l.goods.iter().find(|g| g.name == *name).map(|g| g.id))
        .collect();
    expect(l, &goods, BUILD_TICKS, Cause::Delete);
}

/// {"wood": {"start", "made", "bought", "sold", "built", "used", "refunded"}, ...}: goods that moved at all.
pub fn json(l: &Layout) -> String {
    let Ok(book) = BOOK.lock() else { return "{}".into() };
    let Some(b) = book.as_ref() else { return "{}".into() };
    let mut o = Obj::new();
    for g in l.goods {
        let i = g.id as usize;
        if i >= GOODS {
            continue;
        }
        let x = b.lines[i];
        if [x.start, x.made, x.bought, x.sold, x.built, x.used, x.refunded].iter().all(|&v| v == 0) {
            continue;
        }
        let line = Obj::new()
            .int("start", x.start)
            .int("made", x.made)
            .int("bought", x.bought)
            .int("sold", x.sold)
            .int("built", x.built)
            .int("used", x.used)
            .int("refunded", x.refunded)
            .finish();
        o = o.raw(g.name, &line);
    }
    o.finish()
}

/// (made, used) of one good so far this game (econ.rs takes the month's food eaten, ale taken to
/// the inns and taxes from it).
pub fn made_used(good: u32) -> (i64, i64) {
    let Ok(book) = BOOK.lock() else { return (0, 0) };
    match book.as_ref() {
        Some(b) if (good as usize) < GOODS => (b.lines[good as usize].made, b.lines[good as usize].used),
        _ => (0, 0),
    }
}

/// (bought, sold) of one good so far this game (policy.rs checks a market order moved something).
pub fn bought_sold(good: u32) -> (i64, i64) {
    let Ok(book) = BOOK.lock() else { return (0, 0) };
    match book.as_ref() {
        Some(b) if (good as usize) < GOODS => (b.lines[good as usize].bought, b.lines[good as usize].sold),
        _ => (0, 0),
    }
}

/// Every good's (made, used, bought, sold, built) so far this game, by good id (0..32).
pub fn lines() -> Vec<[i64; 5]> {
    let Ok(book) = BOOK.lock() else { return vec![[0; 5]; GOODS] };
    match book.as_ref() {
        Some(b) => b.lines.iter().map(|x| [x.made, x.used, x.bought, x.sold, x.built]).collect(),
        None => vec![[0; 5]; GOODS],
    }
}

/// Forget this game's record (a saved game was loaded: what is booked belongs to another game).
pub fn reset() {
    if let Ok(mut book) = BOOK.lock() {
        *book = None;
    }
}
