//! The town's economy month by month, as a player reads it off the scribe's report, the granary,
//! the stockpile and the treasury: food eaten, ale taken to the inns and drunk there, taxes paid,
//! the popularity report's lines and the popularity itself, the crowd at the campfire. Plus the
//! market's prices and the tax levels' table, read from the game.
//!
//! A month is 800 ticks; the game pays taxes and steps the calendar on ticks with t % 800 == 0
//! (population.md). On each such tick the month that just ended is closed into a row.
//!
//! Counts and rates only. Nothing here says what is good.

use std::sync::Mutex;

use shc_core::addresses::Layout;
use shc_core::json::{array, string, Obj};

const MONTH: i64 = 800;
const FOODS: [u32; 4] = [10, 11, 12, 13]; // bread, cheese, meat, apples
const ALE: u32 = 14;
const GOLD: u32 = 15;
/// The real popularity, in 1/100 points (population.md): player block + 0x990.
const POPULARITY: u32 = 0x990;

/// The popularity the scribe's report gives each tax level, in 1/25 points: the immediates of the
/// report's code at 0x446880 (level 0..9: `mov esi, imm32`; 10: `add eax, imm32` at 0x446906;
/// 11: 10's plus the `and al, imm8` at 0x446904, sign-extended). Bribes (0..2) give +1 with no gold
/// (0x446876).
const TAX_POP: [u32; 10] = [0x44688B, 0x446897, 0x4468A3, 0x4468AF, 0x4468BB, 0x4468C7, 0x4468D3, 0x4468DF, 0x4468EB, 0x4468F7];
const TAX_POP_10: u32 = 0x446907;
const TAX_POP_11: u32 = 0x446905;
const TAX_POP_BROKE: u32 = 0x446877;
/// Gold a month per person in tenths, levels 0..=11 (negative: paid out). Measured, not read: the
/// payment rule in population.md (116/116 payments) and fear.md (bribes).
const TAX_GOLD10: [i64; 12] = [-10, -8, -6, 0, 6, 8, 10, 12, 14, 16, 18, 20];

fn w32(addr: u32) -> i64 {
    unsafe { (addr as *const i32).read_unaligned() as i64 }
}

/// The ledger's counts at one moment.
#[derive(Clone, Copy, Default)]
struct Counts {
    eaten: i64,
    ale: i64,
    drunk: i64,
    gold_made: i64,
    gold_used: i64,
}

fn counts() -> Counts {
    let eaten = FOODS.iter().map(|&g| crate::ledger::made_used(g).1).sum();
    let (gold_made, gold_used) = crate::ledger::made_used(GOLD);
    Counts { eaten, ale: crate::ledger::made_used(ALE).1, drunk: crate::people::drink().0, gold_made, gold_used }
}

/// One closed month (or the start).
#[derive(Clone)]
struct Month {
    tick: i64,
    people: i64,
    popularity: i64,
    eaten: i64,
    ale: i64,
    drunk: i64,
    tax: i64,
    idle: i64,
    coverage: i64,
    /// food tax crowding fear religion ale total (the report's lines, points a month)
    parts: [i64; 7],
}

struct Book {
    tick: i64,
    start: Counts,
    before_pay: Option<Counts>,
    months: Vec<Month>,
    tax_last: i64,
}

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

/// Forget the last game (its months, last tax day, counts). Called when a new game starts (`schedule::disarm`), so nothing
/// the plan looks at before the new game's first tick is left over from the game before.
/// Also when a saved game is loaded: what is booked belongs to another game.
pub fn reset() {
    if let Ok(mut g) = BOOK.lock() {
        *g = None;
    }
}

const PARTS: [&str; 7] = ["food", "tax", "crowding", "fear", "religion", "ale", "total"];

fn report(l: &Layout, player: u32) -> (String, [i64; 7]) {
    let s = crate::server::popularity_json(l, player).unwrap_or_default();
    let mut parts = [0; 7];
    for (i, p) in PARTS.iter().enumerate() {
        parts[i] = crate::schedule::report_value_pub(&s, p).unwrap_or(0);
    }
    (s, parts)
}

pub fn popularity(l: &Layout, player: u32) -> i64 {
    l.addr(player, POPULARITY).map_or(0, w32)
}

fn month(l: &Layout, player: u32, tick: i64, c: Counts, start: Counts, tax: i64) -> Month {
    let (s, parts) = report(l, player);
    Month {
        tick,
        people: l.addr(player, l.popularity.people).map_or(0, w32),
        popularity: popularity(l, player),
        eaten: c.eaten - start.eaten,
        ale: c.ale - start.ale,
        drunk: c.drunk - start.drunk,
        tax,
        idle: crate::people::idle_now(),
        coverage: crate::schedule::report_value_pub(&s, "ale_coverage").unwrap_or(0),
        parts,
    }
}

