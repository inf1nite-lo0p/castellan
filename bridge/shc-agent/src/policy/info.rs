//! `policy info on`, the second part: what a player sees of his stores, his workplaces, his
//! people, the calendar and the ground near each anchor, and what he can do now (the audits of
//! 2026-12-10: runs/research/inputs-audit-*.md). With info on the older inputs that carry nothing
//! (constant by construction, or exact copies of another) are left out (`keep_legacy`).
//!
//! Every name, its scale and where it is read from: `names` and `values` (the help of `policy
//! info` sums them up). Logs are `slog`: ln(1 + |x|) / ln(1 + cap) with the sign.

use super::core::{act_kind, move_kinds, slog, store_of, Act, Space, Store, Town, ANCHORS, PLACE_ANCHORS};

/// Popularity bands of the arrival counter (population.md §3, measured, 164/164 events): the
/// lowest points of each band, and the counter's change a tick in it.
const BANDS: [(i64, f32); 17] = [
    (0, -4.0), (5, -3.0), (10, -2.5), (15, -2.0), (20, -1.5), (30, -1.0), (40, -0.5), (50, 5.0), (55, 6.0), (60, 7.0),
    (65, 8.0), (70, 10.0), (75, 12.0), (80, 14.0), (85, 16.0), (90, 18.0), (95, 20.0),
];

/// Kinds with a crop on the map (building.rs): wheat 30 (ripe from about 12), hops 31 (15).
pub const CROPS: [(i64, f32); 2] = [(30, 12.0), (31, 15.0)];

/// Buildings that work an input (work_states.md §3): (kind, the good id of their input slot, the
/// amount one job needs). The mill (34) and the bakery (17) have no slot. Only these get `working`
/// and `starved` (the game's working flag means nothing for the others).
pub const PROCESSING: [(i64, Option<u32>, i64); 8] =
    [(34, None, 1), (17, None, 1), (18, Some(3), 1), (16, Some(5), 1), (14, Some(2), 1), (13, Some(6), 1), (15, Some(6), 1), (12, Some(2), 2)];

/// The work types that work an input (`PROCESSING`), as indices into `work_types`.
fn processing(s: &Space) -> Vec<usize> {
    work_types(s).iter().enumerate().filter(|(_, &i)| PROCESSING.iter().any(|p| p.0 == s.types[i].1)).map(|(j, _)| j).collect()
}

/// Per-type figures of the player's buildings that take workers (by `work_types`).
#[derive(Clone, Debug, Default)]
pub struct Works {
    pub n: i64,
    pub working: i64,
    pub starved: i64,
    /// Goods delivered so far this game and the summed ages (ticks since first seen) of the type's
    /// buildings.
    pub delivered: i64,
    pub age: i64,
    /// Ticks since the type's last delivery (None: none yet), buildings that never delivered, the
    /// age of the newest.
    pub since: Option<i64>,
    pub never: i64,
    pub youngest: i64,
    /// Among its staffed, awake buildings: the longest time since a delivery (a building that
    /// has not delivered: since it was last given a worker). Among its awake buildings short of
    /// staff: the longest any has been short. 0: no such building.
    pub oldest: i64,
    pub short_longest: i64,
}

