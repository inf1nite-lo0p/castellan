//! The wealth figure: his gold, and every good he holds (stockpile, granary, armoury: the game's
//! per-player goods counts) valued at the game's own selling price, read now (`prices`' sell5 / 5
//! a unit). Goods with no price (buy and sell 0, as `prices` leaves out) and gold itself count 0.

use shc_core::addresses::Layout;
use shc_core::json::Obj;

use crate::mem::Ty;

pub struct Wealth {
    pub gold: i64,
    /// The goods' value in gold: sum of held × sell5, / 5.
    pub goods: f64,
    /// [good, held, sell5] for every priced good.
    pub rows: Vec<[i64; 3]>,
}

pub fn read(l: &Layout, player: u32) -> Wealth {
    let mut rows = Vec::new();
    let mut sum = 0i64;
    for g in 0..25u32 {
        let buy = Ty::I32.read(l.prices + g * 8).unwrap_or(0);
        let sell = Ty::I32.read(l.prices + g * 8 + 4).unwrap_or(0);
        if (buy == 0 && sell == 0) || g == l.good_gold {
            continue;
        }
        let held = crate::server::stock(l, player, g).1.max(0);
        sum += held * sell;
        rows.push([g as i64, held, sell]);
    }
    Wealth { gold: crate::server::stock(l, player, l.good_gold).0, goods: sum as f64 / 5.0, rows }
}

/// The snapshot's `wealth`: {"goods": value, "gold": gold}.
pub fn json(w: &Wealth) -> String {
    Obj::new().raw("goods", &format!("{}", w.goods)).int("gold", w.gold).finish()
}

/// The `wealth` command: the same, with each priced good's [good, held, sell5].
pub fn command_json(w: &Wealth) -> String {
    let rows: Vec<String> = w.rows.iter().map(|r| format!("[{},{},{}]", r[0], r[1], r[2])).collect();
    Obj::new()
        .bool("ok", true)
        .raw("goods", &format!("{}", w.goods))
        .int("gold", w.gold)
        .str("columns", "good held sell5")
        .raw("rows", &format!("[{}]", rows.join(",")))
        .finish()
}
