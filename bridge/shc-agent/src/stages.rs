//! What is on its way through his town, read from the building and unit records (econ9 steps 3
//! and 4; measured in trainer/mech/v3_arrivals_*, v4_stage_*, v4_phase_*, v9_product_*):
//! the arrival counter, goods at each stage of the raw-material chains in their own units,
//! goods in workers' hands, each processing worker's phase, and the workshops' products.
//! Facts the game holds, nothing worked out from them.

use shc_core::addresses::Layout;

// Unit record fields (16-bit), from the unit's address (units.md).
const STEP: u32 = 0x580;
const HAND: u32 = 0x648;
const TARGET: u32 = 0x5F6;
// Building record fields.
const LOGS: u32 = 0x138; // a hut's logs lying, 0..3
const PIECES: u32 = 0x13C; // a hut's sawn pieces, 0..3 (3 pieces = one trip of wood)
const BLOCKS: u32 = 0x144; // a quarry pile's or an ox tether's stone blocks
const IRON: u32 = 0x14C; // an iron mine's piece waiting
const PILE_OF: u32 = 0x1A6; // a quarry's pile (building id)
const JOB: u32 = 0x2A2; // a workshop's product under way (good id)
const ORDERED: u32 = 0x2A4; // a workshop's product for its next job
/// The player's arrival counter (i32 in the player block): 2000 neutral, a peasant comes at 4000
/// (when there is room), one leaves at 0.
const ARRIVAL: u32 = 0x99C;
/// Taxes built up toward the next pay day (tick % 800 == 0), and bribes built up, each an i32 in
/// the player block in tenths of gold; a quarter's share is added on ticks % 200 == 0, the sum
/// is paid (whole gold, the rest dropped) and reset on the pay day (v3_tax.md).
const TAX_ACCRUED: u32 = 0x2A88;
const BRIBE_ACCRUED: u32 = 0x2A74;
/// The tax level the game applies (committed), 0..=11; and the popularity report's tax index,
/// which reads 3 (no tax) in a game with no tax order yet while the committed level reads 0.
const TAX_COMMITTED: u32 = 0x950;
const TAX_REPORT: u32 = 0x2AB8;

/// The goods counted in workers' hands, in this order (`Chain::hands`).
pub const HANDS: [&str; 10] = ["wood", "stone_loads", "iron", "wheat", "hops", "apples", "cheese", "bread", "ale", "weapons"];
/// The processing workplaces whose workers' phases are counted: (building kind, unit kind,
/// workers a building).
pub const PROCESSING: [(i64, i64, i64); 8] = [(34, 15, 3), (17, 16, 1), (18, 17, 1), (12, 4, 1), (14, 18, 1), (13, 19, 1), (15, 20, 1), (16, 21, 1)];
/// A worker's phase: fetching input, working, holding what it made, delivering, standing at its
/// workplace (idle: a rest after a trip, or waiting for input the store lacks; the store's stock
/// of the input, which he also sees, tells the two apart). Checked on 22 replayed games
/// (v4_phasecheck.md): each phase is followed by what it says in 94-100% of episodes a type.
pub const PHASES: [&str; 5] = ["fetch", "work", "hold", "deliver", "idle"];

/// The phase (index into `PHASES`) of a processing worker of `unit` kind at task `step`; None:
/// none of them (walking home, a passing moment).
pub fn phase(unit: i64, step: i64) -> Option<usize> {
    let p = match unit {
        // fletcher
        4 => match step {
            1 | 2 => 0,
            4 | 5 => 1,
            6 => 2,
            7 => 3,
            8 => 4,
            _ => return None,
        },
        // poleturner, blacksmith, armourer
        18..=20 => match step {
            2 | 3 => 0,
            5 | 6 => 1,
            7 => 2,
            8 => 3,
            1 | 9 => 4,
            _ => return None,
        },
        // brewer
        17 => match step {
            2 | 3 => 0,
            5 | 6 => 1,
            7 => 2,
            8 => 3,
            1 => 4,
            _ => return None,
        },
        // baker
        16 => match step {
            7 | 8 => 0,
            3 => 1,
            5 => 2,
            6 => 3,
            1 => 4,
            _ => return None,
        },
        // miller
        15 => match step {
            3 | 4 => 0,
            5 | 6 => 1,
            7 => 2,
            8 => 3,
            1 => 4,
            _ => return None,
        },
        // tanner
        21 => match step {
            2 | 3 | 9 => 0,
            5 | 6 => 1,
            7 => 2,
            8 => 3,
            1 => 4,
            _ => return None,
        },
        _ => return None,
    };
    Some(p)
}

