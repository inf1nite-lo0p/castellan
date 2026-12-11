//! `policy econ9 on`: the input list of econ9 (docs/econ9-plan.md, step 1; the audit it answers:
//! docs/input-audit.md). It is made from the list of every other switch: an input that was wrong,
//! a copy of another, or the same number at every decision by construction is left out or
//! replaced, some get a name that says what they are, and the corrected ones are appended last.
//! Off, both lists are as they were before this existed (econ8's weights and records still fit).
//!
//! Left out (`fate`): `ale_cover`, `ale_to_step` (never filled in: 0 and 1 always), `inns_dry`
//! (a share of the serving inns: 0 with every inn dry), `score:now`, `score:people` (people cut
//! off at 300), `starved:T` (set while the worker only fetches), `at_sites:GOOD` (mixed units),
//! `to_job_fill` (the wrong moment of the 200-tick cycle), `taxpop:N`, `ratpop:0`, `taxgold:3` (the
//! same at every decision; so are `ratmonths:0`, `short:T` of a type that costs nothing, and
//! `canmove:K` of a kind of move that is always possible), `time_left`, `norush_left` (= 1 -
//! `tick`), `walk:T` of a type with nothing to walk to, and `rate:T`,
//! `since_delivery:T`, `not_yet:T` of a type that brings nothing to a store (`delivers`).
//! Renamed: `phase:K` to `horizon:K`, `pending:GOOD` to `initial_pending:GOOD` (the start's
//! goods not yet in store), `walk:T` to `walk_gap:T` (tiles between footprints, not a walk).
//! Added (`ADDED`, then per type and per anchor): see `names`.

use super::core::{layout_anchors, queue, slog, walk_slot, Space, Town, AHEAD_CAP, ANCHORS, RATION_LEVELS, STAFF_AT, TAX_LEVELS};

enum Fate {
    Keep,
    Rename(String),
    Drop,
}

/// Whether a build type's workers bring goods to a store (the delivery inputs mean something for
/// it): the types `detail::walks` knows a way for, but the quarry's own (its oxen carry).
/// Goods at each stage of the raw-material chains, each in its own unit (`stages::Chain`).
const STAGES: [&str; 6] = ["logs_at_huts", "pieces_at_huts", "blocks_at_quarries", "blocks_to_tethers", "blocks_at_tethers", "iron_at_mines"];

pub fn delivers(ty: i32) -> bool {
    super::detail::delivers(ty)
}

fn fate(s: &Space, name: &str) -> Fate {
    if ["ale_cover", "ale_to_step", "inns_dry", "score:now", "score:people", "to_job_fill", "time_left", "norush_left", "ratpop:0", "taxgold:3", "ratmonths:0", "idle"].contains(&name) {
        return Fate::Drop;
    }
    // (A move of these kinds is always possible, `core::mask`: any level, side, reach, gap or
    // product but the one in force.)
    if ["canmove:tax", "canmove:rations", "canmove:gap", "canmove:make", "canmove:side", "canmove:reach"].contains(&name) {
        return Fate::Drop;
    }
    let Some((what, key)) = name.split_once(':') else { return Fate::Keep };
    match what {
        "starved" | "at_sites" | "taxpop" | "ahead" | "unfilled" => Fate::Drop,
        // (The cesspit and the dancing bear take no worker: mech/staff_pairs.py.)
        "asleep" | "staffed" | "lost" | "unstaffed" | "youngest" if NO_JOBS.contains(&key) => Fate::Drop,
        // (A type that costs nothing is never short of anything.)
        "short" if key.parse::<i32>().ok().and_then(|ty| s.types.iter().position(|t| t.0 == ty)).is_some_and(|i| s.costs.get(i).is_some_and(|c| c.iter().all(|&x| x <= 0))) => Fate::Drop,
        "rate" | "since_delivery" | "not_yet" if key.parse::<i32>().is_ok_and(|ty| !delivers(ty)) => Fate::Drop,
        "phase" => Fate::Rename(format!("horizon:{key}")),
        "pending" => Fate::Rename(format!("initial_pending:{key}")),
        // (A type with nothing to walk to in `detail::walks` read 0 at every decision.)
        "walk" if key.parse::<i32>().is_ok_and(|ty| !super::detail::walked(ty)) => Fate::Drop,
        "walk" if key.parse::<i32>().is_ok() => Fate::Rename(format!("walk_gap:{key}")),
        _ => Fate::Keep,
    }
}