/// What `read` puts in `Town::more`.
#[derive(Clone, Debug, Default)]
pub struct More {
    /// Per good of `Space::goods`: room left on the piles holding it (stockpile goods), goods
    /// thrown away at full piles over the window, goods still to come (the start's), goods lying
    /// at his buildings (inputs, outputs, a quarry's pile).
    pub store_room: Vec<i64>,
    pub dropped: Vec<i64>,
    pub pending: Vec<i64>,
    pub at_sites: Vec<i64>,
    pub piles_empty: i64,
    pub granary_room: i64,
    pub armory_room: i64,
    pub works: Vec<Works>,
    /// Wheat and hops (`CROPS`): the mean crop stage over the farms / ripe, the share growing
    /// (phase 2).
    pub crops: [(f32, f32); 2],
    pub housing: i64,
    pub jobs: i64,
    pub until: i64,
    pub religion: i64,
    pub ale: i64,
    pub inns: i64,
    pub inns_dry: i64,
    pub drink: i64,
    /// The game's ale coverage, 0..=100 (`ale` above was never filled in: econ8's `ale_cover`
    /// stays as it was).
    pub ale_game: i64,
    /// His inns in all; the drink in those awake and staffed, and the least in one of them (0
    /// with none).
    pub inns_all: i64,
    /// His peasants (`people::peasants`): at the campfire and free, not there yet, given a job.
    pub ready: i64,
    pub coming: i64,
    pub taken: i64,
    /// Open jobs the game leaves open (`core::Stuck`).
    pub stuck: i64,
    /// Goods on their way, workers' phases, the arrival counter (`stages::read`; econ9).
    pub chain: crate::stages::Chain,
    /// Per type: his buildings of its kind that are cut off (`hands::cut_off`).
    pub cut_off: Vec<i64>,
    pub drink_serving: i64,
    pub drink_least: i64,
    pub good_things: i64,
    pub bad_things: i64,
    pub animals: i64,
    pub norush_left: i64,
    pub jobs_asleep: i64,
    pub idle_longest: i64,
    pub own10: [i64; PLACE_ANCHORS],
    /// Per type: a build of it is allowed now at some anchor (the final mask); wood, stone, iron,
    /// pitch, gold held (for `short`). Per move kind (`move_kinds`): any move of it allowed.
    pub can_type: Vec<bool>,
    pub can_kind: Vec<bool>,
    pub have: [i64; 5],
    /// Per anchor with a point: the side of the largest free square within the search's reach.
    pub room: [i64; PLACE_ANCHORS],
}

/// The types the per-type workplace inputs are for: those that take workers (`Space::workers`;
/// all when it is not known), the first of each building kind (types of one kind share every
/// count).
pub fn work_types(s: &Space) -> Vec<usize> {
    (0..s.types.len()).filter(|&i| s.workers.get(i).copied().unwrap_or(true) && !twin(s, i)).collect()
}

/// A type whose kind an earlier type of the list makes too.
pub fn twin(s: &Space, i: usize) -> bool {
    (0..i).any(|j| s.types[j].1 == s.types[i].1)
}

/// The footprint sizes `fit` is given for: the distinct sizes of the space's types, at most 4
/// (spread over the range when there are more).
pub fn fit_sizes(s: &Space) -> Vec<i32> {
    let mut v: Vec<i32> = s.sizes.clone();
    v.sort_unstable();
    v.dedup();
    if v.len() > 4 {
        let n = v.len() - 1;
        v = (0..4).map(|i| v[(i * n + 1) / 3]).collect();
        v.dedup();
    }
    v
}

fn stock_goods(s: &Space) -> Vec<usize> {
    (0..s.goods.len()).filter(|&g| matches!(store_of(s.goods[g].1), Store::Stockpile)).collect()
}

