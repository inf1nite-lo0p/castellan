//! `policy view on`: how his workers walk, what they carry, and a small picture of the ground
//! round each placing anchor. Information only; read from what the agent already watches (the
//! workers' looks, works.rs; the walking traffic, nature.rs) and the walk bits (land.rs).
//!
//! Walking steps are the game's walk bits searched breadth-first (land::bfs), from the tiles a
//! walker may stand on in or beside a building's footprint ("access" tiles: the footprint's own
//! walkable tiles and the walkable tiles touching it). "Straight" distances are the same search
//! with every direction open (the Chebyshev distance, tiles on either axis).
//!
//! Names and scales: `names`; logs are `core::slog`.

use std::collections::BTreeMap;

use shc_core::addresses::Layout;

use super::core::{slog, Space, Town, A_HIGH, ANCHORS, MORE_ANCHORS, PLACE_ANCHORS};
use super::info::work_types;
use crate::land::{self, Walks, SIZE};

/// The picture: CELLS x CELLS cells of CELL x CELL tiles, centred on the anchor's tile, north
/// (smaller y) up. The anchor's tile is the middle of the middle cell; cell (r, c) covers rows
/// y0 + 5r .. y0 + 5r + 4, y0 = ay - 17.
pub const CELLS: i32 = 7;
pub const CELL: i32 = 5;
/// Per tile: own = his building; other = someone else's building, or unwalkable ground with no
/// building (off the map counts as other); trees = a standing tree; free = no building, walkable,
/// no tree, no stone or iron ground; walk = reachable from his keep. Traffic is per cell.
pub const CHANNELS: [&str; 6] =["own", "other", "trees", "free", "walk", "traffic"];
/// Timed parts of `read` (`policy stats` view_parts_us): the cache, the tree walks, the trips and
/// workers, the traffic window, assembling, the pictures.
pub const PARTS: usize = 6;
/// A tile walked over this many times in the window (looks every 8 ticks) counts in `crowd_tiles`.
pub const CROWD: u32 = 20;
/// The traffic window (ticks): `detail::WINDOW`.
pub const WINDOW: i64 = super::detail::WINDOW;

/// Store kinds (the legs' ends) and the stone ground: as `detail::walks`.
const PILE: i64 = 10;
const GRANARY: i64 = 19;
const ARMORY: i64 = 11;
const CAMPFIRE: i64 = 55;

/// A leg of a workplace's round: to the nearest standing tree, stone, or store of a kind.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Leg {
    Trees,
    Stone,
    Store(i64),
}

/// The legs of a type's round (trainer/shctrain/space.py `WALKS`, as `detail::walks`).
pub fn legs(ty: i32) -> &'static [Leg] {
    match ty {
        51 => &[Leg::Trees, Leg::Store(PILE)],
        55 => &[Leg::Stone, Leg::Store(PILE)],
        90 | 70 | 71 | 74 | 76 | 92 => &[Leg::Store(PILE)],
        72 | 73 | 78 => &[Leg::Store(GRANARY)],
        75 => &[Leg::Store(PILE), Leg::Store(GRANARY)],
        50 | 82 | 83 | 84 | 85 => &[Leg::Store(PILE), Leg::Store(ARMORY)],
        _ => &[],
    }
}

/// What is searched again only when what it comes from changes (`policy exact on` throws it all
/// away before every reading, to check that):
/// * the walks from the stores, the stone ground and the campfire, and his workplaces' access
///   tiles: when a building record or a walk bit changes (`key`; the walk from the keep, those
///   from the piles and granaries when the layout is on, the footprints and the stone ground are
///   `land::Searched`'s, made for the same key);
/// * the straight distances from the stores and the stone ground: when those tiles change;
/// * the walks from the standing trees: when the trees, the walks or the woodcutters' tiles change.
/// The walks from the stores, stone and campfire stop once every tile they are asked about (the
/// access tiles of the workplaces whose rounds use them) has its distance (`land::bfs_until`:
/// the same distances there as the whole walk).
pub struct Cache {
    key: (u64, u64),
    walks: Walks,
    open: Walks,
    /// Steps from the stores (by kind; not those `land::Searched` has) and from the stone ground,
    /// to the tiles asked about.
    steps: BTreeMap<i64, Vec<i32>>,
    stone_steps: Vec<i32>,
    /// Steps from the campfire to every workplace's access tiles.
    fire: Vec<i32>,
    /// Straight distances from each store kind's tiles and the stone ground, with those tiles.
    straight: BTreeMap<i64, (Vec<(i32, i32)>, Vec<i32>)>,
    stone: (Vec<(i32, i32)>, Vec<i32>),
    /// His workplaces: record id -> (kind, record x, y, access tiles).
    access: BTreeMap<u32, (i64, i64, i64, Vec<usize>)>,
    /// The tree walks: (trees, tiles asked about, steps, straight); steps valid for `key`.
    trees: Option<(Vec<(i32, i32)>, Vec<usize>, Vec<i32>, Vec<i32>)>,
}