/// The per-tick looks of this module and of people.rs and events.rs. Game thread, every tick,
/// after the ledger and works.rs.
pub fn tick(l: &Layout, tick: i64) {
    crate::people::tick(l, tick);
    crate::events::tick(tick);
    let Ok(player) = crate::server::local_player(l) else { return };
    let Ok(mut g) = BOOK.lock() else { return };
    if !matches!(g.as_ref(), Some(b) if tick >= b.tick) || tick <= 1 {
        let c = counts();
        let first = month(l, player, tick, c, c, 0);
        *g = Some(Book { tick, start: c, before_pay: None, months: vec![first], tax_last: 0 });
        return;
    }
    let b = g.as_mut().unwrap();
    b.tick = tick;
    // The tick before a pay tick: the gold counts before the payment.
    if tick % MONTH == MONTH - 1 {
        b.before_pay = Some(counts());
    } else if tick % MONTH == 0 {
        let c = counts();
        let tax = match b.before_pay.take() {
            Some(p) => (c.gold_made - p.gold_made) - (c.gold_used - p.gold_used),
            None => 0,
        };
        b.tax_last = tax;
        let m = month(l, player, tick, c, b.start, tax);
        b.months.push(m);
        b.start = c;
    }
}

/// The rations level in force and the people the scribe counts.
fn rations_people(l: &Layout, player: u32) -> (i64, i64) {
    (l.addr(player, l.popularity.rations).map_or(0, w32), l.addr(player, l.popularity.people).map_or(0, w32))
}

fn food(l: &Layout, player: u32) -> i64 {
    FOODS.iter().map(|&g| crate::server::stock(l, player, g).1.max(0)).sum()
}

/// Months of food left at the current rations and people, in tenths (9999: nobody eats). The
/// eating rule of food.md: one food every 5000 / (r/2 * P) ticks at rations level r.
fn food_months(l: &Layout, player: u32) -> i64 {
    let (r, p) = rations_people(l, player);
    if r <= 0 || p <= 0 {
        return 9999;
    }
    (food(l, player) * 125 / (r * p)).min(9999)
}

/// Gold a month at the current tax level and people (the game's rule; negative: bribes paid).
fn tax_rate(l: &Layout, player: u32) -> i64 {
    let level = l.addr(player, l.popularity.tax).map_or(3, w32).clamp(0, 11) as usize;
    let (_, p) = rations_people(l, player);
    p * TAX_GOLD10[level] / 10
}

/// Names `look` answers, for the wait parser.
pub const WAITS: &[&str] = &[
    "food_months",
    "eaten_month",
    "eaten_last",
    "ale_month",
    "ale_last",
    "drink_month",
    "tax_last",
    "tax_rate",
    "popularity_exact",
    "popularity_change",
    "events",
    "idle_longest",
    "on_break",
    "jobs_filled",
    "peasants_hired",
];

/// One wait value (see `WAITS` and the `queue` help).
pub fn look(l: &Layout, player: u32, name: &str) -> Option<i64> {
    match name {
        "food_months" => return Some(food_months(l, player)),
        "tax_rate" => return Some(tax_rate(l, player)),
        "popularity_exact" => return Some(popularity(l, player)),
        "events" => return Some(crate::events::logged()),
        "idle_longest" | "on_break" | "jobs_filled" | "peasants_hired" => return crate::people::look(name),
        _ => {}
    }
    let g = BOOK.lock().ok()?;
    // Before the game's first tick (a rule or wait looking when the plan is armed): nothing has
    // been eaten, drunk or paid yet in this game.
    let Some(b) = g.as_ref() else { return WAITS.contains(&name).then_some(0) };
    let last = b.months.last()?;
    Some(match name {
        "eaten_month" => counts().eaten - b.start.eaten,
        "ale_month" => counts().ale - b.start.ale,
        "drink_month" => counts().drunk - b.start.drunk,
        "eaten_last" => last.eaten,
        "ale_last" => last.ale,
        "tax_last" => b.tax_last,
        "popularity_change" => {
            let n = b.months.len();
            if n < 2 {
                0
            } else {
                b.months[n - 1].popularity - b.months[n - 2].popularity
            }
        }
        _ => return None,
    })
}

fn parts_json(p: &[i64; 7]) -> String {
    let mut o = Obj::new();
    for (i, n) in PARTS.iter().enumerate() {
        o = o.int(n, p[i]);
    }
    o.finish()
}