/// Whether an input of the lists before `info` stays when info is on. Left out: the market
/// prices (fixed in 1.1, trade.md); per-type inputs of types that take no workers (always 0) and of
/// a type whose kind an earlier type has (the same numbers); `need` and `need_log` (= built x the
/// kind's workers), `built` (= `built_log`'s count, linear); `has_granary` (= `anchor:granary`),
/// `has_market` (= `built_log` of the market > 0), `work_speed` (= 100 - 10 x fear, addresses.rs);
/// and the ones replaced by better forms here: `food_months` and `food_months_log` (`food_left`),
/// `beds` (`headroom`), `idle_longest` (`idle_longest_log`), `waiting:T` (`working`, `starved`),
/// `delivered:T` (`rate`, `since_delivery`), `own10:ANCHOR` (`own10_log`).
pub fn keep_legacy(s: &Space, name: &str) -> bool {
    if ["has_granary", "has_market", "work_speed", "food_months", "food_months_log", "beds", "idle_longest"].contains(&name) {
        return false;
    }
    let Some((what, key)) = name.split_once(':') else { return true };
    if what == "buy" || what == "sell" {
        return false;
    }
    if what == "own10" && ANCHORS[..PLACE_ANCHORS].contains(&key) {
        return false;
    }
    let Ok(ty) = key.parse::<i32>() else { return true };
    let Some(i) = s.types.iter().position(|t| t.0 == ty) else { return true };
    let workless = !s.workers.get(i).copied().unwrap_or(true);
    match what {
        "need" | "need_log" | "built" | "waiting" | "delivered" => false,
        "staffed" | "walking" | "lost" | "unstaffed" | "walk" if workless => false,
        "asleep" if workless => false,
        "asleep" | "staffed" | "walking" | "lost" | "unstaffed" | "built_log" if twin(s, i) => false,
        _ => true,
    }
}

/// The names this part adds, in order (after `core::info_names`).
pub fn names(s: &Space) -> Vec<String> {
    let mut v = Vec::new();
    for g in stock_goods(s) {
        v.push(format!("store_room:{}", s.goods[g].0));
    }
    v.extend(["piles_empty", "granary_room", "armory_room"].iter().map(|n| n.to_string()));
    for what in ["dropped", "pending", "at_sites", "sell_lot"] {
        v.extend(s.goods.iter().map(|g| format!("{what}:{}", g.0)));
    }
    let wt = work_types(s);
    let pr = processing(s);
    for what in ["working", "starved"] {
        v.extend(pr.iter().map(|&j| format!("{what}:{}", s.types[wt[j]].0)));
    }
    for what in ["rate", "since_delivery", "not_yet", "youngest"] {
        v.extend(wt.iter().map(|&i| format!("{what}:{}", s.types[i].0)));
    }
    for &(kind, _) in &CROPS {
        if let Some(i) = s.types.iter().position(|t| t.1 == kind) {
            v.push(format!("crop:{}", s.types[i].0));
            v.push(format!("growing:{}", s.types[i].0));
        }
    }
    v.extend(
        [
            "arrive_room", "room_by_jobs", "arrive_rate", "pop_to_band", "to_tax_day", "to_pop_step", "to_job_fill", "time_left",
        ]
        .iter()
        .map(|n| n.to_string()),
    );
    v.extend((0..10).map(|k| format!("phase:{k}")));
    v.extend(
        [
            "religion_cover", "religion_to_step", "ale_cover", "ale_to_step", "inns_dry", "inn_drink", "fear_good", "fear_bad", "fear_div",
            "animals", "food_kinds", "norush_left", "pop_raw", "gold_lin", "food_left", "jobs_asleep", "headroom", "idle_longest_log",
        ]
        .iter()
        .map(|n| n.to_string()),
    );
    v.extend(ANCHORS[..PLACE_ANCHORS].iter().map(|a| format!("own10_log:{a}")));
    v.extend(s.types.iter().map(|t| format!("can:{}", t.0)));
    v.extend(s.types.iter().map(|t| format!("short:{}", t.0)));
    v.extend(super::core::info_kinds(s).iter().map(|k| format!("canmove:{k}")));
    let sizes = fit_sizes(s);
    for a in &ANCHORS[..PLACE_ANCHORS] {
        v.push(format!("room:{a}"));
        v.extend(sizes.iter().map(|z| format!("fit:{a}:{z}")));
    }
    v
}

/// The coverage step a value is under, and the points to the next one (0 at the top).
fn to_step(v: i64, steps: &[i64]) -> i64 {
    steps.iter().find(|&&t| v < t).map_or(0, |&t| t - v)
}