fn w16(a: u32) -> i64 {
    unsafe { (a as *const i16).read_unaligned() as i64 }
}

fn idx(x: i32, y: i32) -> usize {
    (y * SIZE + x) as usize
}

/// The access tiles of each footprint (records `ids`), from the map's building layer (`found`).
fn access_of(walks: &Walks, found: &land::Searched, ids: &BTreeMap<u32, (i64, i64, i64)>) -> BTreeMap<u32, (i64, i64, i64, Vec<usize>)> {
    let mut out = BTreeMap::new();
    for (&id, &(kind, x, y)) in ids {
        let mut acc: Vec<usize> = Vec::new();
        for &(fx, fy) in found.foot_of(id as i64) {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (u, v) = (fx + dx, fy + dy);
                    if walks.at(u, v) != 0 {
                        acc.push(idx(u, v));
                    }
                }
            }
        }
        acc.sort_unstable();
        acc.dedup();
        out.insert(id, (kind, x, y, acc));
    }
    out
}

/// The least of `dist` over tiles `at` (None: none reached).
pub fn least(dist: &[i32], at: &[usize]) -> Option<i64> {
    at.iter().filter_map(|&i| dist.get(i).copied().filter(|&d| d >= 0)).min().map(|d| d as i64)
}

/// His workplaces: record id -> (kind, x, y). Read in place.
fn workplaces(l: &Layout, player: u32) -> BTreeMap<u32, (i64, i64, i64)> {
    let last = crate::mem::Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    (1..=last)
        .filter_map(|id| {
            let r = l.buildings + id * l.building_stride;
            (w16(r + l.building.owner) == player as i64 && w16(r + l.building.workers_need) > 0)
                .then(|| (id, (w16(r + l.building.kind), w16(r + l.building.x), w16(r + l.building.y))))
        })
        .collect()
}

/// A store kind's place in `land::Searched`'s walks from the stores (piles 0, granaries 1).
fn store_slot(kind: i64) -> Option<usize> {
    match kind {
        PILE => Some(0),
        GRANARY => Some(1),
        _ => None,
    }
}

/// The tiles of every workplace whose type's round has `leg`.
fn wanted_for(sp: &Space, access: &BTreeMap<u32, (i64, i64, i64, Vec<usize>)>, leg: Leg) -> Vec<usize> {
    let kinds: Vec<i64> = work_types(sp).into_iter().filter(|&i| legs(sp.types[i].0).contains(&leg)).map(|i| sp.types[i].1).collect();
    access.values().filter(|a| kinds.contains(&a.0)).flat_map(|a| a.3.iter().copied()).collect()
}

