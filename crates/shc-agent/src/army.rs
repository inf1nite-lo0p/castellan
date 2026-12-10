//! The army figure: how many horse archers (unit type 74) the player could hire now. Nothing is
//! recruited; the numbers are the ones the game's recruit command checks (troops.md on the
//! `troops-research` branch has how each was found; the code is read from 1.1's disassembly).
//!
//! The command (31, type 74) runs 0x463FA0, then 0x527E00 (thiscall, ecx = the unit table
//! 0x177F5A8), which for type 74:
//! * refuses when live troops `[B+0xE6C]` + recruits on their way `[B+0x4234]` ≥ the cap
//!   `[0xD83A94]` (in 0x463FA0);
//! * sets the price with `mov ebx, 0x50` at 0x527E7B (80; read from the code here) and refuses
//!   when gold `[B+0xE3C]` < price (signed);
//! * takes the first unit record 1..`[0x177F5A8]` (stride 0x490) with kind `+0x34E` = 1 (a
//!   peasant), owner `+0x356` = the player, `+0x560` = 0, state `+0x34C` = 2 and task step
//!   `+0x580` not 4, 5, 0x6A or 0x6D, marks it 0x6D (so the next recruit skips it) and takes the
//!   price from the gold. None: refused.
//!
//! So on one tick N commands make min(N, those peasants (`idle`), gold / price, cap room) recruits.
//!
//! The figure (`archers`, `policy::core::archers`) counts the workers too (the owner's choice: the
//! recruiting is done for the bot, which may put its buildings to sleep first): min(`people`,
//! gold / price, cap room), where `people` is the game's people counter `[B+0x9A8]`, the number the
//! records carry. With families off (the trainer's rules) it is the player's peasants and workers:
//! troops are not in it (a recruit lowers it by one), and every building put to sleep gave its
//! workers back as recruit-checked idle peasants within about 200 ticks (live, 2026-12-10). 0
//! without a mercenary post: the game does not check the post (troops.md, seen), the figure does:
//! `[B+0xB7C]`, the player's first mercenary post (the building every mercenary recruit walks to),
//! not 0.

use shc_core::addresses::Layout;
use shc_core::json::Obj;

use crate::mem::Ty;

pub const HORSE_ARCHER: i32 = 74;
/// The mercenary post's building kind (its build type is 86).
const POST_KIND: i64 = 8;

const POST: u32 = 0xB7C;
const GOLD: u32 = 0xE3C;
const TROOPS: u32 = 0xE6C;
const ON_WAY: u32 = 0x4234;
const CAP: u32 = 0x00D8_3A94;
/// 0x527E00 writes its outcome to `[ecx + 0x2B8]` (ecx = the unit table 0x177F5A8): 0 made,
/// 1 not enough gold, 3 no peasant it could take (troops.md).
const LAST_RECRUIT: u32 = 0x0177_F860;
/// `mov ebx, imm32` (opcode 0xBB) setting a horse archer's price in 0x527E00.
const PRICE_AT: u32 = 0x0052_7E7B;
/// The panel's check reads this table (0x463F10): i32 per unit type.
const PRICE_TABLE: u32 = 0x0065_2500;
// Unit record fields the peasant search reads.
const KIND: u32 = 0x34E;
const OWNER: u32 = 0x356;
const BUSY: u32 = 0x560;
const STATE: u32 = 0x34C;
const TASK: u32 = 0x580;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Army {
    pub post: bool,
    pub post_id: i64,
    /// The player's buildings of the post's kind (a check on `post_id`).
    pub posts: i64,
    pub idle: i64,
    pub people: i64,
    pub gold: i64,
    pub price: i64,
    pub price_table: i64,
    pub troops: i64,
    pub on_way: i64,
    pub cap: i64,
    pub archers: i64,
    /// The outcome of the last recruit command of any player (`LAST_RECRUIT`).
    pub last: i64,
}

fn r16(a: u32) -> i64 {
    unsafe { (a as *const i16).read_unaligned() as i64 }
}

/// The game's price for a horse archer: the immediate of its `mov ebx` in 0x527E00 (what both the
/// check and the take use), or the panel's table if the code is not the expected one.
fn price() -> (i64, i64) {
    let table = Ty::I32.read(PRICE_TABLE + 4 * HORSE_ARCHER as u32).unwrap_or(0);
    let code = crate::mem::read(PRICE_AT, 5).filter(|b| b[0] == 0xBB).map(|b| i32::from_le_bytes([b[1], b[2], b[3], b[4]]) as i64);
    (code.unwrap_or(table), table)
}

/// Peasants the recruit search would take now (see the module notes).
pub fn idle(l: &Layout, player: u32) -> i64 {
    let n = Ty::I32.read(l.units).unwrap_or(0).clamp(0, l.unit_count as i64) as u32;
    (1..n)
        .map(|id| l.units + id * l.unit_stride)
        .filter(|&u| {
            r16(u + KIND) == 1 && r16(u + OWNER) == player as i64 && r16(u + BUSY) == 0 && r16(u + STATE) == 2 && !matches!(r16(u + TASK), 4 | 5 | 0x6A | 0x6D)
        })
        .count() as i64
}

/// The figure and its parts now. Game thread.
pub fn read(l: &Layout, player: u32) -> Army {
    let at = |off: u32| l.addr(player, off).and_then(|a| Ty::I32.read(a)).unwrap_or(0);
    let (price, price_table) = price();
    let mut a = Army {
        post_id: at(POST),
        posts: crate::server::records(l, Some(player)).iter().filter(|r| r.kind == POST_KIND).count() as i64,
        idle: idle(l, player),
        people: l.field("people").map_or(0, |f| at(f.offset)),
        gold: at(GOLD),
        price,
        price_table,
        troops: at(TROOPS),
        on_way: at(ON_WAY),
        cap: Ty::I32.read(CAP).unwrap_or(0),
        last: Ty::I32.read(LAST_RECRUIT).unwrap_or(-1),
        ..Army::default()
    };
    a.post = a.post_id != 0;
    a.archers = crate::policy::core::archers(a.post, a.people, a.gold, a.price, a.cap - a.troops - a.on_way);
    a
}

pub fn json(a: &Army) -> String {
    Obj::new()
        .bool("ok", true)
        .int("post", a.post as i64)
        .int("post_id", a.post_id)
        .int("posts", a.posts)
        .int("idle", a.idle)
        .int("people", a.people)
        .int("gold", a.gold)
        .int("price", a.price)
        .int("price_table", a.price_table)
        .int("troops", a.troops)
        .int("on_way", a.on_way)
        .int("cap", a.cap)
        .int("archers", a.archers)
        .int("last", a.last)
        .finish()
}