/// The scalar inputs added, in order.
///
/// - `ale_cover`: the game's ale coverage, 0..=100 (/100); `ale_to_step`: points to the next
///   step of 25 (/25).
/// - `inns_all`, `inns_serving`, `inns_dry`: his inns; those the game counts as serving; those
///   with one drink or none (log, 20).
/// - `inn_drink_serving`: drink in his inns that are awake and staffed (log, 1600);
///   `inn_drink_least`: the least in one of those (log, 400; 0 with none).
/// - `score:now`: the score now, as the trainer reckons it: sqrt(wealth / 13,017 x people /
///   300), people not cut off.
const ADDED: [&str; 8] = ["ale_cover", "ale_to_step", "inns_all", "inns_serving", "inns_dry", "inn_drink_serving", "inn_drink_least", "score:now"];

/// Labour, in place of `idle`: his peasants at the campfire and free (the ones the next check
/// takes), those not there yet, those a check gave a job whose unit is still a peasant; and the
/// time to the next check (`STAFF_AT`), as a share of the 200 ticks between two; and the open
/// jobs the game leaves open (`Stuck`), which are not in `jobs_before` and `jobs_same`.
/// Types with no job (the cesspit, the dancing bear).
const NO_JOBS: [&str; 2] = ["301", "324"];

const LABOUR: [&str; 5] = ["peasants_ready", "peasants_coming", "peasants_taken", "to_staffing", "jobs_stuck"];

/// The types with jobs: `work_types` but those with none.
fn job_types(s: &Space) -> Vec<usize> {
    super::info::work_types(s).into_iter().filter(|&i| !NO_JOBS.contains(&s.types[i].0.to_string().as_str())).collect()
}

/// Types with a `walk_gap`: the legacy list's `walk:T`.
fn walk_types(legacy: &[String]) -> Vec<String> {
    legacy.iter().filter_map(|n| n.strip_prefix("walk:")).filter(|k| k.parse::<i32>().is_ok_and(super::detail::walked)).map(|k| k.to_string()).collect()
}