/// Bring `cache` up to date for this reading (see `Cache`).
fn refresh(l: &Layout, player: u32, sp: &Space, cache: &mut Option<Cache>, key: (u64, u64), walks: &Walks, found: &land::Searched) {
    let p = player as i64;
    if cache.as_ref().is_some_and(|c| c.key == key) {
        return;
    }
    let mut old = cache.take();
    let open = old.as_ref().map_or_else(Walks::open, |c| c.open.clone());
    let access = access_of(walks, found, &workplaces(l, player));
    let mut steps = BTreeMap::new();
    let mut straight = BTreeMap::new();
    for kind in [PILE, GRANARY, ARMORY] {
        let src = match store_slot(kind) {
            Some(k) => found.src[k + 1].clone(),
            None => land::sources_of(l, p, kind),
        };
        if store_slot(kind).is_none() || found.stores.is_none() {
            steps.insert(kind, land::bfs_until(walks, &src, &wanted_for(sp, &access, Leg::Store(kind))));
        }
        let kept = old.as_mut().and_then(|c| c.straight.remove(&kind)).filter(|k| k.0 == src).map(|k| k.1);
        let d = kept.unwrap_or_else(|| land::bfs_on(&open, &src));
        straight.insert(kind, (src, d));
    }
    let stone_tiles = found.stone.clone().unwrap_or_default();
    let stone_steps = land::bfs_until(walks, &stone_tiles, &wanted_for(sp, &access, Leg::Stone));
    let kept = old.as_mut().filter(|c| c.stone.0 == stone_tiles).map(|c| std::mem::take(&mut c.stone.1));
    let stone_straight = kept.unwrap_or_else(|| land::bfs_on(&open, &stone_tiles));
    let all: Vec<usize> = access.values().flat_map(|a| a.3.iter().copied()).collect();
    let fire = land::bfs_until(walks, &land::sources_of(l, p, CAMPFIRE), &all);
    // (The tree walks' straight distances do not depend on the walk bits: kept for the next look.)
    let trees = old.and_then(|c| c.trees).map(|(tr, want, _, straight)| (tr, want, Vec::new(), straight));
    *cache = Some(Cache {
        key,
        walks: walks.clone(),
        open,
        steps,
        stone_steps,
        fire,
        straight,
        stone: (stone_tiles, stone_straight),
        access,
        trees,
    });
}

/// Per type of `work_types`: the round trips of its buildings (steps, straight), its workers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypeWalk {
    /// Per building with every leg reached: (2 x the legs' steps, 2 x their straight distance).
    pub trips: Vec<(i64, i64)>,
    pub stuck: i64,
    pub away: i64,
}

/// The view inputs' names, in order (appended after `policy hands`'s).
pub fn names(s: &Space) -> Vec<String> {
    let wt = work_types(s);
    let mut v = Vec::new();
    for what in ["trip", "detour", "farthest", "walkshare", "stuck", "away", "load", "load_brought"] {
        v.extend(wt.iter().map(|&i| format!("{what}:{}", s.types[i].0)));
    }
    v.extend(
        ["stuck", "walk_steps_win", "detour_all", "carry_share", "crowd_max", "crowd_tiles", "to_work_walk"].iter().map(|n| n.to_string()),
    );
    v.extend(s.goods.iter().map(|g| format!("carried:{}", g.0)));
    for a in anchors(s) {
        for ch in CHANNELS {
            for r in 0..CELLS {
                for c in 0..CELLS {
                    v.push(format!("view:{}:{ch}:{r}:{c}", ANCHORS[a]));
                }
            }
        }
    }
    v
}

/// The anchors pictured: every one a build can use with a place of its own (not `same`), `high`
/// when on, the hands' when on; with `pictures` named (`policy view on ANCHOR...`), those of them
/// named, in that same order.
pub fn anchors(s: &Space) -> Vec<usize> {
    let mut v: Vec<usize> = (0..PLACE_ANCHORS).collect();
    if s.has_high() {
        v.push(A_HIGH);
    }
    if s.hands {
        v.extend(MORE_ANCHORS);
    }
    if !s.pictures.is_empty() {
        v.retain(|a| s.pictures.contains(a));
    }
    v
}

/// The anchors a picture may be asked for by name: all but `same`.
pub fn picture_index(name: &str) -> Option<usize> {
    ANCHORS.iter().position(|&a| a == name).filter(|&i| i != super::core::A_SAME)
}

/// Round trip and its detour: 2 x steps, steps / straight (1 when straight is 0).
pub fn detour(steps: i64, straight: i64) -> f32 {
    if straight <= 0 {
        1.0
    } else {
        steps as f32 / straight as f32
    }
}

/// The values from what `read` gathered (see `names`).
pub fn values(_s: &Space, t: &Town) -> Vec<f32> {
    t.view.clone()
}

/// One cell's channel values from its tiles: (own, other, trees, free, walk) counts and the
/// traffic sum; shares of the cell's 25 tiles, traffic as slog 200.
pub fn cell_values(counts: [i64; 5], traffic: i64) -> [f32; 6] {
    let n = (CELL * CELL) as f32;
    [counts[0] as f32 / n, counts[1] as f32 / n, counts[2] as f32 / n, counts[3] as f32 / n, counts[4] as f32 / n, slog(traffic, 200.0)]
}

