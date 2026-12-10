//! Moves a player has that are not builds: deleting one of his buildings picked by a rule, and
//! choosing what a workshop makes (`policy hands on`; also plan steps, so a policy game replays).
//!
//! What a workshop makes is a setting per building kind, like the gap: it is given to every
//! building of the kind he has and to every one built later, until changed (player command 33,
//! `[record, good, stamp]`, trade.md). Kept here, not in the policy's state, so a plan replays it
//! the same way with the policy off.

use std::collections::BTreeMap;
use std::sync::Mutex;

use shc_core::addresses::Layout;
use crate::mem::Ty;

/// A building record of the player's: (id, kind, stamp, workers it takes, workers it has). Read
/// in place (the building table is a fixed array in the game's data section).
fn own(l: &Layout, player: u32) -> Vec<(u32, i64, i64, i64, i64)> {
    let w16 = |a: u32| unsafe { (a as *const i16).read_unaligned() as i64 };
    let last = Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    (1..=last)
        .filter_map(|id| {
            let r = l.buildings + id * l.building_stride;
            (w16(r + l.building.owner) == player as i64 && w16(r + l.building.kind) > 0).then(|| {
                let stamp = unsafe { ((r + l.building.stamp) as *const i32).read_unaligned() as i64 };
                (id, w16(r + l.building.kind), stamp, w16(r + l.building.workers_need), w16(r + l.building.workers_have))
            })
        })
        .collect()
}

/// The products a workshop kind can make (market good ids), its default first (trade.md: the
/// fletcher's bows 17 or crossbows 18, the poleturner's spears 19 or pikes 20, the blacksmith's
/// swords 22 or maces 21). The armourer and the tanner make one thing each.
pub fn products(kind: i64) -> &'static [u32] {
    match kind {
        12 => &[17, 18],
        14 => &[19, 20],
        13 => &[22, 21],
        _ => &[],
    }
}

/// The player command that sets a workshop's product.
const CMD_PRODUCT: u32 = 33;

/// How often (ticks) new buildings are given the setting.
const EVERY: i64 = 10;

#[derive(Default)]
struct Make {
    /// The product wanted, by kind (none: the default).
    want: BTreeMap<i64, u32>,
    /// What each building (by stamp) was last told to make (none: nothing, it makes the default).
    told: BTreeMap<i32, u32>,
}

static MAKE: Mutex<Option<Make>> = Mutex::new(None);

/// A new game (or a load): no settings.
pub fn reset() {
    if let Ok(mut m) = MAKE.lock() {
        *m = None;
    }
}

/// The product in force for a kind (its default when none was set).
pub fn making(kind: i64) -> Option<u32> {
    let want = MAKE.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.want.get(&kind).copied()));
    want.or_else(|| products(kind).first().copied())
}

/// Set what `kind` makes from now; its buildings are told at once. Game thread.
pub fn set(l: &Layout, kind: i64, good: u32) -> Result<(), String> {
    if !products(kind).contains(&good) {
        return Err(format!("kind {kind} cannot make good {good}"));
    }
    {
        let mut m = MAKE.lock().map_err(|_| "busy")?;
        m.get_or_insert_with(Make::default).want.insert(kind, good);
    }
    apply(l);
    Ok(())
}

/// Every tick (acts on every `EVERY`-th): tell new buildings the setting. Game thread.
pub fn tick(l: &Layout, tick: i64) {
    if tick > 0 && tick % EVERY == 0 {
        apply(l);
    }
}

fn apply(l: &Layout) {
    let Ok(mut m) = MAKE.lock() else { return };
    let Some(m) = m.as_mut() else { return };
    if m.want.is_empty() {
        return;
    }
    let Ok(player) = crate::server::local_player(l) else { return };
    for (id, kind, stamp, _, _) in own(l, player) {
        let Some(&good) = m.want.get(&kind) else { continue };
        let stamp = stamp as i32;
        let now = m.told.get(&stamp).copied().or_else(|| products(kind).first().copied());
        if now != Some(good) {
            crate::server::queue(l, CMD_PRODUCT, &[id as i32, good as i32, stamp]);
            m.told.insert(stamp, good);
        }
    }
}

/// Which of his buildings of a kind a delete takes.
pub const WHICH: [&str; 3] = ["newest", "oldest", "idle"];

/// Per kind of his buildings: the record of the newest, the oldest (by stamp: the order they were
/// placed), and the oldest of those that take workers and have none (idle). Game thread.
pub fn picks(l: &Layout, player: u32) -> BTreeMap<i64, [Option<u32>; 3]> {
    let mut out: BTreeMap<i64, [Option<(i64, u32)>; 3]> = BTreeMap::new();
    for (id, kind, stamp, need, have) in own(l, player) {
        let e = out.entry(kind).or_insert([None; 3]);
        if e[0].is_none_or(|(s, _)| stamp > s) {
            e[0] = Some((stamp, id));
        }
        if e[1].is_none_or(|(s, _)| stamp < s) {
            e[1] = Some((stamp, id));
        }
        if need > 0 && have <= 0 && e[2].is_none_or(|(s, _)| stamp < s) {
            e[2] = Some((stamp, id));
        }
    }
    out.into_iter().map(|(k, v)| (k, v.map(|p| p.map(|p| p.1)))).collect()
}

/// The building a delete of `kind` by rule `which` (index into `WHICH`) takes now.
pub fn pick(l: &Layout, player: u32, kind: i64, which: usize) -> Option<u32> {
    picks(l, player).get(&kind).and_then(|p| p[which])
}