/// The list: `legacy` (every other switch's) with `fate` applied, then `ADDED` (`score:now`
/// with `wealth` only), `walk_none:T` per type with a `walk_gap` (his buildings of the type with
/// nothing to walk to: no tree, stone or store), and with `layout` per anchor `reach:A:stockpile`
/// and `reach:A:granary` (a way exists: `walk:A:...` is 1 both for none and for 200 steps).
pub fn names(s: &Space, legacy: Vec<String>) -> Vec<String> {
    let walks = walk_types(&legacy);
    let mut v: Vec<String> = legacy
        .into_iter()
        .filter_map(|n| match fate(s, &n) {
            Fate::Keep => Some(n),
            Fate::Rename(to) => Some(to),
            Fate::Drop => None,
        })
        .collect();
    v.extend(ADDED.iter().filter(|n| s.wealth || **n != "score:now").map(|n| n.to_string()));
    v.extend(walks.iter().map(|k| format!("walk_none:{k}")));
    v.extend(LABOUR.iter().map(|n| n.to_string()));
    let wt = job_types(s);
    v.extend(wt.iter().map(|&i| format!("cut_off:{}", s.types[i].0)));
    // (Step 4b: the worst building of a type beside the type's totals and averages.)
    v.extend(walks.iter().map(|k| format!("walk_gap_max:{k}")));
    v.extend(wt.iter().filter(|&&i| delivers(s.types[i].0)).map(|&i| format!("oldest_delivery:{}", s.types[i].0)));
    v.extend(wt.iter().map(|&i| format!("unstaffed_oldest:{}", s.types[i].0)));
    // (Steps 3 and 4: the arrival counter, goods at each stage, hands, phases, products.)
    v.push("arrival_counter".to_string());
    v.push("tax_accrued".to_string());
    v.push("bribe_accrued".to_string());
    v.push("tax_in_force".to_string());
    v.extend(STAGES.iter().map(|n| n.to_string()));
    v.extend(crate::stages::HANDS.iter().map(|g| format!("in_hands:{g}")));
    for &(kind, _, _) in &crate::stages::PROCESSING {
        if let Some(ty) = s.types.iter().find(|t| t.1 == kind) {
            v.extend(crate::stages::PHASES.iter().map(|p| format!("phase_{p}:{}", ty.0)));
        }
    }
    for &kind in &crate::stages::WORKSHOPS {
        if let Some(ty) = s.types.iter().find(|t| t.1 == kind) {
            v.push(format!("job_second:{}", ty.0));
            v.push(format!("ordered_second:{}", ty.0));
        }
    }
    v.extend(wt.iter().map(|&i| format!("jobs_before:{}", s.types[i].0)));
    v.extend(wt.iter().map(|&i| format!("jobs_same:{}", s.types[i].0)));
    if s.layout {
        for a in layout_anchors(s) {
            v.push(format!("reach:{}:stockpile", ANCHORS[a]));
            v.push(format!("reach:{}:granary", ANCHORS[a]));
        }
    }
    v
}

/// The score the trainer reckons (shctrain.rl.wealth_score / 100): people are not cut off.
pub fn score(gold: i64, goods: f64, people: i64) -> f32 {
    let w = (gold as f64 + goods).max(0.0) / 13017.0;
    (w * people.max(0) as f64 / 300.0).sqrt() as f32
}