/// The picture round (ax, ay): per channel (`CHANNELS`) the 7 x 7 cells, row by row. `tile`:
/// (own, other, trees, free, walk) of a tile; `traffic`: its window traffic.
pub fn picture(ax: i32, ay: i32, tile: impl Fn(i32, i32) -> [bool; 5], traffic: impl Fn(i32, i32) -> i64) -> Vec<f32> {
    let half = CELLS * CELL / 2;
    let mut cells = vec![[0f32; 6]; (CELLS * CELLS) as usize];
    for r in 0..CELLS {
        for c in 0..CELLS {
            let (mut n, mut tr) = ([0i64; 5], 0i64);
            for y in ay - half + r * CELL..ay - half + (r + 1) * CELL {
                for x in ax - half + c * CELL..ax - half + (c + 1) * CELL {
                    let f = tile(x, y);
                    for k in 0..5 {
                        n[k] += f[k] as i64;
                    }
                    tr += traffic(x, y);
                }
            }
            cells[(r * CELLS + c) as usize] = cell_values(n, tr);
        }
    }
    let mut v = Vec::with_capacity(6 * cells.len());
    for ch in 0..6 {
        v.extend(cells.iter().map(|c| c[ch]));
    }
    v
}

/// Read everything into `t.view`, in `names`' order. Game thread.
#[allow(clippy::too_many_arguments)]
pub fn read(l: &Layout, player: u32, sp: &Space, cache: &mut Option<Cache>, key: (u64, u64), walks: &Walks, found: &land::Searched, anchors: &[Option<(i32, i32)>], trees: &[(i32, i32)], t: &mut Town, prof: &mut [u64; PARTS]) {
    let mut clock = std::time::Instant::now();
    let mut lap = |k: usize| {
        let now = std::time::Instant::now();
        prof[k] += (now - clock).as_nanos() as u64;
        clock = now;
    };
    refresh(l, player, sp, cache, key, walks, found);
    lap(0);
    let wt = work_types(sp);
    // ---- the round trips ----
    // (Steps to the nearest standing tree: a walk from the trees, stopped once every woodcutter's
    // access tile has its distance; made again when the trees, the walks or those tiles change.)
    let need_trees = wt.iter().any(|&i| legs(sp.types[i].0).contains(&Leg::Trees));
    if need_trees {
        let c = cache.as_mut().expect("made above");
        let wanted = wanted_for(sp, &c.access, Leg::Trees);
        let same = c.trees.as_ref().is_some_and(|k| k.0 == trees && k.1 == wanted);
        if !same {
            let straight = land::bfs_until(&c.open, trees, &wanted);
            c.trees = Some((trees.to_vec(), wanted.clone(), Vec::new(), straight));
        }
        let k = c.trees.as_mut().expect("set above");
        if !same || k.2.is_empty() {
            k.2 = land::bfs_until(&c.walks, trees, &wanted);
        }
    }
    let c = cache.as_ref().expect("made above");
    let empty: (Vec<i32>, Vec<i32>) = (Vec::new(), Vec::new());
    let (tree_steps, tree_straight) = match (&c.trees, need_trees) {
        (Some(k), true) => (&k.2, &k.3),
        _ => (&empty.0, &empty.1),
    };
    lap(1);
    let leg_dist = |leg: Leg, acc: &[usize]| -> Option<(i64, i64)> {
        let (a, b): (&[i32], &[i32]) = match leg {
            Leg::Trees => (tree_steps, tree_straight),
            Leg::Stone => (&c.stone_steps, &c.stone.1),
            Leg::Store(k) => {
                let from_found = store_slot(k).and_then(|i| found.stores.as_ref().map(|s| &s[i][..]));
                (from_found.or_else(|| c.steps.get(&k).map(|v| &v[..]))?, &c.straight.get(&k)?.1)
            }
        };
        Some((least(a, acc)?, least(b, acc)?))
    };
    let mut per: Vec<TypeWalk> = vec![TypeWalk::default(); wt.len()];
    // One-way length (sum of the legs' steps) by workplace record, for `away`.
    let mut one_way: BTreeMap<u32, i64> = BTreeMap::new();
    for (&id, (kind, _, _, acc)) in &c.access {
        let Some(j) = wt.iter().position(|&i| sp.types[i].1 == *kind) else { continue };
        let ls = legs(sp.types[wt[j]].0);
        if ls.is_empty() {
            continue;
        }
        let mut sum = Some((0i64, 0i64));
        for &leg in ls {
            sum = match (sum, leg_dist(leg, acc)) {
                (Some(s), Some(d)) => Some((s.0 + d.0, s.1 + d.1)),
                _ => None,
            };
        }
        if let Some((st, sl)) = sum {
            per[j].trips.push((2 * st, 2 * sl));
            one_way.insert(id, st);
        }
    }
    // ---- the workers now: stuck, away, carried ----
    let mut carried: BTreeMap<&'static str, i64> = BTreeMap::new();
    let mut stuck_all = 0;
    for (work, _, kind, x, y, hand, stuck) in crate::works::workers() {
        // (Only workers whose hand holds their output: those that take no input.)
        if let Some((good, each)) = crate::works::carries(kind).filter(|_| !TAKES_INPUT.contains(&kind)) {
            *carried.entry(good).or_insert(0) += hand.max(0) * each;
        }
        let Some((bkind, bx, by, _)) = c.access.get(&work) else { continue };
        stuck_all += stuck as i64;
        let Some(j) = wt.iter().position(|&i| sp.types[i].1 == *bkind) else { continue };
        per[j].stuck += stuck as i64;
        if let Some(&ow) = one_way.get(&work) {
            per[j].away += ((x - bx).abs().max((y - by).abs()) > ow) as i64;
        }
    }
    lap(2);
    // ---- the window: walking, loads ----
    let win = |i: usize| t.window.get(i).copied().unwrap_or_default();
    let (mut walking, mut loaded, mut tiles) = (0i64, 0i64, 0i64);
    for i in 0..sp.types.len() {
        if core_twin(sp, i) {
            continue;
        }
        let w = win(i);
        (walking, loaded, tiles) = (walking + w.walking, loaded + w.loaded, tiles + w.tiles);
    }
    let traffic = crate::nature::traffic_window(t.tick, WINDOW).unwrap_or_default();
    let tr = |x: i32, y: i32| if (0..SIZE).contains(&x) && (0..SIZE).contains(&y) { traffic.get(idx(x, y)).copied().unwrap_or(0) as i64 } else { 0 };
    let (mut crowd_max, mut crowd_tiles) = (0i64, 0i64);
    for &n in &traffic {
        crowd_max = crowd_max.max(n as i64);
        crowd_tiles += (n >= CROWD) as i64;
    }
    // To work: steps from the campfire to the workplaces short of workers.
    let (mut sum, mut n) = (0i64, 0i64);
    for (&id, (_, _, _, acc)) in &c.access {
        let r = l.buildings + id * l.building_stride;
        if w16(r + l.building.workers_need) > w16(r + l.building.workers_have) {
            if let Some(d) = least(&c.fire, acc) {
                sum += d;
                n += 1;
            }
        }
    }
    lap(3);
    // ---- assemble ----
    let mut v = Vec::new();
    let mean = |x: &[(i64, i64)], k: usize| if x.is_empty() { 0.0 } else { x.iter().map(|p| if k == 0 { p.0 } else { p.1 }).sum::<i64>() as f64 / x.len() as f64 };
    v.extend(per.iter().map(|p| slog(mean(&p.trips, 0).round() as i64, 400.0)));
    v.extend(per.iter().map(|p| {
        let (st, sl): (i64, i64) = (p.trips.iter().map(|x| x.0).sum(), p.trips.iter().map(|x| x.1).sum());
        detour(st, sl).min(5.0) / 5.0
    }));
    v.extend(per.iter().map(|p| slog(p.trips.iter().map(|x| x.0).max().unwrap_or(0), 400.0)));
    v.extend(wt.iter().map(|&i| {
        let w = win(i);
        if w.looks > 0 {
            w.walking as f32 / w.looks as f32
        } else {
            0.0
        }
    }));
    v.extend(per.iter().map(|p| slog(p.stuck, 20.0)));
    v.extend(per.iter().map(|p| slog(p.away, 20.0)));
    v.extend(wt.iter().map(|&i| {
        let w = win(i);
        if w.trips > 0 {
            slog((w.delivered as f64 / w.trips as f64).round() as i64, 20.0)
        } else {
            0.0
        }
    }));
    v.extend(wt.iter().map(|&i| {
        let w = win(i);
        if w.trips > 0 {
            slog((w.brought as f64 / w.trips as f64).round() as i64, 20.0)
        } else {
            0.0
        }
    }));
    let all: Vec<(i64, i64)> = per.iter().flat_map(|p| p.trips.iter().copied()).collect();
    v.push(slog(stuck_all, 50.0));
    v.push(slog(if t.workers > 0 { tiles / t.workers } else { 0 }, 500.0));
    v.push(detour(all.iter().map(|x| x.0).sum(), all.iter().map(|x| x.1).sum()).min(5.0) / 5.0);
    v.push(if walking > 0 { loaded as f32 / walking as f32 } else { 0.0 });
    v.push(slog(crowd_max, 100.0));
    v.push(slog(crowd_tiles, 1000.0));
    v.push(slog(if n > 0 { (sum as f64 / n as f64).round() as i64 } else { 0 }, 200.0));
    v.extend(sp.goods.iter().map(|g| slog(carried.get(g.0.as_str()).copied().unwrap_or(0), 200.0)));
    lap(4);
    // ---- the pictures ----
    let standing: std::collections::HashSet<(i32, i32)> = trees.iter().copied().collect();
    let rock = land::F_STONE | land::F_IRON;
    let owner = |id: i64| w16(l.buildings + id as u32 * l.building_stride + l.building.owner);
    let tile = |x: i32, y: i32| -> [bool; 5] {
        if !land::on_map(x, y) {
            return [false, true, false, false, false];
        }
        let b = land::building_at(x, y);
        let mine = b > 0 && owner(b) == player as i64;
        let walkable = c.walks.at(x, y) != 0;
        let tree = standing.contains(&(x, y));
        let free = b == 0 && walkable && !tree && land::flags(x, y) as u32 & rock == 0;
        [mine, (b > 0 && !mine) || (b == 0 && !walkable), tree, free, found.keep[idx(x, y)] >= 0]
    };
    for a in anchors_of(sp) {
        match anchors.get(a).copied().flatten() {
            Some((ax, ay)) => v.extend(picture(ax, ay, tile, tr)),
            None => v.extend(std::iter::repeat(0.0).take((6 * CELLS * CELLS) as usize)),
        }
    }
    lap(5);
    t.view = v;
}