/// The values, in `names`' order.
pub fn values(s: &Space, t: &Town) -> Vec<f32> {
    let m = &t.more;
    let mut v = Vec::new();
    let at = |x: &Vec<i64>, g: usize| x.get(g).copied().unwrap_or(0);
    for g in stock_goods(s) {
        v.push(slog(at(&m.store_room, g), 500.0));
    }
    v.push(slog(m.piles_empty, 32.0));
    v.push(slog(m.granary_room, 1000.0));
    v.push(slog(m.armory_room, 500.0));
    for g in 0..s.goods.len() {
        v.push(slog(at(&m.dropped, g), 200.0));
    }
    for g in 0..s.goods.len() {
        v.push(slog(at(&m.pending, g), 500.0));
    }
    for g in 0..s.goods.len() {
        v.push(slog(at(&m.at_sites, g), 200.0));
    }
    for g in 0..s.goods.len() {
        // What one sell click sells now (trade.md): all under 5, else 5, 10, 20 or 50 from 5, 50,
        // 100, 200 held.
        let held = t.stock.get(g).copied().unwrap_or(0).max(0);
        let lot = match held {
            0..=4 => held,
            5..=49 => 5,
            50..=99 => 10,
            100..=199 => 20,
            _ => 50,
        };
        v.push(slog(lot, 50.0));
    }
    let wt = work_types(s);
    let w = |j: usize| m.works.get(j).cloned().unwrap_or_default();
    let share = |a: i64, b: i64| if b > 0 { a as f32 / b as f32 } else { 0.0 };
    let pr = processing(s);
    v.extend(pr.iter().map(|&j| share(w(j).working, w(j).n)));
    v.extend(pr.iter().map(|&j| share(w(j).starved, w(j).n)));
    // Goods delivered a building per 10,000 ticks of its age.
    v.extend((0..wt.len()).map(|j| {
        let x = w(j);
        if x.age > 0 {
            ((x.delivered as f64 * 10000.0 / x.age as f64).ln_1p() / 500f64.ln_1p()) as f32
        } else {
            0.0
        }
    }));
    v.extend((0..wt.len()).map(|j| w(j).since.map_or(1.0, |d| slog(d, 24000.0).min(1.0))));
    v.extend((0..wt.len()).map(|j| slog(w(j).never, 20.0)));
    v.extend((0..wt.len()).map(|j| if w(j).n > 0 { slog(w(j).youngest, 24000.0) } else { 1.0 }));
    for (k, &(kind, _)) in CROPS.iter().enumerate() {
        if s.types.iter().any(|t| t.1 == kind) {
            v.push(m.crops[k].0);
            v.push(m.crops[k].1);
        }
    }
    // Arrivals: room = min(housing, jobs + 24) - people (population.md §3).
    let room = m.housing.min(m.jobs + 24) - t.people;
    v.push(slog(room, 100.0));
    v.push((m.jobs + 24 < m.housing) as u8 as f32);
    let pts = (t.pop_exact / 100).clamp(0, 100);
    let band = BANDS.iter().rposition(|b| pts >= b.0).unwrap_or(0);
    v.push(BANDS[band].1 / 20.0);
    v.push(BANDS.get(band + 1).map_or(0.0, |b| (b.0 - pts) as f32 / 10.0));
    let tick = t.tick.max(0);
    v.push((800 - tick % 800) as f32 / 800.0);
    v.push((200 - tick % 200) as f32 / 200.0);
    v.push(((130 - tick % 200).rem_euclid(200)) as f32 / 200.0);
    let until = m.until.max(1);
    v.push(((until - tick).max(0) as f32 / until as f32).min(1.0));
    let bin = ((tick * 10 / until) as usize).min(9);
    v.extend((0..10).map(|k| (k == bin) as u8 as f32));
    v.push(m.religion as f32 / 100.0);
    v.push(to_step(m.religion, &[25, 50, 75, 95]) as f32 / 25.0);
    v.push(m.ale as f32 / 100.0);
    v.push(to_step(m.ale, &[25, 50, 75, 100]) as f32 / 25.0);
    v.push(share(m.inns_dry, m.inns));
    v.push(slog(m.drink, 1600.0));
    v.push(slog(m.good_things, 50.0));
    v.push(slog(m.bad_things, 50.0));
    v.push((t.info_people / 16 + 1) as f32 / 20.0);
    v.push(slog(m.animals, 50.0));
    v.push(t.food_kinds as f32 / 4.0);
    v.push(m.norush_left.max(0) as f32 / 24000.0);
    v.push(((t.pop_exact as f64 / 100.0 + t.pop_total as f64) / 100.0) as f32);
    v.push(t.gold as f32 / 20000.0);
    // Months his food lasts at the rations in force (none counted as normal); 0 with none.
    let p = t.info_people.max(0);
    v.push(if t.food <= 0 {
        0.0
    } else if p == 0 {
        1.0
    } else {
        let r = if t.rations > 0 { t.rations } else { 2 } as f64;
        ((t.food as f64 / (0.08 * r * p as f64)).ln_1p() / 120f64.ln_1p()) as f32
    });
    v.push(slog(m.jobs_asleep, 300.0));
    v.push(slog(m.housing - t.people, 300.0));
    v.push(slog(m.idle_longest, 24000.0));
    v.extend(m.own10.iter().map(|&c| slog(c, 200.0)));
    v.extend((0..s.types.len()).map(|i| m.can_type.get(i).copied().unwrap_or(false) as u8 as f32));
    v.extend((0..s.types.len()).map(|i| {
        let cost = s.costs.get(i).copied().unwrap_or_default();
        cost.iter().zip(m.have.iter()).filter(|(c, _)| **c > 0).map(|(&c, &h)| (c - h.max(0)).max(0) as f32 / c as f32).fold(0.0, f32::max)
    }));
    // (`can_kind` is over every kind of the list; info's are its first ones.)
    v.extend((0..super::core::info_kinds(s).len()).map(|k| m.can_kind.get(k).copied().unwrap_or(false) as u8 as f32));
    let sizes = fit_sizes(s);
    for a in 0..PLACE_ANCHORS {
        v.push(slog(m.room[a], 20.0));
        v.extend(sizes.iter().map(|&z| (m.room[a] >= z as i64) as u8 as f32));
    }
    v
}