/// The values, in `names`' order (`legacy_names` and `legacy`: every other switch's).
pub fn values(s: &Space, t: &Town, legacy_names: &[String], legacy: Vec<f32>) -> Vec<f32> {
    let mut v: Vec<f32> = legacy_names.iter().zip(legacy).filter(|(n, _)| !matches!(fate(s, n), Fate::Drop)).map(|(_, x)| x).collect();
    let m = &t.more;
    let to_step = [25, 50, 75, 100].iter().find(|&&x| m.ale_game < x).map_or(0, |&x| x - m.ale_game);
    v.push(m.ale_game.clamp(0, 100) as f32 / 100.0);
    v.push(to_step as f32 / 25.0);
    v.push(slog(m.inns_all, 20.0));
    v.push(slog(m.inns, 20.0));
    v.push(slog(m.inns_dry, 20.0));
    v.push(slog(m.drink_serving, 1600.0));
    v.push(slog(m.drink_least, 400.0));
    if s.wealth {
        v.push(score(t.gold, t.wealth_goods, t.people));
    }
    let types: Vec<i32> = walk_types(legacy_names).iter().filter_map(|k| k.parse().ok()).collect();
    for ty in types {
        let i = s.types.iter().position(|x| x.0 == ty);
        v.push(slog(i.and_then(|i| t.walk_none.get(i).copied()).unwrap_or(0), 20.0));
    }
    v.extend([m.ready, m.coming, m.taken].map(|n| slog(n, 60.0)));
    v.push((STAFF_AT - t.tick).rem_euclid(200) as f32 / 200.0);
    v.push(slog(m.stuck, AHEAD_CAP));
    v.extend(job_types(s).iter().map(|&i| slog(m.cut_off.get(i).copied().unwrap_or(0), 20.0)));
    for k in walk_types(legacy_names) {
        let i = k.parse::<i32>().ok().and_then(|ty| s.types.iter().position(|x| x.0 == ty));
        v.push(i.and_then(|i| t.walk_max.get(i).copied().flatten()).map_or(0.0, |w| (w as f32 / 100.0).min(1.0)));
    }
    let all = super::info::work_types(s);
    let works = |i: usize| all.iter().position(|&x| x == i).and_then(|j| m.works.get(j));
    v.extend(job_types(s).iter().filter(|&&i| delivers(s.types[i].0)).map(|&i| slog(works(i).map_or(0, |w| w.oldest), 24000.0).min(1.0)));
    v.extend(job_types(s).iter().map(|&i| slog(works(i).map_or(0, |w| w.short_longest), 24000.0).min(1.0)));
    let c = &m.chain;
    v.push(c.arrival as f32 / 2000.0);
    v.extend([c.tax_accrued, c.bribe_accrued].map(|x| slog(x / 10, 2000.0)));
    v.push(c.tax_level as f32 / 11.0);
    v.extend([(c.logs, 200.0), (c.pieces, 200.0), (c.blocks_piles, 400.0), (c.blocks_walking, 40.0), (c.blocks_tethers, 200.0), (c.iron_mines, 20.0)].map(|(n, cap)| slog(n, cap)));
    v.extend(c.hands.iter().map(|&n| slog(n, 600.0)));
    for (k, &(kind, _, each)) in crate::stages::PROCESSING.iter().enumerate() {
        if s.types.iter().any(|t| t.1 == kind) {
            let all = (c.shops[k] * each).max(1) as f32;
            v.extend(c.phases[k].iter().map(|&n| (n as f32 / all).min(1.0)));
        }
    }
    for (k, &kind) in crate::stages::WORKSHOPS.iter().enumerate() {
        if s.types.iter().any(|t| t.1 == kind) {
            let (n, job, ordered) = c.products[k];
            v.extend([job, ordered].map(|x| x as f32 / n.max(1) as f32));
        }
    }
    let kinds: Vec<i64> = job_types(s).iter().map(|&i| s.types[i].1).collect();
    let q = queue(&kinds, &t.open_jobs);
    v.extend(q.iter().map(|x| slog(x.0, AHEAD_CAP)));
    v.extend(q.iter().map(|x| slog(x.1, AHEAD_CAP)));
    if s.layout {
        for a in layout_anchors(s) {
            v.push((t.walk_pile[walk_slot(a)] >= 0) as u8 as f32);
            v.push((t.walk_granary[walk_slot(a)] >= 0) as u8 as f32);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::super::core::{obs_names, observe, Space, Town};
    use super::*;

    fn space(v9: bool) -> Space {
        Space {
            types: vec![(51, 3), (56, 20), (55, 4), (92, 22), (85, 16), (54, 2)],
            goods: vec![("wood".into(), 2), ("stone".into(), 4)],
            workers: vec![true, true, true, true, true, false],
            sizes: vec![3, 6, 2, 5, 4, 4],
            costs: vec![[5, 0, 0, 0, 0], [20, 0, 0, 0, 0], [5, 0, 0, 0, 0], [20, 0, 0, 0, 100], [10, 0, 0, 0, 100], [0; 5]],
            layout: true,
            wealth: true,
            info: true,
            v9,
            ..Space::default()
        }
    }

    #[test]
    fn the_list_drops_renames_and_adds() {
        let (old, new) = (obs_names(&space(false)), obs_names(&space(true)));
        for gone in ["score:people", "to_job_fill", "time_left", "norush_left", "ratpop:0", "taxgold:3", "taxpop:0", "taxpop:11", "at_sites:wood", "phase:0", "pending:wood", "walk:51"] {
            assert!(old.iter().any(|n| n == gone), "{gone} was in the old list");
            assert!(!new.iter().any(|n| n == gone), "{gone} is not in the new list");
        }
        assert!(old.iter().any(|n| n.starts_with("starved:")) && !new.iter().any(|n| n.starts_with("starved:")));
        for here in ["horizon:0", "horizon:9", "initial_pending:wood", "walk_gap:51", "walk_none:51", "ale_cover", "inns_all", "inns_serving", "inns_dry", "inn_drink_least", "score:now", "reach:keep:stockpile", "reach:keep:granary", "ratpop:1", "taxgold:0", "walk:keep:stockpile", "inn_drink", "tick"] {
            assert_eq!(new.iter().filter(|n| *n == here).count(), 1, "{here} once in the new list");
        }
        // The delivery inputs: kept for a type that brings goods (woodcutter 51, ox tether 55,
        // tanner 85), left out for the quarry (56) and the inn (92).
        for (ty, kept) in [(51, true), (55, true), (85, true), (56, false), (92, false)] {
            for what in ["rate", "since_delivery", "not_yet"] {
                assert_eq!(new.iter().any(|n| *n == format!("{what}:{ty}")), kept, "{what}:{ty}");
                assert!(old.iter().any(|n| *n == format!("{what}:{ty}")));
            }
        }
        // The same number at every decision by construction: a free type is never short, and
        // a tax move is always possible.
        for gone in ["short:54", "canmove:tax", "canmove:rations", "ratmonths:0"] {
            assert!(old.iter().any(|n| n == gone) && !new.iter().any(|n| n == gone), "{gone}");
        }
        assert!(new.iter().any(|n| n == "short:51") && new.iter().any(|n| n == "canmove:build") && new.iter().any(|n| n == "ratmonths:1"));
        // A type with nothing to walk to (the quarry, 56) has no walk inputs at all.
        assert!(old.iter().any(|n| n == "walk:56") && !new.iter().any(|n| n == "walk_gap:56" || n == "walk_none:56" || n == "walk:56"));
        // No name twice.
        let mut seen = std::collections::HashSet::new();
        assert!(new.iter().all(|n| seen.insert(n.clone())));
    }

    #[test]
    fn the_values_follow_the_names() {
        let (off, on) = (space(false), space(true));
        let mut t = Town { tick: 6000, gold: 5000, people: 400, wealth_goods: 8017.0, stock: vec![50, 7], ..Town::default() };
        t.more.until = 24000;
        t.more.ale_game = 60;
        (t.more.inns_all, t.more.inns, t.more.inns_dry, t.more.drink_serving, t.more.drink_least) = (3, 2, 1, 90, 30);
        t.walk_none = vec![2, 0, 0, 0, 0, 0];
        t.walk_pile = [-1; super::super::core::PLACE_ANCHORS + 1];
        t.walk_pile[0] = 250;
        t.walk_granary = [40; super::super::core::PLACE_ANCHORS + 1];
        let (old_n, new_n) = (obs_names(&off), obs_names(&on));
        let (old_v, new_v) = (observe(&off, &t), observe(&on, &t));
        assert_eq!((old_v.len(), new_v.len()), (old_n.len(), new_n.len()));
        let at = |n: &str| new_v[new_n.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n}"))];
        let was = |n: &str| old_v[old_n.iter().position(|x| x == n).unwrap()];
        // A kept input keeps its value; a renamed one too.
        for n in ["tick", "gold", "stock:wood", "wealth:goods", "inn_drink", "ratpop:1", "walk:keep:stockpile"] {
            assert_eq!(at(n), was(n), "{n}");
        }
        assert_eq!(at("horizon:2"), was("phase:2"));
        assert_eq!((at("horizon:2"), at("horizon:3")), (1.0, 0.0));
        assert_eq!(at("initial_pending:wood"), was("pending:wood"));
        // Ale: 60 covered, 15 to the step at 75. The old ones said 0 and 1 whatever the town.
        assert_eq!((at("ale_cover"), at("ale_to_step")), (0.6, 0.6));
        assert_eq!((was("ale_cover"), was("ale_to_step")), (0.0, 1.0));
        assert_eq!((at("inns_all"), at("inns_serving"), at("inns_dry")), (slog(3, 20.0), slog(2, 20.0), slog(1, 20.0)));
        assert_eq!((at("inn_drink_serving"), at("inn_drink_least")), (slog(90, 1600.0), slog(30, 400.0)));
        // The score: 13,017 of wealth and 400 people is sqrt(400/300); the old one stopped at 1.
        assert!((at("score:now") - (400f32 / 300.0).sqrt()).abs() < 1e-6);
        assert_eq!(was("score:now"), 1.0);
        assert_eq!((at("walk_none:51"), at("walk_none:55")), (slog(2, 20.0), 0.0));
        // Labour: the three counts, the time to the next check (tick 6000: 96 of 200 away), and
        // the open jobs before a new woodcutter's (kind 3: none), a tanner's (kind 16: the
        // woodcutter's 2 and the ox tether's 1) and in its own kind.
        (t.more.ready, t.more.coming, t.more.taken) = (5, 3, 1);
        t.open_jobs = vec![(3, 2), (4, 1), (16, 4)];
        let new_v = observe(&on, &t);
        let at = |n: &str| new_v[new_n.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n}"))];
        assert_eq!((at("peasants_ready"), at("peasants_coming"), at("peasants_taken")), (slog(5, 60.0), slog(3, 60.0), slog(1, 60.0)));
        assert_eq!(at("to_staffing"), 96.0 / 200.0);
        assert_eq!((at("jobs_before:51"), at("jobs_same:51")), (0.0, slog(2, AHEAD_CAP)));
        assert_eq!((at("jobs_before:85"), at("jobs_same:85")), (slog(3, AHEAD_CAP), slog(4, AHEAD_CAP)));
        assert!(!new_n.iter().any(|n| n == "idle") && old_n.iter().any(|n| n == "idle"));
        // Cut-off buildings per type, and the fourth delete rule: with econ9 only.
        t.more.cut_off = vec![0, 2, 0, 0, 0, 0];
        let new_v = observe(&on, &t);
        let at = |n: &str| new_v[new_n.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n}"))];
        assert_eq!((at("cut_off:51"), at("cut_off:56")), (0.0, slog(2, 20.0)));
        let dels = |s: &Space| super::super::core::hands_acts(s).iter().filter(|a| matches!(a, super::super::core::Act::Delete { .. })).count();
        let (h_off, h_on) = (Space { hands: true, ..space(false) }, Space { hands: true, ..space(true) });
        assert_eq!((dels(&h_off), dels(&h_on)), (6 * 3, 6 * 4));
        // A job a check left open with peasants still free is stuck until its building is
        // staffed; one opened after the last look before the check is not judged yet.
        let mut st = super::super::core::Stuck::default();
        st.note(50, 0, &[(7, 1), (8, 3)]);
        st.note(100, 2, &[(7, 1), (8, 1), (9, 1)]);
        assert_eq!((st.of(7), st.of(8), st.of(9)), (1, 1, 0));
        st.note(150, 5, &[(8, 1), (9, 1)]);
        assert_eq!((st.of(7), st.of(8), st.of(9)), (0, 1, 0));
        st.note(300, 0, &[(8, 1), (9, 1)]);
        assert_eq!((st.of(8), st.of(9)), (1, 0));
        // No way to the stockpile from the keep... but 250 steps is a way; none from the pile.
        assert_eq!((at("walk:keep:stockpile"), at("reach:keep:stockpile")), (1.0, 1.0));
        assert_eq!((at("walk:stockpile:stockpile"), at("reach:stockpile:stockpile")), (1.0, 0.0));
        assert_eq!(at("reach:keep:granary"), 1.0);
    }

    #[test]
    fn off_changes_nothing() {
        let s = space(false);
        assert!(!obs_names(&s).iter().any(|n| n.starts_with("horizon:") || n.starts_with("walk_none:") || n == "inns_all"));
        let _ = (TAX_LEVELS, RATION_LEVELS);
    }
}