fn anchors_of(s: &Space) -> Vec<usize> {
    anchors(s)
}

fn core_twin(s: &Space, i: usize) -> bool {
    super::info::twin(s, i)
}

/// Unit kinds whose hand may hold their input rather than their output (works.rs `job`: mill,
/// bakery, brewery, the workshops): left out of `carried`.
const TAKES_INPUT: [i64; 7] = [15, 16, 17, 4, 18, 19, 20];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::core::{obs_names, spec_hash, actions, text};

    fn space(view: bool) -> Space {
        Space {
            types: vec![(51, 3), (54, 1), (99, 3)],
            goods: vec![("wood".into(), 2), ("bread".into(), 10)],
            sleep: vec![3],
            workers: vec![true, false, true],
            view,
            ..Space::default()
        }
    }

    #[test]
    fn with_view_off_nothing_changes_and_on_its_inputs_come_last() {
        let (off, on) = (space(false), space(true));
        let h = |s: &Space| spec_hash(&obs_names(s), &actions(s).iter().map(|&a| text(s, a)).collect::<Vec<_>>());
        let (n0, n1) = (obs_names(&off), obs_names(&on));
        assert_eq!(&n1[..n0.len()], &n0[..]);
        assert_ne!(h(&off), h(&on));
        assert_eq!(actions(&off), actions(&on));
        let new = &n1[n0.len()..];
        assert_eq!(new, &names(&on)[..]);
        // One work type (51; 99 is its twin, 54 takes no workers): 8 per-type inputs, 7 totals, 2
        // goods carried, then 7 anchors x 6 channels x 49 cells.
        assert_eq!(new.len(), 8 + 7 + 2 + 7 * 6 * 49);
        assert_eq!(&new[..2], ["trip:51", "detour:51"]);
        assert_eq!(new[17], "view:keep:own:0:0");
        assert_eq!(new[17 + 49], "view:keep:other:0:0");
        assert_eq!(new.last().unwrap(), "view:last:traffic:6:6");
        assert_eq!(anchors(&Space { hands: true, high: vec![0], ..on.clone() }).len(), 7 + 1 + 4);
    }

    #[test]
    fn named_pictures_keep_only_those_anchors_in_their_usual_order_and_the_rest_as_before() {
        let all = space(true);
        let ix = |n: &str| picture_index(n).unwrap();
        let four = Space { pictures: vec![ix("keep"), ix("stockpile"), ix("trees"), ix("last")], ..all.clone() };
        assert_eq!(anchors(&four), [0, 1, 3, 6]);
        let (n_all, n_four) = (names(&all), names(&four));
        let pics = |n: &[String]| n.iter().filter(|x| x.starts_with("view:")).count();
        assert_eq!(pics(&n_four), 4 * 6 * 49);
        assert_eq!(pics(&n_all), 7 * 6 * 49);
        // The movement inputs are the same; the pictures follow in anchor order.
        assert_eq!(n_four.iter().filter(|x| !x.starts_with("view:")).collect::<Vec<_>>(), n_all.iter().filter(|x| !x.starts_with("view:")).collect::<Vec<_>>());
        assert_eq!(n_four.iter().filter(|x| x.starts_with("view:")).map(|x| x.split(':').nth(1).unwrap()).collect::<std::collections::BTreeSet<_>>().len(), 4);
        assert_eq!(n_four.last().unwrap(), "view:last:traffic:6:6");
        // A named anchor not in the lists (high off) is no picture; `same` has no place.
        assert_eq!(anchors(&Space { pictures: vec![ix("high"), 0], ..all.clone() }), [0]);
        assert_eq!(picture_index("same"), None);
        let h = |s: &Space| spec_hash(&obs_names(s), &actions(s).iter().map(|&a| text(s, a)).collect::<Vec<_>>());
        assert_ne!(h(&all), h(&four));
        // With the view off the names do nothing.
        let off = space(false);
        assert_eq!(obs_names(&Space { pictures: vec![0], ..off.clone() }), obs_names(&off));
    }

    #[test]
    fn a_picture_is_seven_by_seven_cells_of_five_tiles_north_up() {
        // Own building on the 5x5 block whose top-left is the anchor's tile less 17 (cell 0, 0);
        // a tree on the anchor's tile (cell 3, 3); traffic 4 on every tile of the row below the
        // anchor (cell row 3), so 5 tiles x 4 = 20 a cell there.
        let (ax, ay) = (100, 100);
        let tile = |x: i32, y: i32| {
            let own = (83..88).contains(&x) && (83..88).contains(&y);
            [own, false, (x, y) == (ax, ay), !own, true]
        };
        let tr = |_x: i32, y: i32| if y == ay + 1 { 4 } else { 0 };
        let p = picture(ax, ay, tile, tr);
        assert_eq!(p.len(), 6 * 49);
        let at = |ch: usize, r: usize, c: usize| p[ch * 49 + r * 7 + c];
        assert_eq!((at(0, 0, 0), at(0, 0, 1), at(0, 1, 0)), (1.0, 0.0, 0.0));
        assert_eq!((at(2, 3, 3), at(2, 3, 2)), (1.0 / 25.0, 0.0));
        assert_eq!((at(3, 0, 0), at(3, 6, 6), at(4, 2, 5)), (0.0, 1.0, 1.0));
        assert_eq!((at(5, 3, 0), at(5, 3, 6), at(5, 2, 0)), (slog(20, 200.0), slog(20, 200.0), 0.0));
    }

    #[test]
    fn detours_and_nearest_steps() {
        assert_eq!(detour(30, 20), 1.5);
        assert_eq!(detour(5, 0), 1.0);
        let d = vec![-1, 7, 3, -1, 9];
        assert_eq!(least(&d, &[0, 1, 2]), Some(3));
        assert_eq!(least(&d, &[0, 3]), None);
        assert_eq!(legs(51), [Leg::Trees, Leg::Store(PILE)]);
    }
}