/// `snapshot economy`: {"now": {...}, "popularity": {"now", "month_ago", "three_months_ago":
/// the report's lines; "exact", "change_last_month"}, "months": rows (MONTH_COLUMNS), "inns":
/// [[x, y, drink, drink used, drink carried in]...]}.
pub fn json(l: &Layout, player: u32) -> String {
    let Ok(g) = BOOK.lock() else { return "{}".into() };
    let Some(b) = g.as_ref() else { return "{}".into() };
    let c = counts();
    let (s, parts) = report(l, player);
    let (r, p) = rations_people(l, player);
    let now = Obj::new()
        .int("tick", b.tick)
        .int("people", p)
        .int("rations", r)
        .int("food", food(l, player))
        .int("food_months_x10", food_months(l, player))
        .int("eaten_month", c.eaten - b.start.eaten)
        .int("ale_month", c.ale - b.start.ale)
        .int("drink_month", c.drunk - b.start.drunk)
        .int("ale_coverage", crate::schedule::report_value_pub(&s, "ale_coverage").unwrap_or(0))
        .int("tax_level", l.addr(player, l.popularity.tax).map_or(3, w32))
        .int("tax_rate", tax_rate(l, player))
        .int("tax_last", b.tax_last)
        .int("idle", crate::people::idle_now())
        .finish();
    let n = b.months.len();
    // The report as it stood at the latest month start at least k months back (null before the game had one).
    let ago = |k: i64| {
        b.months.iter().rev().find(|m| m.tick <= b.tick - k * MONTH).map_or("null".to_string(), |m| {
            Obj::new().int("tick", m.tick).int("popularity", m.popularity).raw("parts", &parts_json(&m.parts)).finish()
        })
    };
    let change = if n >= 2 { b.months[n - 1].popularity - b.months[n - 2].popularity } else { 0 };
    let pop = Obj::new()
        .raw("now", &parts_json(&parts))
        .raw("month_ago", &ago(1))
        .raw("three_months_ago", &ago(3))
        .int("exact", popularity(l, player))
        .int("change_last_month", change)
        .finish();
    let rows = b.months.iter().map(|m| {
        format!(
            "[{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}]",
            m.tick, m.people, m.popularity, m.eaten, m.ale, m.drunk, m.tax, m.idle, m.coverage, m.parts[0], m.parts[1],
            m.parts[2], m.parts[3], m.parts[4], m.parts[5], m.parts[6]
        )
    });
    Obj::new()
        .raw("now", &now)
        .raw("popularity", &pop)
        .str("columns", MONTH_COLUMNS)
        .raw("months", &array(rows))
        .raw("inns", &crate::people::inns_json())
        .finish()
}

pub const MONTH_COLUMNS: &str = "tick people popularity eaten ale_to_inns drink_used tax idle ale_coverage food tax_pts crowding fear religion ale_pts total";

/// `snapshot prices`: [[good, name, buy price for 5, sell price for 5]...], read from the game's
/// price table.
pub fn prices_json(l: &Layout) -> String {
    array(l.goods.iter().filter_map(|g| {
        let buy = w32(l.prices + g.id * 8);
        let sell = w32(l.prices + g.id * 8 + 4);
        (buy != 0 || sell != 0).then(|| format!("[{},{},{buy},{sell}]", g.id, string(g.name)))
    }))
}

/// `snapshot taxes`: [[level, popularity points a month, gold a month per 10 people]...]: the
/// popularity from the game's code, the gold from the measured payment rule (negative: paid out).
/// Bribe levels 0..2 with no gold act as no taxes: "broke" is that popularity.
/// The popularity the scribe's report gives tax level `lv` (points a month), read from the game's
/// code (`TAX_POP`).
pub fn tax_pop(lv: usize) -> i64 {
    match lv {
        0..=9 => w32(TAX_POP[lv]) / 25,
        10 => w32(TAX_POP_10) / 25,
        _ => (w32(TAX_POP_10) + (unsafe { *(TAX_POP_11 as *const i8) } as i64)) / 25,
    }
}

/// Gold a month per 10 people at tax level `lv` (measured: `TAX_GOLD10`).
pub fn tax_gold10(lv: usize) -> i64 {
    TAX_GOLD10[lv.min(11)]
}

/// What the policy's `info` inputs read here: the people the scribe counts, the food in the
/// granary and how many of its four kinds there are, the real popularity (1/100 points) and the
/// report's total (points a month: the step popularity takes each month).
pub fn info(l: &Layout, player: u32) -> (i64, i64, i64, i64, i64) {
    let (_, p) = rations_people(l, player);
    let kinds = FOODS.iter().filter(|&&g| crate::server::stock(l, player, g).1 > 0).count() as i64;
    let (_, parts) = report(l, player);
    (p, food(l, player), kinds, popularity(l, player), parts[6])
}

pub fn taxes_json() -> String {
    let pop = tax_pop;
    let rows = array((0..12).map(|lv| format!("[{lv},{},{}]", pop(lv), TAX_GOLD10[lv])));
    Obj::new()
        .str("columns", "level popularity gold_per_10_people")
        .raw("levels", &rows)
        .int("broke", w32(TAX_POP_BROKE) / 25)
        .finish()
}