/// What a worker of `unit` kind at `step` with `hand` and a target building of kind `target`
/// carries: (index into `HANDS`, amount). The hand is goods only at these steps: elsewhere it is
/// a flag or a count of something else.
pub fn carried(unit: i64, step: i64, hand: i64, target: i64) -> Option<(usize, i64)> {
    let h = hand.max(0);
    match (unit, step) {
        (3, 8) => Some((0, h)),
        // (An ox's hand is 1 with one block for its tether and with a full load for the store.)
        (8, _) if hand == 1 && target == 10 => Some((1, 1)),
        (32, 4) => Some((2, h)),
        (11, 10) => Some((3, h)),
        (12, 8) => Some((4, h)),
        (13, 7) => Some((5, h)),
        (14, 5) => Some((6, h)),
        (16, 6) => Some((7, h)),
        (17, 8) => Some((8, h)),
        (4, 7) | (18..=21, 8) => Some((9, h)),
        _ => None,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Chain {
    /// The arrival counter, -2000..=2000: 2000 a peasant comes with the next room, -2000 one leaves.
    pub arrival: i64,
    /// Gold in tenths built up this month: taxes to come in, bribes to go out.
    pub tax_accrued: i64,
    pub bribe_accrued: i64,
    /// The tax level in force, 0..=11 (3 until the first tax order).
    pub tax_level: i64,
    pub logs: i64,
    pub pieces: i64,
    pub blocks_piles: i64,
    pub blocks_walking: i64,
    pub blocks_tethers: i64,
    pub iron_mines: i64,
    pub hands: [i64; 10],
    /// Per `PROCESSING` entry: workers in each phase, and its buildings.
    pub phases: [[i64; 5]; 8],
    pub shops: [i64; 8],
    /// Per workshop kind of `hands::products` (12, 14, 13): its buildings, those whose job under
    /// way is the second product, those ordered to make the second next.
    pub products: [(i64, i64, i64); 3],
}

pub const WORKSHOPS: [i64; 3] = [12, 14, 13];

fn w16(a: u32) -> i64 {
    unsafe { (a as *const i16).read_unaligned() as i64 }
}

fn w32(a: u32) -> i64 {
    unsafe { (a as *const i32).read_unaligned() as i64 }
}

/// Read it all for `player`. Game thread.
pub fn read(l: &Layout, player: u32) -> Chain {
    let mut c = Chain::default();
    c.arrival = l.addr(player, ARRIVAL).map_or(0, |a| w32(a).clamp(0, 4000) - 2000);
    c.tax_accrued = l.addr(player, TAX_ACCRUED).map_or(0, |a| w32(a).max(0));
    c.bribe_accrued = l.addr(player, BRIBE_ACCRUED).map_or(0, |a| w32(a).max(0));
    let committed = l.addr(player, TAX_COMMITTED).map_or(0, w32);
    let report = l.addr(player, TAX_REPORT).map_or(0, w32);
    c.tax_level = if committed == 0 && report == 3 { 3 } else { committed.clamp(0, 11) };
    let last = w32(l.buildings).clamp(0, 10_000) as u32;
    let rec = |id: u32| l.buildings + id * l.building_stride;
    let kind_of = |id: i64| if id > 0 && id as u32 <= last { w16(rec(id as u32) + l.building.kind) } else { 0 };
    for id in 1..=last {
        let r = rec(id);
        if w16(r + l.building.owner) != player as i64 {
            continue;
        }
        let kind = w16(r + l.building.kind);
        match kind {
            3 => {
                c.logs += w32(r + LOGS).clamp(0, 3);
                c.pieces += w32(r + PIECES).clamp(0, 3);
            }
            20 => {
                let pile = w16(r + PILE_OF);
                if kind_of(pile) == 21 {
                    c.blocks_piles += w32(rec(pile as u32) + BLOCKS).clamp(0, 48);
                }
            }
            4 => c.blocks_tethers += w32(r + BLOCKS).clamp(0, 8),
            5 => c.iron_mines += w32(r + IRON).clamp(0, 8),
            _ => {}
        }
        if let Some(k) = PROCESSING.iter().position(|p| p.0 == kind) {
            c.shops[k] += 1;
        }
        if let Some(k) = WORKSHOPS.iter().position(|&w| w == kind) {
            let second = crate::hands::products(kind).get(1).copied().unwrap_or(0) as i64;
            c.products[k].0 += 1;
            c.products[k].1 += (w16(r + JOB) == second) as i64;
            c.products[k].2 += (w16(r + ORDERED) == second) as i64;
        }
    }
    for id in 1..l.unit_count {
        let u = l.units + id * l.unit_stride;
        if w16(u + l.unit.state) != 2 || w16(u + l.unit.owner) != player as i64 {
            continue;
        }
        let (kind, step, hand) = (w16(u + l.unit.kind), w16(u + STEP), w16(u + HAND));
        let target = kind_of(w16(u + TARGET));
        if kind == 3 && step == 5 {
            c.logs += 1; // (the log under the saw)
        }
        if kind == 8 && hand == 1 && target == 4 && step != 1 {
            c.blocks_walking += 1;
        }
        if let Some((g, n)) = carried(kind, step, hand, target) {
            c.hands[g] += n;
        }
        if let Some(k) = PROCESSING.iter().position(|p| p.1 == kind) {
            if let Some(p) = phase(kind, step) {
                c.phases[k][p] += 1;
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workers_phase_follows_its_kind_and_step() {
        // The fletcher's steps are one behind the other workshops' (v4_phase.md).
        assert_eq!((phase(4, 7), phase(18, 7), phase(18, 8)), (Some(3), Some(2), Some(3)));
        assert_eq!((phase(16, 7), phase(16, 3), phase(16, 6), phase(16, 2)), (Some(0), Some(1), Some(3), None));
        assert_eq!((phase(15, 6), phase(21, 9), phase(17, 1), phase(4, 8), phase(19, 9)), (Some(1), Some(0), Some(4), Some(4), Some(4)));
        // Not a processing worker, or a step that is none of the phases.
        assert_eq!((phase(3, 5), phase(4, 3), phase(18, 109), phase(15, 2)), (None, None, None, None));
    }

    #[test]
    fn a_hand_is_goods_only_at_its_step() {
        // A woodcutter's hand is wood at step 8 alone (a flag elsewhere).
        assert_eq!((carried(3, 8, 18, 10), carried(3, 4, 2, 0)), (Some((0, 18)), None));
        // An ox: a load for the store, not the single block for its tether.
        assert_eq!((carried(8, 3, 1, 10), carried(8, 101, 1, 4), carried(8, 3, 0, 10)), (Some((1, 1)), None, None));
        assert_eq!((carried(32, 4, 2, 10), carried(12, 8, 3, 10), carried(12, 5, 6, 0)), (Some((2, 2)), Some((4, 3)), None));
        assert_eq!((carried(4, 7, 2, 11), carried(19, 8, 1, 11), carried(21, 8, 2, 11), carried(19, 3, 1, 10)), (Some((9, 2)), Some((9, 1)), Some((9, 2)), None));
    }
}