/// What the final mask allows, per type and per move kind (`More::can_type`, `can_kind`).
pub fn note_mask(s: &Space, acts: &[Act], mask: &[bool], t: &mut Town) {
    let kinds = move_kinds(s);
    let mut ty = vec![false; s.types.len()];
    let mut kd = vec![false; kinds.len()];
    for (a, &ok) in acts.iter().zip(mask) {
        if !ok {
            continue;
        }
        if let Act::Build { t: i, .. } = *a {
            ty[i] = true;
        }
        if let Some(k) = kinds.iter().position(|&k| k == act_kind(*a)) {
            kd[k] = true;
        }
    }
    (t.more.can_type, t.more.can_kind) = (ty, kd);
}

/// The largest free square: a free tile is on the map, walkable and without a building
/// (`free`). Per anchor point clamped into home: the largest side among squares whose
/// bottom-right tile is within `reach` of it, inside the home box. One pass over home.
/// The side of the largest free square ending at each tile of the home box (`rooms`).
pub struct Squares {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    dp: Vec<i32>,
}

pub fn squares(home: (i32, i32), r_home: i32, free: impl Fn(i32, i32) -> bool) -> Squares {
    let (x0, y0) = ((home.0 - r_home).max(0), (home.1 - r_home).max(0));
    let (x1, y1) = ((home.0 + r_home).min(399), (home.1 + r_home).min(399));
    let (w, h) = ((x1 - x0 + 1).max(0) as usize, (y1 - y0 + 1).max(0) as usize);
    let mut dp = vec![0i32; w * h];
    for j in 0..h {
        for i in 0..w {
            if free(x0 + i as i32, y0 + j as i32) {
                let up = if j > 0 { dp[(j - 1) * w + i] } else { 0 };
                let left = if i > 0 { dp[j * w + i - 1] } else { 0 };
                let diag = if i > 0 && j > 0 { dp[(j - 1) * w + i - 1] } else { 0 };
                dp[j * w + i] = 1 + up.min(left).min(diag);
            }
        }
    }
    Squares { x0, y0, x1, y1, dp }
}

pub fn rooms(sq: &Squares, reach: i32, points: &[Option<(i32, i32)>]) -> Vec<i64> {
    let Squares { x0, y0, x1, y1, ref dp } = *sq;
    let w = (x1 - x0 + 1).max(0) as usize;
    points
        .iter()
        .map(|p| {
            let Some((px, py)) = *p else { return 0 };
            let (cx, cy) = (px.clamp(x0, x1), py.clamp(y0, y1));
            let mut best = 0;
            for y in (cy - reach).max(y0)..=(cy + reach).min(y1) {
                for x in (cx - reach).max(x0)..=(cx + reach).min(x1) {
                    best = best.max(dp[(y - y0) as usize * w + (x - x0) as usize]);
                }
            }
            best as i64
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::core::{actions, mask, obs_names, observe};

    /// Three types: hovel (no workers), a fletcher (works an input), and a second type of its kind;
    /// two goods: wood (stockpile) and bread (granary).
    fn small() -> Space {
        Space {
            types: vec![(54, 1), (51, 12), (99, 12)],
            goods: vec![("wood".into(), 2), ("bread".into(), 10)],
            sleep: vec![12],
            info: true,
            workers: vec![false, true, true],
            sizes: vec![4, 3, 3],
            costs: vec![[6, 0, 0, 0, 0], [3, 0, 0, 0, 0], [0, 0, 0, 0, 100]],
            ..Space::default()
        }
    }

    #[test]
    fn info_leaves_out_what_is_constant_or_a_copy_and_keeps_the_rest() {
        let s = small();
        let keep = |n: &str| keep_legacy(&s, n);
        // Prices, copies, replaced scales.
        for n in ["buy:wood", "sell:bread", "has_granary", "has_market", "work_speed", "food_months", "food_months_log", "beds", "idle_longest", "own10:keep"] {
            assert!(!keep(n), "{n}");
        }
        // need, need_log, built (linear), waiting, delivered: for every type.
        for n in ["need:51", "need_log:51", "built:51", "waiting:51", "delivered:51"] {
            assert!(!keep(n), "{n}");
        }
        // A type without workers loses its worker inputs, keeps its count.
        assert!(!keep("staffed:54") && !keep("lost:54") && !keep("asleep:54") && keep("built_log:54"));
        // The twin (99, kind 3 like 51) loses the kind's counts, keeps its own walk.
        assert!(!keep("built_log:99") && !keep("staffed:99") && keep("walk:99") && keep("staffed:51") && keep("built_log:51"));
        // Everything else stays: the map's anchors, own10 of high, layout's walk inputs.
        for n in ["anchor:keep", "dist:stone", "own10:high", "walk:keep:stockpile", "gold", "popularity", "stock:wood"] {
            assert!(keep(n), "{n}");
        }
        // The names and values line up, and no name repeats.
        let names = obs_names(&s);
        assert_eq!(observe(&s, &Town::default()).len(), names.len());
        let mut seen = std::collections::BTreeSet::new();
        assert!(names.iter().all(|n| seen.insert(n.clone())));
        assert_eq!(work_types(&s), [1]);
        assert_eq!(fit_sizes(&s), [3, 4]);
    }

    #[test]
    fn info_values_read_back() {
        let s = small();
        let names = obs_names(&s);
        let acts = actions(&s);
        let mut t = Town { people: 40, tick: 2450, stock: vec![120, 3], gold: 50, rations: 0, info_people: 40, food: 0, pop_exact: 7300, pop_total: -3, ..Town::default() };
        t.more = More {
            store_room: vec![500, 0],
            housing: 50,
            jobs: 10,
            until: 24000,
            religion: 60,
            ale: 100,
            inns: 2,
            inns_dry: 1,
            have: [2, 0, 0, 0, 50],
            works: vec![Works { n: 2, working: 1, starved: 1, delivered: 36, age: 20000, since: None, never: 1, youngest: 0, ..Default::default() }],
            room: [5, 0, 0, 0, 0, 0, 3],
            ..More::default()
        };
        let mut m = vec![false; acts.len()];
        m[acts.iter().position(|&a| a == Act::Build { t: 1, anchor: 0 }).unwrap()] = true;
        m[acts.iter().position(|&a| a == Act::Tax(5)).unwrap()] = true;
        note_mask(&s, &acts, &m, &mut t);
        let o = observe(&s, &t);
        let at = |n: &str| o[names.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n}"))];
        assert_eq!(at("store_room:wood"), 1.0);
        assert!(!names.contains(&"store_room:bread".to_string()));
        assert_eq!((at("sell_lot:wood"), at("sell_lot:bread")), (slog(20, 50.0), slog(3, 50.0)));
        assert_eq!((at("working:51"), at("starved:51"), at("not_yet:51"), at("since_delivery:51")), (0.5, 0.5, slog(1, 20.0), 1.0));
        assert!(!names.contains(&"working:99".to_string()) && !names.contains(&"working:54".to_string()));
        // Room: min(50, 10 + 24) - 40 = -6; the jobs limit binds.
        assert_eq!((at("arrive_room"), at("room_by_jobs")), (slog(-6, 100.0), 1.0));
        // Popularity 73: band 70-74 (+10 a tick), 2 points to 75.
        assert_eq!((at("arrive_rate"), at("pop_to_band")), (0.5, 0.2));
        // Tick 2450: 750 to the tax day (3200), 150 to the step, 80 to the job hand-out at 2530.
        assert_eq!((at("to_tax_day"), at("to_pop_step"), at("to_job_fill")), (750.0 / 800.0, 0.75, 0.4));
        assert_eq!((at("phase:1"), at("phase:0")), (1.0, 0.0));
        assert_eq!((at("religion_cover"), at("religion_to_step"), at("ale_to_step"), at("inns_dry")), (0.6, 0.6, 0.0, 0.5));
        assert_eq!((at("pop_raw"), at("gold_lin"), at("food_left")), (0.7, 50.0 / 20000.0, 0.0));
        assert_eq!((at("headroom"), at("can:51"), at("can:54"), at("canmove:build"), at("canmove:tax"), at("canmove:sleep")), (slog(10, 300.0), 1.0, 0.0, 1.0, 1.0, 0.0));
        // Short: hovel needs 6 wood, has 2: 4/6 missing; the gold type needs 100, has 50.
        assert!((at("short:54") - 4.0 / 6.0).abs() < 1e-6);
        // The woodcutter needs 3 wood, has 2: 1/3 missing.
        assert!((at("short:51") - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(at("short:99"), 0.5);
        assert_eq!((at("room:keep"), at("fit:keep:3"), at("fit:keep:4"), at("fit:last:4"), at("fit:last:3")), (slog(5, 20.0), 1.0, 1.0, 0.0, 1.0));
        let _ = mask(&acts, &t);
    }

    #[test]
    fn the_largest_free_square_is_found_within_reach() {
        // Home 20x20 round (10, 10); a 6x6 free block at x 2..8, y 2..8; the rest built over.
        let free = |x: i32, y: i32| (2..8).contains(&x) && (2..8).contains(&y);
        let sq = squares((10, 10), 10, free);
        let r = rooms(&sq, 3, &[Some((5, 5)), Some((18, 18)), None, Some((40, 40))]);
        assert_eq!(r, [6, 0, 0, 0]);
        let r = rooms(&sq, 8, &[Some((14, 14))]);
        assert_eq!(r, [6]);
    }
}
