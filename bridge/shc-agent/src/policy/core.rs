//! The parts of policy mode that do not touch the game: the action list, the mask, the
//! observation's scaling, the network, the random numbers, sampling and the record file's
//! layout. Everything here is plain data in, plain data out, so it is tested without a game.
//!
//! File layouts (all little-endian; `trainer/shctrain/policy_io.py` reads and writes them):
//!
//! Weights (`policy load PATH`), written by Python:
//!
//! ```text
//! 0   4 bytes  "SHCW"
//! 4   u32      version = 1
//! 8   u32      spec hash (`policy spec` "hash"; 0 = not checked)
//! 12  u32      n_obs
//! 16  u32      h1
//! 20  u32      h2
//! 24  u32      n_act
//! 28  f32[]    W1 [h1][n_obs], b1 [h1], W2 [h2][h1], b2 [h2], W3 [n_act][h2], b3 [n_act]
//! ```
//!
//! (row-major, output-major: `W1[j][i]` is the weight from input i to hidden unit j). The file is
//! exactly that long. logits = W3 tanh(W2 tanh(W1 obs + b1) + b2) + b3.
//!
//! Version 2, a tree file (the choice made by kind, then group, then move: `Tree`, `joint`):
//!
//! ```text
//! 0   4 bytes  "SHCW"
//! 4   u32      version = 2
//! 8   u32      spec hash
//! 12  u32      n_obs
//! 16  u32      h1
//! 20  u32      h2
//! 24  u32      n_act
//! 28  u32      n_groups = kinds + middle groups of the action list's tree (`Tree::of`)
//! 32  f32      beta, the count weight (0..=1 usually; any finite value is read)
//! 36  f32[]    W1 b1 W2 b2 W3 b3 as version 1, then Wg [n_groups][h2], bg [n_groups]
//! ```
//!
//! The group outputs h = Wg tanh(W2 ...) + bg come from the same last hidden layer as the
//! move logits: first one per kind, then one per middle group, each in the order it first
//! appears in the action list. A version 1 (flat) file plays exactly as before.
//!
//! Records (`policy record PATH`, `policy watch PATH`), one file per game:
//!
//! ```text
//! header, 64 bytes:
//! 0   4 bytes  "SHCR"
//! 4   u32      version = 2 (1: the same but bytes 30..32 of a record always zero)
//! 8   u32      header size = 64
//! 12  u32      record size (bytes)
//! 16  u32      spec hash
//! 20  u32      n_obs
//! 24  u32      n_act
//! 28  u32      mask bytes = ceil(n_act / 8)
//! 32  u32      decision interval K (ticks)
//! 36  u32      mode: 0 policy, 1 teacher (watch)
//! 40  u64      seed
//! 48  u32      home radius
//! 52  u32      greedy (1) or sampled (0)
//! 56  8 bytes  zero
//! then records, each `record size` bytes:
//! 0   u32      tick
//! 4   i32      gold
//! 8   i32      people
//! 12  u32      action index
//! 16  f32      log-probability of the action under the recorded mask (0 in teacher records)
//! 20  u8       source: 0 policy, 1 teacher (the plan did this), 2 teacher "nothing" (the plan
//!              did nothing from this decision tick to the next)
//! 21  u8       accepted: 1 the game took it, 0 it refused (see code)
//! 22  u16      refusal code (`Refusal`), 0 when accepted
//! 24  i16      x, 26 i16 y: a build's tile (where it was ordered); -1 -1 otherwise
//! 28  u8       builds sampled and dropped because no tile was found (policy mode)
//! 29  u8       flags: 1 greedy, 2 the build landed outside home (teacher), 4 the build's tile
//!              is not the tile its anchor resolves to (teacher: nearest anchor, not exact),
//!              8 forced (`policy force`: this decision took the given action, not a draw), 16
//!              force not possible (`policy force` named this decision but its action was masked
//!              or a build found no tile: the decision was drawn as usual)
//! 30  u16      anchor_off: a build's tiles (Chebyshev) from its anchor's resolved tile to where
//!              the building went (teacher: how far the plan's building is from the recorded
//!              action's tile; policy: 0); 0xFFFF for an action that is not a build
//! 32  f32[n_obs]   observation
//! ..  u8[mask bytes] mask: action i possible = bit (i % 8) of byte i / 8
//! ..  zero padding to a multiple of 4
//! ```

/// Where a build goes: the nearest tile the game allows to one of these. The first
/// `BASE_ANCHORS` are always in the list; `high` only for the types of `Space::high` (`policy high on [TYPE...]`): the
/// ground a walker cannot reach from the keep (`high_tiles`), its builds after all other actions.
pub const ANCHORS: [&str; N_ANCHORS] =
    ["keep", "stockpile", "granary", "trees", "stone", "iron", "last", "same", "high", "trees2", "trees3", "stone2", "iron2"];
/// Every anchor, those of `policy hands on` (`MORE_ANCHORS`) last.
pub const N_ANCHORS: usize = 13;
/// The second and third grove, the second stone and iron (`policy hands on`): their builds and
/// inputs are appended at the ends of the lists.
pub const MORE_ANCHORS: [usize; 4] = [9, 10, 11, 12];
pub const A_TREES2: usize = 9;
pub const A_TREES3: usize = 10;
pub const A_STONE2: usize = 11;
pub const A_IRON2: usize = 12;
/// `side` (`policy hands on`): the half of the ground round the anchor a build looks in (north:
/// tiles above the anchor's row, y less; east: x greater; south: y greater; west: x less; any:
/// all), and `reach`: the ring (tiles from the anchor on either axis) the look starts at.
pub const SIDES: [&str; 5] = ["any", "north", "east", "south", "west"];
pub const REACHES: [(&str, i32); 3] = [("near", 0), ("mid", 12), ("far", 25)];
/// The market lots `policy hands on` adds (in one command each).
pub const BIG_BATCHES: [i64; 2] = [50, 100];

/// Groves of standing trees (`trees`): trees within 4 tiles of each other (on both axes) belong
/// together (Aw-Lub's groves stand in rows 4 tiles apart, trees 3 apart in a row: with 3 a grove
/// fell apart into its rows and `trees2`/`trees3` were rows of the `trees` grove), and a grove has at least `GROVE_MIN` of them. Each grove's place is its tree nearest
/// to `home`; the groves by that distance, nearest first, leaving out the one holding `nearest` (the
/// `trees` anchor). Ties: by y, then x.
pub const GROVE_MIN: usize = 10;
pub const GROVE_LINK: i32 = 4;

pub fn groves(trees: &[(i32, i32)], home: (i32, i32), nearest: Option<(i32, i32)>) -> Vec<(i32, i32)> {
    let groups = patches(trees, GROVE_LINK);
    let d = |p: &(i32, i32)| ((p.0 - home.0).abs().max((p.1 - home.1).abs()), p.1, p.0);
    let Some(nearest) = nearest else { return Vec::new() };
    let mut v: Vec<(i32, i32)> = groups
        .iter()
        .filter(|g| g.len() >= GROVE_MIN && !g.contains(&nearest))
        .filter_map(|g| g.iter().min_by_key(|p| d(p)).copied())
        .collect();
    v.sort_by_key(d);
    v
}

/// The second patch of ore tiles (8-connected) by nearness to `home`: its tile nearest home.
pub fn second_patch(tiles: &[(i32, i32)], home: (i32, i32)) -> Option<(i32, i32)> {
    let d = |p: &(i32, i32)| ((p.0 - home.0).abs().max((p.1 - home.1).abs()), p.1, p.0);
    let mut v: Vec<(i32, i32)> = patches(tiles, 1).iter().filter_map(|g| g.iter().min_by_key(|p| d(p)).copied()).collect();
    v.sort_by_key(d);
    v.get(1).copied()
}

/// Points joined when within `link` of each other on both axes, transitively.
fn patches(points: &[(i32, i32)], link: i32) -> Vec<Vec<(i32, i32)>> {
    let cell = |p: (i32, i32)| (p.0.div_euclid(link.max(1)), p.1.div_euclid(link.max(1)));
    let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
    for (i, &p) in points.iter().enumerate() {
        grid.entry(cell(p)).or_default().push(i);
    }
    let mut seen = vec![false; points.len()];
    let mut out = Vec::new();
    for s in 0..points.len() {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let mut stack = vec![s];
        let mut g = Vec::new();
        while let Some(i) = stack.pop() {
            let p = points[i];
            g.push(p);
            let (cx, cy) = cell(p);
            for gx in cx - 1..=cx + 1 {
                for gy in cy - 1..=cy + 1 {
                    for &j in grid.get(&(gx, gy)).map_or(&[][..], |v| &v[..]) {
                        let q = points[j];
                        if !seen[j] && (q.0 - p.0).abs() <= link && (q.1 - p.1).abs() <= link {
                            seen[j] = true;
                            stack.push(j);
                        }
                    }
                }
            }
        }
        out.push(g);
    }
    out
}

/// Whether tile offset (dx, dy) from the anchor is on `side` (index into `SIDES`) and at least
/// `reach` (index into `REACHES`) rings out.
pub fn in_zone(dx: i32, dy: i32, side: i32, reach: i32) -> bool {
    let ring = dx.abs().max(dy.abs());
    ring >= REACHES.get(reach as usize).map_or(0, |r| r.1)
        && match side {
            1 => dy < 0,
            2 => dx > 0,
            3 => dy > 0,
            4 => dx < 0,
            _ => true,
        }
}
pub const BASE_ANCHORS: usize = 8;
pub const A_KEEP: usize = 0;
pub const A_PILE: usize = 1;
pub const A_GRANARY: usize = 2;
pub const A_TREES: usize = 3;
pub const A_STONE: usize = 4;
pub const A_IRON: usize = 5;
pub const A_LAST: usize = 6;
pub const A_SAME: usize = 7;
pub const A_HIGH: usize = 8;
/// Market orders come in these numbers of batches (a batch is 5 units).
pub const BATCHES: [i64; 3] = [1, 5, 20];
pub const TAX_LEVELS: i32 = 12;
pub const RATION_LEVELS: i32 = 5;

/// What the actions are made of (the trainer's `Space`, sent by `policy space`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    /// (build type, the building kind it makes)
    pub types: Vec<(i32, i64)>,
    /// (name, the game's good id)
    pub goods: Vec<(String, u32)>,
    /// Building kinds `sleep` takes.
    pub sleep: Vec<u32>,
    /// The `high` anchor (`policy high on [TYPE...]`): the types (indices into `types`, in its
    /// order) that get a `build T near high`; empty: off. Its builds and inputs are appended at the
    /// ends of the action and observation lists; off, both lists are as they were before it existed.
    pub high: Vec<usize>,
    /// The army inputs (`policy army on`): `army:post`, `army:idle`, `army:archers`, appended
    /// last (after `high`'s when both are on).
    pub army: bool,
    /// `policy layout on`: the moves `gap 0`, `gap 1`, `gap 2` (appended last, after `high`'s
    /// builds) and the layout inputs (appended last, after the army's).
    pub layout: bool,
    /// `policy wealth on`: the input `wealth:goods` (appended last, after the layout's).
    pub wealth: bool,
    /// `policy info on`: the info inputs (`info_names`, `info::names`; appended last, after
    /// `wealth:goods`), and the older inputs that carry nothing left out (`info::keep_legacy`).
    pub info: bool,
    /// Per type, read from the game when the space is set (used with `info` only): whether it
    /// takes workers, its footprint's side, its cost (wood, stone, iron, pitch, gold).
    pub workers: Vec<bool>,
    /// `policy hands on`: the moves `hands_acts` (appended last, after the gap moves) and their
    /// inputs `hands_names` (appended last, after the info inputs).
    pub hands: bool,
    /// `policy view on`: the inputs `view::names` (appended last, after the hands').
    pub view: bool,
    /// `policy view on ANCHOR...`: the anchors pictured (indices into `ANCHORS`); empty: every
    /// one `view::anchors` offers.
    pub pictures: Vec<usize>,
    pub sizes: Vec<i32>,
    pub costs: Vec<[i64; 5]>,
    /// `policy ground on`: the inputs `ground_names` (appended last, after the view's): per type,
    /// the stone, iron and farm tiles under his buildings of its kind (`under`).
    pub ground: bool,
    /// `policy jobs on`: the inputs `jobs_names` (appended last, after the ground's): per type
    /// that takes workers, the open jobs the game fills before a new one of its kind (`ahead`).
    pub jobs: bool,
    /// `policy econ9 on`: econ9's list (`v9`): made from all the above, wrong inputs and copies
    /// left out, some renamed, the corrected ones appended last.
    pub v9: bool,
}

impl Space {
    /// Whether the `high` anchor is in the lists.
    pub fn has_high(&self) -> bool {
        !self.high.is_empty()
    }

    /// The `high` types for `policy high on [TYPE...]`: `types` (build type ids; empty: every
    /// type) as indices in this space's order. A type not in the space is an error.
    pub fn high_of(&self, types: &[i32]) -> Result<Vec<usize>, String> {
        if types.is_empty() {
            return Ok((0..self.types.len()).collect());
        }
        let mut v = Vec::new();
        for &ty in types {
            let i = self.types.iter().position(|t| t.0 == ty).ok_or_else(|| format!("type {ty} is not in the action list's types"))?;
            v.push(i);
        }
        v.sort_unstable();
        v.dedup();
        Ok(v)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Nothing,
    /// `t`: index into `Space::types`; `anchor`: index into `ANCHORS`.
    Build { t: usize, anchor: usize },
    Tax(i32),
    Rations(i32),
    /// `g`: index into `Space::goods`.
    Market { sell: bool, g: usize, n: i64 },
    /// `k`: index into `Space::sleep`.
    Sleep { k: usize, on: bool },
    /// The gap the policy's later builds keep from other buildings (`Space::layout`; `gap_clear`).
    Gap(i32),
    /// `policy hands on`: delete one building of type `t`'s kind by rule `which` (`hands::WHICH`).
    Delete { t: usize, which: usize },
    /// `policy hands on`: type `t`'s workshops make product `p` (index into `hands::products`).
    Make { t: usize, p: usize },
    /// `policy hands on`: the side and the reach of later builds (`SIDES`, `REACHES`).
    Side(i32),
    Reach(i32),
}

/// The gaps `Act::Gap` may set.
pub const GAPS: i32 = 3;

/// The action list: nothing; every type with every anchor but `high`; tax 0..=11; rations 0..=4;
/// market buy then sell for every good in 1, 5, 20 batches; sleep on, off for every kind; then,
/// with `Space::high`, every type near `high` (at the end, so the indices before keep their
/// meaning).
pub fn actions(s: &Space) -> Vec<Act> {
    let mut v = vec![Act::Nothing];
    for t in 0..s.types.len() {
        for anchor in 0..BASE_ANCHORS {
            v.push(Act::Build { t, anchor });
        }
    }
    v.extend((0..TAX_LEVELS).map(Act::Tax));
    v.extend((0..RATION_LEVELS).map(Act::Rations));
    for g in 0..s.goods.len() {
        for sell in [false, true] {
            for n in BATCHES {
                v.push(Act::Market { sell, g, n });
            }
        }
    }
    for k in 0..s.sleep.len() {
        for on in [true, false] {
            v.push(Act::Sleep { k, on });
        }
    }
    v.extend(s.high.iter().map(|&t| Act::Build { t, anchor: A_HIGH }));
    if s.layout {
        v.extend((0..GAPS).map(Act::Gap));
    }
    if s.hands {
        v.extend(hands_acts(s));
    }
    v
}

/// The moves of `policy hands on`, in order (appended last): delete every type by each rule;
/// every product of every workshop type; side; reach; market lots of 50 and 100 (buy then sell, per
/// good); builds of every type near trees2, trees3, stone2, iron2.
pub fn hands_acts(s: &Space) -> Vec<Act> {
    let mut v = Vec::new();
    for t in 0..s.types.len() {
        let rules = if s.v9 { crate::hands::WHICH.len() } else { crate::hands::WHICH_OLD };
        v.extend((0..rules).map(|which| Act::Delete { t, which }));
    }
    for t in 0..s.types.len() {
        v.extend((0..crate::hands::products(s.types[t].1).len()).map(|p| Act::Make { t, p }));
    }
    v.extend((0..SIDES.len() as i32).map(Act::Side));
    v.extend((0..REACHES.len() as i32).map(Act::Reach));
    for g in 0..s.goods.len() {
        for sell in [false, true] {
            v.extend(BIG_BATCHES.iter().map(|&n| Act::Market { sell, g, n }));
        }
    }
    for t in 0..s.types.len() {
        v.extend(MORE_ANCHORS.iter().map(|&anchor| Act::Build { t, anchor }));
    }
    v
}

/// The index of build (t, anchor) in `actions(s)` (None: no such type, or `high` for a type that
/// has none).
pub fn build_index(s: &Space, t: usize, anchor: usize) -> Option<usize> {
    let n = s.types.len();
    if t >= n {
        return None;
    }
    match anchor {
        A_HIGH => s.high.iter().position(|&x| x == t).map(|k| 1 + n * BASE_ANCHORS + TAX_LEVELS as usize + RATION_LEVELS as usize + 6 * s.goods.len() + 2 * s.sleep.len() + k),
        a if a < BASE_ANCHORS => Some(1 + t * BASE_ANCHORS + a),
        a if s.hands && MORE_ANCHORS.contains(&a) => {
            let k = MORE_ANCHORS.iter().position(|&x| x == a)?;
            let all = actions(s);
            Some(all.len() - n * MORE_ANCHORS.len() + t * MORE_ANCHORS.len() + k)
        }
        _ => None,
    }
}

pub fn text(s: &Space, a: Act) -> String {
    match a {
        Act::Nothing => "nothing".into(),
        Act::Build { t, anchor } => format!("build {} near {}", s.types[t].0, ANCHORS[anchor]),
        Act::Tax(l) => format!("tax {l}"),
        Act::Rations(l) => format!("rations {l}"),
        Act::Market { sell, g, n } => format!("market {} {} {n}", if sell { "sell" } else { "buy" }, s.goods[g].0),
        Act::Sleep { k, on } => format!("sleep {} {}", s.sleep[k], if on { "on" } else { "off" }),
        Act::Gap(n) => format!("gap {n}"),
        Act::Delete { t, which } => format!("delete {} {}", s.types[t].0, crate::hands::WHICH[which]),
        Act::Make { t, p } => {
            let good = crate::hands::products(s.types[t].1)[p];
            let name = s.goods.iter().find(|g| g.1 == good).map_or(good.to_string(), |g| g.0.clone());
            format!("make {} {name}", s.types[t].0)
        }
        Act::Side(n) => format!("side {}", SIDES[n as usize]),
        Act::Reach(n) => format!("reach {}", REACHES[n as usize].0),
    }
}

/// What the mask and the observation are made from, read off the town at one moment.
#[derive(Clone, Debug, Default)]
pub struct Town {
    pub tick: i64,
    pub gold: i64,
    pub people: i64,
    pub housing: i64,
    pub idle: i64,
    /// 0..=100
    pub popularity: i64,
    /// The report's lines: food, tax, crowding, fear, religion, ale (points a month).
    pub lines: [i64; 6],
    pub tax: i64,
    pub rations: i64,
    pub work_speed: i64,
    /// Months of food left x10 (9999: nobody eats).
    pub food_months: i64,
    pub jobs: i64,
    pub jobs_open: i64,
    /// Per `Space::goods`: the game's good id, in store, the market's buy and sell price for 5.
    pub goods: Vec<u32>,
    pub stock: Vec<i64>,
    pub buy5: Vec<i64>,
    pub sell5: Vec<i64>,
    /// Per `Space::types`: whether it can be paid for now, own buildings of its kind, whether its
    /// kind sleeps.
    pub afford: Vec<bool>,
    pub built: Vec<i64>,
    pub asleep: Vec<bool>,
    /// Per `Space::sleep`: the kind takes workers (only those have a sleep button); own
    /// buildings of that kind stand; that kind sleeps now.
    pub sleep_works: Vec<bool>,
    pub sleep_have: Vec<bool>,
    pub sleep_on: Vec<bool>,
    /// Which anchors exist now (`same` is per type: `built`; `high`: such ground exists).
    pub anchors: [bool; N_ANCHORS],
    pub market: bool,
    pub granary: bool,
    /// Room left in the granaries (units of food) and the armouries (weapons).
    pub granary_room: i64,
    pub armory_room: i64,
    /// Per `Space::goods`: room for it in the stockpile (its piles' room, or a lot when a pile
    /// is empty).
    pub pile_room: Vec<i64>,
    /// Per `Space::types`: a building of which a player has one only, and has it (the
    /// marketplace: a second one is ordered and never stands).
    pub one_only: Vec<bool>,
    /// Per `Space::types`: the game refuses every new building of the type now whatever the tile
    /// (a stockpile while too many of the player's stockpile piles are empty).
    pub wall: Vec<bool>,

    // ---- the detail (appended to the observation after the totals above) ----
    /// Per `Space::types`, over all of the player's buildings of its kind: workers needed and
    /// present now; over the recent window (`Window`): looks at their workers, of them walking,
    /// standing at the workplace with nothing to do, and goods delivered; the mean one-way walk
    /// (tiles) of those that walk to something (None: none stands).
    pub need: Vec<i64>,
    pub have: Vec<i64>,
    pub window: Vec<Window>,
    pub walk: Vec<Option<f64>>,
    /// Per `Space::types`: his buildings of the type that have nothing to walk to (no tree,
    /// stone or store stands), of the types `walk` is for.
    pub walk_none: Vec<i64>,
    /// Per type: the largest such gap among its buildings (None: none has a way).
    pub walk_max: Vec<Option<i64>>,
    /// Per anchor but `same` (`PLACE_ANCHORS`): tiles from home (Chebyshev), 3x3 spots free near
    /// it within 10 and 40 tiles (inside home), own buildings within 10 tiles.
    pub anchor_dist: [i64; PLACE_ANCHORS],
    pub free10: [i64; PLACE_ANCHORS],
    pub free40: [i64; PLACE_ANCHORS],
    pub own10: [i64; PLACE_ANCHORS],
    /// Standing trees within 20 and 40 tiles of the home stockpile and of the woodcutter's hut
    /// nearest to it (0 0 with no hut).
    pub trees_home: [i64; 2],
    pub trees_hut: [i64; 2],
    /// Tiles at home: stone, iron, farm ground (oasis or grass) with no building on it.
    pub stone_home: i64,
    pub iron_home: i64,
    pub farm_home: i64,
    /// Ticks the longest-waiting peasant has stood at the campfire; workers (units with a
    /// workplace); of them walking now; on a break at a good or bad thing.
    pub idle_longest: i64,
    pub workers: i64,
    pub walking_now: i64,
    pub on_break: i64,

    // ---- appended after the detail ----
    /// Over the recent window: peasants that came, peasants that left the town from the campfire,
    /// workers gone (a unit with a workplace that is no longer there), the change in people (the
    /// scribe's count) and in gold.
    pub win_arrived: i64,
    pub win_left: i64,
    pub win_lost: i64,
    pub win_people: i64,
    pub win_gold: i64,
    /// Per `Space::types` (its kind): workers gone in the window; buildings with a job open for the
    /// whole window while peasants stood at the campfire all that time.
    pub lost: Vec<i64>,
    pub unstaffed: Vec<i64>,

    // ---- appended last, with `Space::high` only ----
    /// For `high` as `anchor_dist` .. `own10` for the others: tiles from home to its tile (the
    /// high ground's tile nearest to home), free 3x3 spots within 10 and 40 tiles of it (on high
    /// ground: where its builds go, as home is for the others), own buildings within 10 tiles.
    pub high_dist: i64,
    pub high_free10: i64,
    pub high_free40: i64,
    pub high_own10: i64,

    // ---- appended last, with `Space::army` only (army.rs) ----
    /// A mercenary post of the player stands; peasants the recruit command would take now; the
    /// game's people counter (peasants and workers: who could be made recruits once their
    /// buildings sleep); the horse archers the player could hire now (`archers`).
    pub army_post: bool,
    pub army_idle: i64,
    pub army_people: i64,
    pub army_archers: i64,

    // ---- appended last, with `Space::layout` only ----
    /// The gap in force (0..=2); his buildings (records on the map), how many have 3/4 or more of
    /// their footprint's edge against other buildings, how many touch none; his workplaces no worker
    /// can reach (`reached_beside` false); per anchor with a point (`PLACE_ANCHORS`, then `high`)
    /// the walking steps from it to the nearest stockpile and granary (-1: none or unreachable).
    pub gap_now: i64,
    // ---- `Space::hands` only ----
    /// Per type and rule (`hands::WHICH`): a building to delete exists. Per type: the product in
    /// force (index into `hands::products`). The side and reach in force. Per `MORE_ANCHORS`:
    /// dist, free10, free40, own10 (as the placing anchors'), the side of the largest free square
    /// near it (`info::rooms`, with info on).
    pub del_ok: Vec<[bool; 4]>,
    pub make_now: Vec<usize>,
    pub side_now: i64,
    pub reach_now: i64,
    pub more_anchor: [[i64; 5]; 4],
    /// `Space::view`: its inputs, read in `view::names`' order (`view::read`).
    pub view: Vec<f32>,
    pub lay_n: i64,
    pub lay_boxed: i64,
    pub lay_free: i64,
    pub lay_unreached: i64,
    pub walk_pile: [i64; PLACE_ANCHORS + 1],
    pub walk_granary: [i64; PLACE_ANCHORS + 1],

    // ---- appended last, with `Space::wealth` only ----
    /// His goods at the game's selling prices now, in gold (wealth.rs).
    pub wealth_goods: f64,

    // ---- appended last, with `Space::info` only (`info_names`) ----
    /// Per good of `Space::goods`: made, used, bought, sold over the last `INFO_WINDOW` ticks (the
    /// agent's ledger).
    pub flow: Vec<[i64; 4]>,
    /// Food (the granary's four goods) made and eaten over the window.
    pub food_win: [i64; 2],
    /// Gold over the window by the ledger's causes: taxes (made), bribes and other payments (used),
    /// from selling (bought), on buying (sold), on buildings (built).
    pub gold_win: [i64; 5],
    /// Per type of `special_types`: sites left at home (at most `SITES_CAP`).
    pub sites: Vec<i64>,
    /// Standing trees in the home box now, and their change over the window.
    pub trees_reach: i64,
    pub trees_change: i64,
    /// The people the scribe counts (taxes, eating); per tax level the game's popularity for it.
    pub info_people: i64,
    pub tax_pop: Vec<i64>,
    /// Gold a month per 10 people per tax level.
    pub tax_gold10: Vec<i64>,
    /// Food in the granary, how many of its kinds are there.
    pub food: i64,
    pub food_kinds: i64,
    /// The real popularity (1/100 points) and the report's total (points a month).
    pub pop_exact: i64,
    pub pop_total: i64,
    /// His last four moves (not `nothing`), newest first: its kind (`act_kind`) and the time since
    /// in 100s of ticks.
    pub moves: [Option<(&'static str, i64)>; 4],
    /// 100s of ticks since the last build, tax, rations, market move, and since people changed.
    pub since: [Option<i64>; 5],
    /// The second part (`info::More`).
    pub more: super::info::More,

    // ---- appended last, with `Space::ground` only ----
    /// Per `Space::types` (its kind): tiles of stone, iron and farm ground under his buildings
    /// (`under`).
    pub under: Vec<[i64; 3]>,
    /// With `Space::jobs`: (kind, open jobs) of his awake buildings that are short of workers.
    pub open_jobs: Vec<(i64, i64)>,
}

/// The window of the info flows, in ticks.
pub const INFO_WINDOW: i64 = 2400;
/// `sites:T` counts up to this many.
pub const SITES_CAP: i64 = 20;
/// The popularity of rations 0..4 (population.md, measured: the game's table was not read).
pub const RATION_POP: [i64; 5] = [-8, -4, 0, 4, 8];

/// Types that need special ground: quarry (stone), iron mine (iron), the four farms (oasis or
/// grass). Index: the ground.
pub fn need(ty: i32) -> Option<usize> {
    match ty {
        56 => Some(0),
        90 => Some(1),
        70..=73 => Some(2),
        _ => None,
    }
}

/// The types of the space that need special ground (`need`), by index in `Space::types`.
pub fn special_types(s: &Space) -> Vec<usize> {
    (0..s.types.len()).filter(|&i| need(s.types[i].0).is_some()).collect()
}

/// A move's kind, as the tree's (`Tree::of`): nothing, build, tax, rations, market buy, market
/// sell, sleep, gap.
pub fn act_kind(a: Act) -> &'static str {
    match a {
        Act::Nothing => "nothing",
        Act::Build { .. } => "build",
        Act::Tax(_) => "tax",
        Act::Rations(_) => "rations",
        Act::Market { sell: false, .. } => "market buy",
        Act::Market { sell: true, .. } => "market sell",
        Act::Sleep { .. } => "sleep",
        Act::Gap(_) => "gap",
        Act::Delete { .. } => "delete",
        Act::Make { .. } => "make",
        Act::Side(_) => "side",
        Act::Reach(_) => "reach",
    }
}

/// The kinds a move may be of in this list, in the tree's order, without `nothing`.
pub fn move_kinds(s: &Space) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for a in actions(s) {
        let k = act_kind(a);
        if k != "nothing" && !v.contains(&k) {
            v.push(k);
        }
    }
    v
}

/// The move kinds the info inputs name (those of the list without `policy hands`: its kinds get
/// their own inputs, with the hands', so that info's stay where they were).
pub fn info_kinds(s: &Space) -> Vec<&'static str> {
    if s.hands {
        move_kinds(&Space { hands: false, ..s.clone() })
    } else {
        move_kinds(s)
    }
}

/// The kinds `policy hands` adds (delete, make, side, reach: those of its moves).
pub fn hands_kinds(s: &Space) -> Vec<&'static str> {
    let old = info_kinds(s);
    move_kinds(s).into_iter().filter(|k| !old.contains(k)).collect()
}

/// The info inputs' names, in order (`Space::info`; the score ones also need `Space::wealth`).
pub fn info_names(s: &Space) -> Vec<String> {
    let mut v = Vec::new();
    for what in ["made", "used", "bought", "sold"] {
        v.extend(s.goods.iter().map(|g| format!("{what}:{}", g.0)));
    }
    v.extend(["food_made_win", "food_eaten_win", "food_net_win", "gold_tax_win", "gold_bribe_win", "gold_sold_win", "gold_spent_buy_win", "gold_spent_build_win"].iter().map(|n| n.to_string()));
    let special = special_types(s);
    v.extend(special.iter().map(|&i| format!("sites:{}", s.types[i].0)));
    v.extend(special.iter().map(|&i| format!("sites_used:{}", s.types[i].0)));
    v.extend(["trees_reach", "trees_change_win"].iter().map(|n| n.to_string()));
    v.extend((0..TAX_LEVELS).map(|l| format!("taxpop:{l}")));
    v.extend((0..TAX_LEVELS).map(|l| format!("taxgold:{l}")));
    v.extend((0..RATION_LEVELS).map(|l| format!("ratpop:{l}")));
    v.extend((0..RATION_LEVELS).map(|l| format!("ratmonths:{l}")));
    v.extend(["pop_target", "pop_step"].iter().map(|n| n.to_string()));
    let kinds = info_kinds(s);
    for k in 1..=4 {
        v.extend(kinds.iter().map(|kind| format!("move{k}:{kind}")));
        v.push(format!("move{k}:ago"));
    }
    v.extend(["since_build", "since_tax", "since_rations", "since_market", "since_people_change"].iter().map(|n| n.to_string()));
    if s.wealth {
        v.extend(["score:people", "score:wealth", "score:wealth_log", "score:now"].iter().map(|n| n.to_string()));
    }
    v
}

/// The info inputs' values (see `info_names` and `observe`'s doc for the scales).
pub fn info_values(s: &Space, t: &Town) -> Vec<f32> {
    let mut v = Vec::new();
    let flow = |g: usize, k: usize| t.flow.get(g).map_or(0, |f| f[k]);
    for k in 0..4 {
        v.extend((0..s.goods.len()).map(|g| slog(flow(g, k), 1000.0)));
    }
    v.push(slog(t.food_win[0], 1000.0));
    v.push(slog(t.food_win[1], 1000.0));
    v.push(slog(t.food_win[0] - t.food_win[1], 1000.0));
    v.extend(t.gold_win.iter().map(|&g| slog(g, 10000.0)));
    let special = special_types(s);
    let sites = |j: usize| t.sites.get(j).copied().unwrap_or(0);
    v.extend((0..special.len()).map(|j| sites(j).min(SITES_CAP) as f32 / SITES_CAP as f32));
    v.extend(special.iter().enumerate().map(|(j, &i)| {
        let b = t.built.get(i).copied().unwrap_or(0);
        if b + sites(j) > 0 {
            b as f32 / (b + sites(j)) as f32
        } else {
            0.0
        }
    }));
    v.push(slog(t.trees_reach, 200.0));
    v.push(slog(t.trees_change, 50.0));
    let p = t.info_people.max(0);
    v.extend((0..TAX_LEVELS as usize).map(|l| t.tax_pop.get(l).copied().unwrap_or(0) as f32 / 24.0));
    v.extend((0..TAX_LEVELS as usize).map(|l| (t.tax_gold10.get(l).copied().unwrap_or(0) * p) as f32 / 10.0 / 1000.0));
    v.extend((0..RATION_LEVELS as usize).map(|l| {
        let variety = if l >= 2 { (t.food_kinds - 1).clamp(0, 3) } else { 0 };
        (if t.food > 0 { RATION_POP[l] + variety } else { -8 }) as f32 / 8.0
    }));
    v.extend((0..RATION_LEVELS as usize).map(|l| {
        // One food every 5000 / (l/2 * P) ticks (food.md): 0.08 * l * P a month.
        if l == 0 || p == 0 {
            1.0
        } else {
            let months = t.food as f64 / (0.08 * l as f64 * p as f64);
            ((months.ln_1p() / 120f64.ln_1p()) as f32).min(1.0)
        }
    }));
    v.push(((t.pop_exact as f64 / 100.0 + t.pop_total as f64).clamp(0.0, 100.0) / 100.0) as f32);
    v.push((t.pop_total as f32 / 40.0).clamp(-1.0, 1.0));
    let kinds = info_kinds(s);
    for m in &t.moves {
        v.extend(kinds.iter().map(|k| (m.map(|m| m.0) == Some(*k)) as u8 as f32));
        v.push(m.map_or(1.0, |m| (m.1 as f32 / 20.0).min(1.0)));
    }
    v.extend(t.since.iter().map(|d| d.map_or(1.0, |d| (d as f32 / 50.0).min(1.0))));
    if s.wealth {
        let people = t.people.clamp(0, 300) as f64 / 300.0;
        let w = t.gold as f64 + t.wealth_goods;
        let sw = w / 13017.0;
        v.push(people as f32);
        v.push(sw as f32);
        v.push(((w.max(0.0)).ln_1p() / 100000f64.ln_1p()) as f32);
        v.push((sw.max(0.0) * people).sqrt() as f32);
    }
    v
}

/// Horse archers the player could hire now: as many as there are people who could be made
/// recruits (peasants and workers), gold for at `price` each and room under the troop cap; 0
/// without a mercenary post. (army.rs reads the parts.)
pub fn archers(post: bool, people: i64, gold: i64, price: i64, room: i64) -> i64 {
    if !post || price <= 0 {
        return 0;
    }
    people.min(gold.max(0) / price).min(room).max(0)
}

/// The anchors that have a place of their own (all but `same`, whose place is per type).
pub const PLACE_ANCHORS: usize = 7;

/// One kind's worker counts over the recent window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Window {
    pub looks: i64,
    pub walking: i64,
    pub waiting: i64,
    pub delivered: i64,
    /// (Read by `policy view` only.) Looks walking with goods in hand, tiles walked, deliveries,
    /// goods carried to the stores at them.
    pub loaded: i64,
    pub tiles: i64,
    pub trips: i64,
    pub brought: i64,
}

/// Where a bought good is stored: food in a granary, weapons and armour in an armoury, the rest
/// in the stockpile (the game's good ids).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Store {
    Stockpile,
    Granary,
    Armory,
}

pub fn store_of(good: u32) -> Store {
    match good {
        10..=13 => Store::Granary,
        17..=24 => Store::Armory,
        _ => Store::Stockpile,
    }
}

/// What may be chosen now. A build: its cost is in the stores and its anchor exists (whether a
/// tile is free near it is found out when it is chosen). Tax and rations: not the level in
/// force. Market: a marketplace stands; buying N batches needs N times the price of a batch in
/// gold and room for a batch (5) where the good is kept: the stockpile, a granary (food) or an
/// armoury (weapons) (with no room the order moves nothing); selling N batches needs 5N of the
/// good (one batch: at least one; the game sells what there is under 5). A build of a type a
/// player has one of at most (`one_only`) is not allowed once it stands, nor one the game refuses
/// everywhere now (`wall`). (Builds whose search is known to find no tile are taken out after
/// this: `Failures`.) Sleep on / off: a building of that kind stands and is in the other state.
pub fn mask(acts: &[Act], t: &Town) -> Vec<bool> {
    acts.iter()
        .map(|&a| match a {
            Act::Nothing => true,
            Act::Build { t: ty, anchor } => {
                t.afford.get(ty).copied().unwrap_or(false)
                    && !t.one_only.get(ty).copied().unwrap_or(false)
                    && !t.wall.get(ty).copied().unwrap_or(false)
                    && if anchor == A_SAME { t.built.get(ty).is_some_and(|&n| n > 0) } else { t.anchors[anchor] }
            }
            Act::Tax(l) => l as i64 != t.tax,
            Act::Rations(l) => l as i64 != t.rations,
            Act::Market { sell, g, n } => {
                t.market
                    && if sell {
                        t.stock.get(g).is_some_and(|&s| s >= if n == 1 { 1 } else { 5 * n })
                    } else {
                        let room = match t.goods.get(g).map(|&id| store_of(id)) {
                            Some(Store::Granary) => t.granary_room >= 5,
                            Some(Store::Armory) => t.armory_room >= 5,
                            _ => t.pile_room.get(g).is_some_and(|&r| r >= 5),
                        };
                        room && t.buy5.get(g).is_some_and(|&p| p > 0 && t.gold >= p * n)
                    }
            }
            Act::Sleep { k, on } => {
                t.sleep_works.get(k).copied().unwrap_or(false)
                    && t.sleep_have.get(k).copied().unwrap_or(false)
                    && t.sleep_on.get(k).copied().unwrap_or(false) != on
            }
            Act::Gap(n) => n as i64 != t.gap_now,
            Act::Delete { t: ty, which } => t.del_ok.get(ty).is_some_and(|d| d[which]),
            Act::Make { t: ty, p } => t.make_now.get(ty).is_some_and(|&now| now != p),
            Act::Side(n) => n as i64 != t.side_now,
            Act::Reach(n) => n as i64 != t.reach_now,
        })
        .collect()
}

/// The observation's names, in order.
pub fn obs_names(s: &Space) -> Vec<String> {
    let mut v: Vec<String> = [
        "tick", "gold", "people", "housing", "beds", "idle", "popularity", "pop_food", "pop_tax", "pop_crowding", "pop_fear",
        "pop_religion", "pop_ale", "tax", "rations", "work_speed", "food_months", "jobs", "jobs_open",
    ]
    .iter()
    .map(|n| n.to_string())
    .collect();
    v.extend(s.goods.iter().map(|g| format!("stock:{}", g.0)));
    v.extend(s.types.iter().map(|t| format!("built:{}", t.0)));
    v.extend(s.types.iter().map(|t| format!("asleep:{}", t.0)));
    v.extend(s.goods.iter().map(|g| format!("buy:{}", g.0)));
    v.extend(s.goods.iter().map(|g| format!("sell:{}", g.0)));
    v.push("has_market".into());
    v.push("has_granary".into());
    // The detail, after the totals (their order is unchanged).
    for what in ["need", "staffed", "walking", "waiting", "delivered", "walk"] {
        v.extend(s.types.iter().map(|t| format!("{what}:{}", t.0)));
    }
    for what in ["anchor", "dist", "free10", "free40", "own10"] {
        v.extend(ANCHORS[..PLACE_ANCHORS].iter().map(|a| format!("{what}:{a}")));
    }
    v.extend(
        ["trees20:stockpile", "trees40:stockpile", "trees20:hut", "trees40:hut", "stone_home", "iron_home", "farm_home", "idle_longest", "workers", "walking_now", "on_break"]
            .iter()
            .map(|n| n.to_string()),
    );
    // Appended after the detail (its order is unchanged).
    v.extend(["arrived_win", "left_win", "lost_win", "people_change_win", "gold_change_win", "food_months_log"].iter().map(|n| n.to_string()));
    for what in ["lost", "unstaffed", "built_log", "need_log"] {
        v.extend(s.types.iter().map(|t| format!("{what}:{}", t.0)));
    }
    if s.has_high() {
        v.extend(["anchor", "dist", "free10", "free40", "own10"].iter().map(|what| format!("{what}:{}", ANCHORS[A_HIGH])));
    }
    if s.army {
        v.extend(["army:post", "army:idle", "army:people", "army:archers"].iter().map(|n| n.to_string()));
    }
    if s.layout {
        v.extend(["gap:now", "layout:boxed", "layout:free", "layout:unreached"].iter().map(|n| n.to_string()));
        for a in layout_anchors(s) {
            v.push(format!("walk:{}:stockpile", ANCHORS[a]));
            v.push(format!("walk:{}:granary", ANCHORS[a]));
        }
    }
    if s.wealth {
        v.push("wealth:goods".to_string());
    }
    if s.info {
        let s0 = Space { info: false, hands: false, view: false, ground: false, ..s.clone() };
        v.retain(|n| super::info::keep_legacy(&s0, n));
        v.extend(info_names(s));
        v.extend(super::info::names(s));
    }
    if s.hands {
        v.extend(hands_names(s));
    }
    if s.view {
        v.extend(super::view::names(s));
    }
    if s.ground {
        v.extend(ground_names(s));
    }
    if s.jobs {
        v.extend(jobs_names(s));
    }
    if s.v9 {
        v = super::v9::names(s, v);
    }
    v
}

/// The inputs of `policy hands on`: per workshop type and product, whether it is the one in
/// force; the side and the reach in force (one-hot); per anchor of `MORE_ANCHORS` the inputs every
/// placing anchor has (`anchor`, `dist`, `free10`, `free40`, `own10`; with info on also `own10_log`,
/// `room`, `fit`).
pub fn hands_names(s: &Space) -> Vec<String> {
    let mut v = Vec::new();
    for (t, ty) in s.types.iter().enumerate() {
        for p in 0..crate::hands::products(ty.1).len() {
            let a = text(s, Act::Make { t, p });
            v.push(format!("makes:{}:{}", ty.0, a.rsplit(' ').next().unwrap_or("")));
        }
    }
    v.extend(SIDES.iter().map(|x| format!("side:{x}")));
    v.extend(REACHES.iter().map(|x| format!("reach:{}", x.0)));
    if s.info {
        // (Info's memory and `canmove` for the kinds of these moves.)
        let kinds = hands_kinds(s);
        for k in 1..=4 {
            v.extend(kinds.iter().map(|kind| format!("move{k}:{kind}")));
        }
        v.extend(kinds.iter().map(|kind| format!("canmove:{kind}")));
    }
    for &a in &MORE_ANCHORS {
        v.extend(["anchor", "dist", "free10", "free40", "own10"].iter().map(|w| format!("{w}:{}", ANCHORS[a])));
        if s.info {
            v.push(format!("own10_log:{}", ANCHORS[a]));
            v.push(format!("room:{}", ANCHORS[a]));
            v.extend(super::info::fit_sizes(s).iter().map(|z| format!("fit:{}:{z}", ANCHORS[a])));
        }
    }
    v
}

pub fn hands_values(s: &Space, t: &Town) -> Vec<f32> {
    let per = |x: i64, d: f64| (x as f64 / d) as f32;
    let mut v = Vec::new();
    for (i, ty) in s.types.iter().enumerate() {
        for p in 0..crate::hands::products(ty.1).len() {
            v.push((t.make_now.get(i).copied().unwrap_or(0) == p) as u8 as f32);
        }
    }
    v.extend((0..SIDES.len() as i64).map(|k| (k == t.side_now) as u8 as f32));
    v.extend((0..REACHES.len() as i64).map(|k| (k == t.reach_now) as u8 as f32));
    if s.info {
        let kinds = hands_kinds(s);
        for m in &t.moves {
            v.extend(kinds.iter().map(|k| (m.map(|m| m.0) == Some(*k)) as u8 as f32));
        }
        let all = move_kinds(s);
        v.extend(kinds.iter().map(|k| all.iter().position(|x| x == k).and_then(|i| t.more.can_kind.get(i)).copied().unwrap_or(false) as u8 as f32));
    }
    for (k, &a) in MORE_ANCHORS.iter().enumerate() {
        let m = t.more_anchor[k];
        v.push(t.anchors[a] as u8 as f32);
        v.push(per(m[0], 100.0));
        v.push(per(m[1], 441.0));
        v.push(per(m[2], 6561.0));
        v.push(per(m[3], 50.0));
        if s.info {
            v.push(slog(m[3], 200.0));
            v.push(slog(m[4], 20.0));
            v.extend(super::info::fit_sizes(s).iter().map(|&z| (m[4] >= z as i64) as u8 as f32));
        }
    }
    v
}

/// `under`'s grounds, in its order, as the inputs name them, and their log caps (`slog`): a full
/// quarry holds 36 stone tiles, a full iron mine 16 iron tiles, a farm 81 or 100 farm tiles.
pub const UNDER: [&str; 3] = ["under_stone", "under_iron", "under_farm"];
pub const UNDER_CAPS: [f64; 3] = [500.0, 500.0, 2000.0];

/// The inputs of `policy ground on`: per ground of `UNDER`, per type (in `Space::types`' order):
/// `under_stone:T`, then `under_iron:T`, then `under_farm:T`.
/// The order in which the game gives waiting peasants to empty jobs, by building kind (measured:
/// atlas/mechanics/raw_materials.md, "Which empty job gets the next peasant"). Every open job of
/// an earlier kind is filled before any of a later one; where a building was placed, and when,
/// does not matter. Measured one job at a time: apple orchard, hunter, dairy farm, wheat farm,
/// bakery, mill, woodcutter, quarry, ox tether, iron mine, fletcher, blacksmith, poleturner,
/// armourer, tanner, water pot, well, hops farm, brewery, inn. A kind not listed comes after all
/// of these (the apothecary and the chapel do, in no fixed order between them; the church, the
/// cathedral, the cesspit and the dancing bear were not measured).
pub const JOB_ORDER: [i64; 20] = [32, 7, 33, 30, 17, 34, 3, 20, 4, 5, 12, 13, 14, 15, 16, 70, 27, 31, 18, 22];

/// The tick of each 200 at which the game gives the peasants at the campfire to open jobs
/// (measured, mech/staff_moment.py: the building's worker count rises on the next tick, the
/// peasant's unit turns into the worker at 130; the same under every start and seed tried).
pub const STAFF_AT: i64 = 96;

/// Jobs the game leaves open: a staffing check passed, the job was open before it and is still
/// open, and peasants are still free. Seen in replayed games as workplaces no peasant can walk
/// to (mech/staff_check.py: with these left out a check fills min(ready, open jobs) in 97% of
/// 2,156 checks, without in 84%). Told from what happened, not from a path search. A job
/// counts until its building gets the worker, sleeps or goes.
#[derive(Default)]
pub struct Stuck {
    prev_tick: i64,
    prev_open: Vec<(i64, i64)>,
    pub jobs: std::collections::BTreeMap<i64, i64>,
}

impl Stuck {
    /// `open`: (building stamp, open jobs) of the awake buildings now; `ready`: the peasants a
    /// check would take now.
    pub fn note(&mut self, tick: i64, ready: i64, open: &[(i64, i64)]) {
        let now: std::collections::BTreeMap<i64, i64> = open.iter().copied().collect();
        let check = tick - (tick - STAFF_AT).rem_euclid(200);
        // (A building must stand 3 ticks before a check to take part in it: mech/staff_late.py.)
        if self.prev_tick > 0 && self.prev_tick <= check - 3 && ready > 0 {
            self.jobs = self.prev_open.iter().filter_map(|&(b, n)| now.get(&b).map(|&m| (b, n.min(m)))).collect();
        } else {
            self.jobs = self.jobs.iter().filter_map(|(&b, &n)| now.get(&b).map(|&m| (b, n.min(m)))).collect();
        }
        (self.prev_tick, self.prev_open) = (tick, open.to_vec());
    }

    pub fn of(&self, building: i64) -> i64 {
        self.jobs.get(&building).copied().unwrap_or(0)
    }
}

/// Open jobs (of awake buildings) the game fills before a new job of each kind: (in the kinds
/// before it in `JOB_ORDER`, in its own kind). Kinds not in the order: nothing is known between
/// two of them.
pub fn queue(kinds: &[i64], open: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let rank = |k: i64| JOB_ORDER.iter().position(|&o| o == k).unwrap_or(JOB_ORDER.len());
    kinds.iter().map(|&k| (open.iter().filter(|o| rank(o.0) < rank(k)).map(|o| o.1).sum(), open.iter().filter(|o| o.0 == k).map(|o| o.1).sum())).collect()
}

/// How many of the waiting peasants' worth of jobs the game fills before a new job of each kind:
/// per kind of `kinds`, the open jobs (of awake buildings: `open` = (kind, jobs)) of the kinds
/// before it in `JOB_ORDER`, and of its own (counted as before a new building's: not measured).
/// Between two kinds that are not listed nothing is known: neither counts for the other.
pub fn ahead(kinds: &[i64], open: &[(i64, i64)]) -> Vec<i64> {
    let rank = |k: i64| JOB_ORDER.iter().position(|&o| o == k).unwrap_or(JOB_ORDER.len());
    kinds.iter().map(|&k| open.iter().filter(|o| rank(o.0) < rank(k) || o.0 == k).map(|o| o.1).sum()).collect()
}

/// Open jobs counted to this many (`slog`).
pub const AHEAD_CAP: f64 = 60.0;

/// The inputs of `policy jobs on`: per type that takes workers (`info::work_types`), `ahead:T` =
/// the open jobs the game fills before a new one of its kind, and `unfilled:T` = how many of those
/// the peasants now waiting cannot fill (0: a new one would get a worker at the next check, as far
/// as the waiting peasants go).
pub fn jobs_names(s: &Space) -> Vec<String> {
    let wt = super::info::work_types(s);
    ["ahead", "unfilled"].iter().flat_map(|what| wt.iter().map(move |&i| format!("{what}:{}", s.types[i].0))).collect()
}

pub fn jobs_values(s: &Space, t: &Town) -> Vec<f32> {
    let kinds: Vec<i64> = super::info::work_types(s).iter().map(|&i| s.types[i].1).collect();
    let a = ahead(&kinds, &t.open_jobs);
    let mut v: Vec<f32> = a.iter().map(|&n| slog(n, AHEAD_CAP)).collect();
    v.extend(a.iter().map(|&n| slog((n - t.idle).max(0), AHEAD_CAP)));
    v
}

pub fn ground_names(s: &Space) -> Vec<String> {
    UNDER.iter().flat_map(|what| s.types.iter().map(move |t| format!("{what}:{}", t.0))).collect()
}

pub fn ground_values(s: &Space, t: &Town) -> Vec<f32> {
    (0..UNDER.len()).flat_map(|k| (0..s.types.len()).map(move |i| slog(t.under.get(i).map_or(0, |u| u[k]), UNDER_CAPS[k]))).collect()
}

/// The farm types' footprints (wheat, hops, apples, dairy): the side of the square the farm takes
/// from its record's tile, the footprint's top-left (minimum) corner. Its field tiles carry no
/// building record on the map, only its hut's 3x3 at that corner does (atlas/mechanics/map.md:
/// wheat and hops 9x9, dairy 10x10, the orchard 10x10 though the game checks 11x11 for it).
pub fn farm_side(ty: i32) -> Option<i32> {
    match ty {
        70 | 71 => Some(9),
        72 | 73 => Some(10),
        _ => None,
    }
}

/// Per type of `s` (its kind, as `Town::built`): the tiles of stone, iron and farm ground (as
/// `UNDER`) under the player's buildings of that kind. `recs`: his building records (id, kind, x,
/// y); `at(x, y)`: off the map None, else the record on the tile (0 none) and whether the tile is
/// stone, iron, farm ground. A building's tiles are those the map gives its record, looked for
/// within its side less one of its tile on both axes (the side: `Space::sizes`, the largest of
/// the types of its kind): so a stockpile's four piles (records of their own) leave out the lane
/// between them, a quarry its stone pile (another kind), and a garden counts its own tiles
/// whichever of its kind's sizes it is. A farm's (`farm_side`) are its square from its tile, when
/// its hut is on the map there.
pub fn under(s: &Space, recs: &[(i64, i64, i32, i32)], at: impl Fn(i32, i32) -> Option<(i64, [bool; 3])>) -> Vec<[i64; 3]> {
    let mut by_kind: std::collections::BTreeMap<i64, [i64; 3]> = Default::default();
    for &(id, kind, x, y) in recs {
        let (mut farm, mut side) = (None, 0);
        for (i, ty) in s.types.iter().enumerate().filter(|(_, ty)| ty.1 == kind) {
            farm = farm.or(farm_side(ty.0));
            side = side.max(s.sizes.get(i).copied().unwrap_or(1).max(1));
        }
        if side == 0 {
            continue;
        }
        let n = by_kind.entry(kind).or_default();
        let mut add = |g: [bool; 3]| {
            for k in 0..3 {
                n[k] += g[k] as i64;
            }
        };
        match farm {
            Some(f) => {
                if at(x, y).is_some_and(|a| a.0 == id) {
                    for v in y..y + f {
                        for u in x..x + f {
                            if let Some((_, g)) = at(u, v) {
                                add(g);
                            }
                        }
                    }
                }
            }
            None => {
                for v in y - side + 1..y + side {
                    for u in x - side + 1..x + side {
                        if let Some((b, g)) = at(u, v) {
                            if b == id {
                                add(g);
                            }
                        }
                    }
                }
            }
        }
    }
    s.types.iter().map(|t| by_kind.get(&t.1).copied().unwrap_or_default()).collect()
}

/// The anchors the layout's walking inputs are for: those with a point of their own
/// (`PLACE_ANCHORS`: not `same`), then `high` when it is on.
pub fn layout_anchors(s: &Space) -> Vec<usize> {
    let mut v: Vec<usize> = (0..PLACE_ANCHORS).collect();
    if s.has_high() {
        v.push(A_HIGH);
    }
    v
}

/// The slot of an anchor in `Town::walk_pile` / `walk_granary` (`high`: the last).
pub fn walk_slot(anchor: usize) -> usize {
    if anchor == A_HIGH {
        PLACE_ANCHORS
    } else {
        anchor
    }
}

/// ln(1 + |x|) / ln(1 + cap), with x's sign: 0..1 for 0..cap, growing slowly past it.
pub fn slog(x: i64, cap: f64) -> f32 {
    let v = (x.unsigned_abs() as f64).ln_1p() / cap.ln_1p();
    (if x < 0 { -v } else { v }) as f32
}

/// The observation (see `obs_names`), each number scaled to about 0..1 (lines of the popularity
/// report about -1..1). The scales: tick / 24000; gold log-scaled to 20000; people, housing /
/// 300; beds, idle, open jobs / 50; popularity / 100; report lines / 24; tax / 11; rations / 4;
/// work speed / 200; food months (x10) / 600 (at most 1); jobs / 300; goods log-scaled to 1000;
/// buildings of a type / 20; asleep 0 / 1; prices (for 5) / 1000; marketplace, granary 0 / 1.
///
/// The detail after them: per type, workers needed / 50, present / needed, of the window's looks
/// at its workers the share walking and the share waiting with nothing to do, goods delivered in
/// the window log-scaled to 200, the mean walk / 100 tiles (0: none); per anchor but `same`, 0 / 1
/// it exists, tiles from home / 100, free 3x3 spots within 10 / 441 and within 40 / 6561, own
/// buildings within 10 / 50; trees log-scaled to 500; stone and iron tiles log-scaled to 2000,
/// farm tiles to 10000; the longest campfire wait log-scaled to 6400 ticks; workers / 300; of
/// them walking now and on a break, as shares (0 with no workers).
///
/// Appended after that: the window's peasants come, peasants gone from the campfire, workers gone
/// and the change in people, each / 20 (signed), the change in gold / 1000 (signed); food months
/// (x10) log-scaled to 6000 (the old one stops at 60 months); per type workers gone in the window
/// log-scaled to 20, buildings unstaffed (see `Town::unstaffed`) to 200, buildings to 200 and
/// workers needed to 400 (the old `built` / 20 and `need` / 50 are linear: they do not stop but
/// pass 1 at 20 buildings and 50 workers).
///
/// Last, with `Space::high`: `high` as the other anchors (exists, tiles from home / 100, free
/// spots within 10 / 441 and 40 / 6561, own buildings within 10 / 50). After them, with
/// `Space::army`: a mercenary post stands 0 / 1, the peasants the recruit command would take / 1000,
/// the people counter (peasants and workers) / 1000, the horse archers the player could hire / 1000
/// (linear: x 1000 gives the counts back). After them, with `Space::layout`: the gap in force / 2
/// (0, 0.5, 1); the share of his buildings with 3/4 or more of their edge against other buildings
/// (`edges`) and the share touching none; his workplaces no worker can reach (`reached_beside`)
/// / 10, at most 1; then per anchor with a point (keep, stockpile, granary, trees, stone, iron,
/// last; then high when on) the walking steps to the nearest stockpile and to the nearest granary
/// (`walk_input`: / 200, at most 1; 1 when there is none or no way). Last, with `Space::wealth`:
/// his goods at the game's selling prices / 100000, linear and not capped (x 100000 gives the gold
/// value back, to f32's precision). Last, with `Space::info`: `info_names` / `info_values` (the
/// scales are in the help of `policy info`). After the hands' and the view's, with
/// `Space::ground`: per type the stone and iron tiles under his buildings log-scaled to 500, the
/// farm tiles to 2000 (`under`, `UNDER_CAPS`).
pub fn observe(s: &Space, t: &Town) -> Vec<f32> {
    let mut v = Vec::with_capacity(19 + 4 * s.goods.len() + 2 * s.types.len() + 2);
    let per = |x: i64, d: f64| (x as f64 / d) as f32;
    v.push(per(t.tick, 24000.0));
    v.push(slog(t.gold, 20000.0));
    v.push(per(t.people, 300.0));
    v.push(per(t.housing, 300.0));
    v.push(per(t.housing - t.people, 50.0));
    v.push(per(t.idle, 50.0));
    v.push(per(t.popularity, 100.0));
    for x in t.lines {
        v.push(per(x, 24.0));
    }
    v.push(per(t.tax, 11.0));
    v.push(per(t.rations, 4.0));
    v.push(per(t.work_speed, 200.0));
    v.push(per(t.food_months.clamp(0, 600), 600.0));
    v.push(per(t.jobs, 300.0));
    v.push(per(t.jobs_open, 50.0));
    let at = |xs: &Vec<i64>, i: usize| xs.get(i).copied().unwrap_or(0);
    for g in 0..s.goods.len() {
        v.push(slog(at(&t.stock, g), 1000.0));
    }
    for i in 0..s.types.len() {
        v.push(per(at(&t.built, i), 20.0));
    }
    for i in 0..s.types.len() {
        v.push(t.asleep.get(i).copied().unwrap_or(false) as u8 as f32);
    }
    for g in 0..s.goods.len() {
        v.push(per(at(&t.buy5, g), 1000.0));
    }
    for g in 0..s.goods.len() {
        v.push(per(at(&t.sell5, g), 1000.0));
    }
    v.push(t.market as u8 as f32);
    v.push(t.granary as u8 as f32);
    // ---- the detail ----
    let share = |a: i64, b: i64| if b > 0 { (a as f64 / b as f64) as f32 } else { 0.0 };
    let n = s.types.len();
    let win = |i: usize| t.window.get(i).copied().unwrap_or_default();
    v.extend((0..n).map(|i| per(at(&t.need, i), 50.0)));
    v.extend((0..n).map(|i| share(at(&t.have, i), at(&t.need, i))));
    v.extend((0..n).map(|i| share(win(i).walking, win(i).looks)));
    v.extend((0..n).map(|i| share(win(i).waiting, win(i).looks)));
    v.extend((0..n).map(|i| slog(win(i).delivered, 200.0)));
    v.extend((0..n).map(|i| t.walk.get(i).copied().flatten().map_or(0.0, |w| (w / 100.0) as f32)));
    v.extend((0..PLACE_ANCHORS).map(|a| t.anchors[a] as u8 as f32));
    v.extend(t.anchor_dist.iter().map(|&d| per(d, 100.0)));
    v.extend(t.free10.iter().map(|&c| per(c, 441.0)));
    v.extend(t.free40.iter().map(|&c| per(c, 6561.0)));
    v.extend(t.own10.iter().map(|&c| per(c, 50.0)));
    for c in t.trees_home.iter().chain(&t.trees_hut) {
        v.push(slog(*c, 500.0));
    }
    v.push(slog(t.stone_home, 2000.0));
    v.push(slog(t.iron_home, 2000.0));
    v.push(slog(t.farm_home, 10000.0));
    v.push(slog(t.idle_longest, 6400.0));
    v.push(per(t.workers, 300.0));
    v.push(share(t.walking_now, t.workers));
    v.push(share(t.on_break, t.workers));
    // ---- appended: the window's people and gold, losses, unsaturated counts ----
    v.push(per(t.win_arrived, 20.0));
    v.push(per(t.win_left, 20.0));
    v.push(per(t.win_lost, 20.0));
    v.push(per(t.win_people, 20.0));
    v.push(per(t.win_gold, 1000.0));
    v.push(slog(t.food_months.clamp(0, 9999), 6000.0));
    v.extend((0..n).map(|i| slog(at(&t.lost, i), 20.0)));
    v.extend((0..n).map(|i| slog(at(&t.unstaffed, i), 200.0)));
    v.extend((0..n).map(|i| slog(at(&t.built, i), 200.0)));
    v.extend((0..n).map(|i| slog(at(&t.need, i), 400.0)));
    if s.has_high() {
        v.push(t.anchors[A_HIGH] as u8 as f32);
        v.push(per(t.high_dist, 100.0));
        v.push(per(t.high_free10, 441.0));
        v.push(per(t.high_free40, 6561.0));
        v.push(per(t.high_own10, 50.0));
    }
    if s.army {
        v.push(t.army_post as u8 as f32);
        v.push(per(t.army_idle, 1000.0));
        v.push(per(t.army_people, 1000.0));
        v.push(per(t.army_archers, 1000.0));
    }
    if s.layout {
        let share = |a: i64| if t.lay_n > 0 { (a as f64 / t.lay_n as f64) as f32 } else { 0.0 };
        v.push(per(t.gap_now, 2.0));
        v.push(share(t.lay_boxed));
        v.push(share(t.lay_free));
        v.push(per(t.lay_unreached, 10.0).min(1.0));
        for a in layout_anchors(s) {
            v.push(walk_input(t.walk_pile[walk_slot(a)]));
            v.push(walk_input(t.walk_granary[walk_slot(a)]));
        }
    }
    if s.wealth {
        v.push((t.wealth_goods / 100000.0) as f32);
    }
    if s.info {
        let keep: Vec<bool> = obs_names(&Space { info: false, hands: false, view: false, ground: false, v9: false, ..s.clone() }).iter().map(|n| super::info::keep_legacy(s, n)).collect();
        let mut k = keep.iter();
        v.retain(|_| *k.next().unwrap_or(&true));
        v.extend(info_values(s, t));
        v.extend(super::info::values(s, t));
    }
    if s.hands {
        v.extend(hands_values(s, t));
    }
    if s.view {
        v.extend(super::view::values(s, t));
    }
    if s.ground {
        v.extend(ground_values(s, t));
    }
    if s.jobs {
        v.extend(jobs_values(s, t));
    }
    if s.v9 {
        let legacy = obs_names(&Space { v9: false, ..s.clone() });
        v = super::v9::values(s, t, &legacy, v);
    }
    v
}

/// FNV-1a over the observation names and the action texts (one per line): weights and records
/// carry it, so a file made for another action list is refused.
pub fn spec_hash(names: &[String], acts: &[String]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for s in names.iter().chain(std::iter::once(&"--".to_string())).chain(acts.iter()) {
        for b in s.bytes().chain(std::iter::once(b'\n')) {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    h
}

// ---- builds known to find no tile ----

/// Ticks after which a remembered failed search is forgotten (and the build offered again): the
/// ground can open without any building of the player's changing (trees felled, a tile reserved
/// by an order that never stood freed, a walker stepping off).
pub const FORGET_AFTER: i64 = 1200;

/// A failed search from one start is taken to hold for a start up to this many tiles away (on
/// either axis): the search covered the box `NEAR` tiles round the old start, and a box round a
/// start this close lies over 80% inside it (what it adds is the outer strips of its box, 33..40
/// tiles from the start). Without it the `last`
/// anchor, which moves with almost every decision, forgot each failure at once.
pub const MOVED_WITHIN: i32 = 8;

/// What a failed search's answer depended on, as far as the agent tracks it: where it started
/// (the anchor's tile moved into home; None for a type placed only beside its own kind, whose
/// search does not depend on the anchor), how many of the player's buildings had gone (a removal
/// frees ground; a placement only takes it), and for a type placed beside its own kind how many of
/// that kind stood (a new one opens new places beside it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailKey {
    pub from: Option<(i32, i32)>,
    pub gone: u64,
    pub kin: i64,
}

/// Failed searches by (type index, anchor; None: every anchor), with their key and tick.
#[derive(Clone, Debug, Default)]
pub struct Failures {
    map: std::collections::BTreeMap<(usize, Option<usize>), (FailKey, i64)>,
}

impl Failures {
    pub fn remember(&mut self, t: usize, anchor: Option<usize>, key: FailKey, tick: i64) {
        self.map.insert((t, anchor), (key, tick));
    }

    /// Whether build (t, anchor) is known to find no tile now: a failure of the type for every
    /// anchor or of this anchor whose key is the current one (its start within `MOVED_WITHIN`
    /// tiles) and that is under `FORGET_AFTER` ticks old. `from` is the anchor's start tile now. Stale entries are dropped.
    /// `high` searches other ground than home: a failure "for every anchor" (in home) is not one
    /// for it, nor its own for the others.
    pub fn known(&mut self, t: usize, anchor: usize, from: Option<(i32, i32)>, gone: u64, kin: i64, tick: i64) -> bool {
        let mut hit = false;
        let every = (anchor != A_HIGH).then_some(((t, None), FailKey { from: None, gone, kin }));
        for (k, want) in every.into_iter().chain([((t, Some(anchor)), FailKey { from, gone, kin })]) {
            if let Some(&(key, at)) = self.map.get(&k) {
                let near = match (key.from, want.from) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a.0 - b.0).abs().max((a.1 - b.1).abs()) <= MOVED_WITHIN,
                    _ => false,
                };
                if near && key.gone == want.gone && key.kin == want.kin && tick - at < FORGET_AFTER && tick >= at {
                    hit = true;
                } else {
                    self.map.remove(&k);
                }
            }
        }
        hit
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
}

// ---- the network ----

pub const WEIGHTS_MAGIC: &[u8; 4] = b"SHCW";
pub const WEIGHTS_HEADER: usize = 28;
pub const WEIGHTS_HEADER_TREE: usize = 36;

#[derive(Clone, Debug)]
pub struct Net {
    pub n_obs: usize,
    pub h1: usize,
    pub h2: usize,
    pub n_act: usize,
    pub hash: u32,
    /// W1 b1 W2 b2 W3 b3 (and Wg bg in a tree file), as in the file.
    pub p: Vec<f32>,
    /// A tree file's group outputs (0: a flat file) and count weight.
    pub groups: usize,
    pub beta: f32,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl Net {
    pub fn params(n_obs: usize, h1: usize, h2: usize, n_act: usize) -> usize {
        h1 * n_obs + h1 + h2 * h1 + h2 + n_act * h2 + n_act
    }

    /// Read a weights file (see the module notes); the sizes and hash must be the spec's. A tree
    /// file's group count is checked against the action list's tree by the caller.
    pub fn parse(b: &[u8], n_obs: usize, n_act: usize, hash: u32) -> Result<Net, String> {
        if b.len() < WEIGHTS_HEADER || &b[..4] != WEIGHTS_MAGIC {
            return Err("not a weights file (no SHCW header)".into());
        }
        let version = u32_at(b, 4);
        if version != 1 && version != 2 {
            return Err(format!("weights version {version} (this agent reads 1 and 2)"));
        }
        let (head, groups, beta) = if version == 2 {
            if b.len() < WEIGHTS_HEADER_TREE {
                return Err("a tree weights file too short for its header".into());
            }
            let beta = f32::from_le_bytes([b[32], b[33], b[34], b[35]]);
            if !beta.is_finite() {
                return Err(format!("beta {beta} is not a number"));
            }
            (WEIGHTS_HEADER_TREE, u32_at(b, 28) as usize, beta)
        } else {
            (WEIGHTS_HEADER, 0, 1.0)
        };
        if version == 2 && (groups == 0 || groups > 100_000) {
            return Err(format!("{groups} group outputs"));
        }
        let (h, o, h1, h2, a) = (u32_at(b, 8), u32_at(b, 12) as usize, u32_at(b, 16) as usize, u32_at(b, 20) as usize, u32_at(b, 24) as usize);
        if o != n_obs || a != n_act {
            return Err(format!("the weights are for {o} inputs and {a} actions; the spec has {n_obs} and {n_act}"));
        }
        if h != 0 && h != hash {
            return Err(format!("the weights were made for another spec (hash {h}, this spec {hash})"));
        }
        if h1 == 0 || h2 == 0 || h1 > 4096 || h2 > 4096 {
            return Err(format!("hidden sizes {h1} and {h2}: each must be 1..=4096"));
        }
        let n = Net::params(o, h1, h2, a) + groups * h2 + groups;
        if b.len() != head + 4 * n {
            return Err(format!("the file has {} bytes; {} inputs, {h1} and {h2} hidden, {a} actions, {groups} groups take {}", b.len(), o, head + 4 * n));
        }
        let p = b[head..].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(Net { n_obs: o, h1, h2, n_act: a, hash: h, p, groups, beta })
    }

    /// The logits for an observation.
    pub fn forward(&self, x: &[f32]) -> Vec<f32> {
        self.forward_all(x).0
    }

    /// The move logits and the group outputs (empty for a flat file).
    pub fn forward_all(&self, x: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut at = 0;
        let h = layer(&self.p, &mut at, x, self.h1, true);
        let h = layer(&self.p, &mut at, &h, self.h2, true);
        let l = layer(&self.p, &mut at, &h, self.n_act, false);
        let g = if self.groups > 0 { layer(&self.p, &mut at, &h, self.groups, false) } else { Vec::new() };
        (l, g)
    }
}

// ---- the tree over the actions (a tree weights file) ----

/// The tree over an action list, as the trainer's `learn.groups` (and `tree.groups`) builds it
/// from the action texts: each action's kind (nothing, build, tax, rations, market buy, market
/// sell, sleep, gap) and its middle group (a build's type with all its anchors, a good bought, a
/// good sold, a building kind put to sleep; none for nothing, tax, rations and gap, which hang
/// straight under their kind). Kinds and groups are numbered in the order they first appear.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub kinds: Vec<String>,
    pub mids: Vec<String>,
    pub kind_of: Vec<usize>,
    pub mid_of: Vec<Option<usize>>,
    /// Per middle group: its kind; its actions. Per kind: its middle groups; its own actions.
    pub kind_of_mid: Vec<usize>,
    pub mid_leaves: Vec<Vec<usize>>,
    pub kind_mids: Vec<Vec<usize>>,
    pub kind_leaves: Vec<Vec<usize>>,
}

impl Tree {
    pub fn of(texts: &[String]) -> Tree {
        let (mut kinds, mut mids, mut kind_of, mut mid_of) = (Vec::<String>::new(), Vec::<String>::new(), Vec::new(), Vec::new());
        for a in texts {
            let p: Vec<&str> = a.split_whitespace().collect();
            let market = p.first() == Some(&"market");
            let k = if market { p[..2.min(p.len())].join(" ") } else { p.first().copied().unwrap_or("").to_string() };
            let m = if ["nothing", "tax", "rations", "gap", "side", "reach"].contains(&k.as_str()) {
                None
            } else {
                Some(format!("{k} {}", p.get(if market { 2 } else { 1 }).copied().unwrap_or("")))
            };
            let ki = kinds.iter().position(|x| *x == k).unwrap_or_else(|| {
                kinds.push(k.clone());
                kinds.len() - 1
            });
            kind_of.push(ki);
            mid_of.push(m.map(|m| {
                mids.iter().position(|x| *x == m).unwrap_or_else(|| {
                    mids.push(m);
                    mids.len() - 1
                })
            }));
        }
        let mut kind_of_mid = vec![0; mids.len()];
        let mut mid_leaves = vec![Vec::new(); mids.len()];
        let mut kind_mids = vec![Vec::new(); kinds.len()];
        let mut kind_leaves = vec![Vec::new(); kinds.len()];
        for (a, (&k, m)) in kind_of.iter().zip(&mid_of).enumerate() {
            match *m {
                Some(m) => {
                    if mid_leaves[m].is_empty() {
                        kind_of_mid[m] = k;
                        kind_mids[k].push(m);
                    }
                    mid_leaves[m].push(a);
                }
                None => kind_leaves[k].push(a),
            }
        }
        Tree { kinds, mids, kind_of, mid_of, kind_of_mid, mid_leaves, kind_mids, kind_leaves }
    }

    /// The group outputs a tree file must have: kinds then middle groups.
    pub fn groups(&self) -> usize {
        self.kinds.len() + self.mids.len()
    }
}

/// ln of the sum of exp over the finite values (-inf when there are none).
fn lse(v: impl Iterator<Item = f64> + Clone) -> f64 {
    let m = v.clone().filter(|x| x.is_finite()).fold(f64::NEG_INFINITY, f64::max);
    if m == f64::NEG_INFINITY {
        return m;
    }
    m + v.filter(|x| x.is_finite()).map(|x| (x - m).exp()).sum::<f64>().ln()
}

/// The joint log-probability of every action when the choice is made down the tree: a kind, then
/// a middle group (where there is one), then the action, each by the softmax of its allowed
/// children's scores. S(action) = its logit; S(group) = h_group + beta * logsumexp of its allowed
/// children's S; a group with no allowed child is not allowed. `groups`: the group outputs, kinds
/// then middle groups (`Tree`). Not allowed: -inf. With every h 0 and beta 1 this is the flat
/// masked softmax; with beta 1, the flat softmax of logit + h(its group) + h(its kind).
pub fn joint(leaf: &[f32], groups: &[f32], tree: &Tree, mask: &[bool], beta: f64) -> Vec<f64> {
    let (nk, nm) = (tree.kinds.len(), tree.mids.len());
    let h = |i: usize| groups.get(i).map_or(0.0, |&g| finite(g));
    let l = |a: usize| if mask[a] { finite(leaf[a]) } else { f64::NEG_INFINITY };
    let lse_mid: Vec<f64> = (0..nm).map(|m| lse(tree.mid_leaves[m].iter().map(|&a| l(a)))).collect();
    let s_mid: Vec<f64> = (0..nm).map(|m| if lse_mid[m].is_finite() { h(nk + m) + beta * lse_mid[m] } else { f64::NEG_INFINITY }).collect();
    let lse_kind: Vec<f64> = (0..nk)
        .map(|k| lse(tree.kind_mids[k].iter().map(|&m| s_mid[m]).chain(tree.kind_leaves[k].iter().map(|&a| l(a)))))
        .collect();
    let s_kind: Vec<f64> = (0..nk).map(|k| if lse_kind[k].is_finite() { h(k) + beta * lse_kind[k] } else { f64::NEG_INFINITY }).collect();
    let root = lse(s_kind.iter().copied());
    (0..leaf.len())
        .map(|a| {
            if !mask[a] || !root.is_finite() {
                return f64::NEG_INFINITY;
            }
            let k = tree.kind_of[a];
            let top = s_kind[k] - root;
            match tree.mid_of[a] {
                Some(m) => top + (s_mid[m] - lse_kind[k]) + (l(a) - lse_mid[m]),
                None => top + (l(a) - lse_kind[k]),
            }
        })
        .collect()
}

/// What a decision draws from: the move logits alone (a flat file: the masked softmax, exactly as
/// before trees), or the logits and group outputs of a tree file (`joint`).
#[derive(Clone, Copy, Debug)]
pub enum Scores<'a> {
    Flat(&'a [f32]),
    Tree { leaf: &'a [f32], groups: &'a [f32], tree: &'a Tree, beta: f64 },
}

impl Scores<'_> {
    /// Pick an allowed action as `choose` does (inverse CDF in list order with `u`; the most
    /// likely, lowest index on a tie, when None).
    pub fn choose(&self, mask: &[bool], u: Option<f64>) -> Option<usize> {
        match *self {
            Scores::Flat(l) => choose(l, mask, u),
            Scores::Tree { leaf, groups, tree, beta } => choose_joint(&joint(leaf, groups, tree, mask, beta), u),
        }
    }

    /// The log-probability of `a` under the mask.
    pub fn logp(&self, mask: &[bool], a: usize) -> f64 {
        match *self {
            Scores::Flat(l) => logp(l, mask, a),
            Scores::Tree { leaf, groups, tree, beta } => joint(leaf, groups, tree, mask, beta)[a],
        }
    }
}

/// `choose` on joint log-probabilities (-inf: not allowed).
pub fn choose_joint(lp: &[f64], u: Option<f64>) -> Option<usize> {
    let allowed = || lp.iter().enumerate().filter(|(_, x)| x.is_finite()).map(|(i, &x)| (i, x));
    match u {
        None => allowed().fold(None, |best: Option<(usize, f64)>, (i, x)| match best {
            Some((_, b)) if b >= x => best,
            _ => Some((i, x)),
        })
        .map(|b| b.0),
        Some(u) => {
            let total: f64 = allowed().map(|(_, x)| x.exp()).sum();
            let target = u * total;
            let mut cum = 0.0;
            let mut last = None;
            for (i, x) in allowed() {
                cum += x.exp();
                last = Some(i);
                if cum > target {
                    return Some(i);
                }
            }
            last
        }
    }
}

/// One dense layer read from `p` at `at`: W [out][in] then b [out]. Each output is its bias plus
/// w x input by input in order (`layer_before`), the same sums in the same order: only eight
/// outputs are summed side by side, so that one's additions need not wait on another's.
fn layer(p: &[f32], at: &mut usize, x: &[f32], out: usize, tanh: bool) -> Vec<f32> {
    const K: usize = 8;
    let n = x.len();
    let w = &p[*at..*at + out * n];
    let b = &p[*at + out * n..*at + out * n + out];
    *at += out * n + out;
    let mut v = Vec::with_capacity(out);
    let mut j = 0;
    while j + K <= out {
        let rows: [&[f32]; K] = std::array::from_fn(|r| &w[(j + r) * n..(j + r + 1) * n]);
        let mut s: [f32; K] = std::array::from_fn(|r| b[j + r]);
        for (i, &xi) in x.iter().enumerate() {
            for r in 0..K {
                s[r] += rows[r][i] * xi;
            }
        }
        v.extend_from_slice(&s);
        j += K;
    }
    for j in j..out {
        let row = &w[j * n..(j + 1) * n];
        v.push(row.iter().zip(x).fold(b[j], |s, (w, x)| s + w * x));
    }
    if tanh {
        for s in v.iter_mut() {
            *s = s.tanh();
        }
    }
    v
}

// ---- random numbers and sampling ----

/// SplitMix64: small, fast, and the same everywhere.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// A logit as a finite number (NaN counts as very unlikely).
fn finite(x: f32) -> f64 {
    if x.is_nan() {
        -1e30
    } else {
        (x as f64).clamp(-1e30, 1e30)
    }
}

/// log-softmax of `logits` over the allowed actions: (max, ln of the sum of exp(l - max)).
fn norm(logits: &[f32], mask: &[bool]) -> Option<(f64, f64)> {
    let m = logits.iter().zip(mask).filter(|(_, &ok)| ok).map(|(&l, _)| finite(l)).fold(f64::NEG_INFINITY, f64::max);
    if m == f64::NEG_INFINITY {
        return None;
    }
    let z: f64 = logits.iter().zip(mask).filter(|(_, &ok)| ok).map(|(&l, _)| (finite(l) - m).exp()).sum();
    Some((m, z.ln()))
}

/// The log-probability of action `a` under the masked softmax.
pub fn logp(logits: &[f32], mask: &[bool], a: usize) -> f64 {
    match norm(logits, mask) {
        Some((m, lz)) if mask[a] => finite(logits[a]) - m - lz,
        _ => f64::NEG_INFINITY,
    }
}

/// Pick an allowed action: by the masked softmax with `u` uniform in [0, 1), or the most likely
/// (lowest index on a tie) when `u` is None. None when nothing is allowed.
pub fn choose(logits: &[f32], mask: &[bool], u: Option<f64>) -> Option<usize> {
    let (m, lz) = norm(logits, mask)?;
    let allowed = || logits.iter().zip(mask).enumerate().filter(|(_, (_, &ok))| ok).map(|(i, (&l, _))| (i, finite(l)));
    match u {
        None => allowed().fold(None, |best: Option<(usize, f64)>, (i, l)| match best {
            Some((_, b)) if b >= l => best,
            _ => Some((i, l)),
        })
        .map(|b| b.0),
        Some(u) => {
            let target = u * lz.exp();
            let mut cum = 0.0;
            let mut last = None;
            for (i, l) in allowed() {
                cum += (l - m).exp();
                last = Some(i);
                if cum > target {
                    return Some(i);
                }
            }
            last
        }
    }
}

/// `policy force K A [reseed S]`: at decision K of a game (0-based) take action A instead of a
/// draw; after decision K the random stream restarts from S when given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Force {
    pub k: u64,
    pub a: usize,
    pub reseed: Option<u64>,
}

/// Record flags (byte 29) a policy decision may carry.
pub const FLAG_GREEDY: u8 = 1;
pub const FLAG_FORCED: u8 = 8;
pub const FLAG_FORCE_NOT_POSSIBLE: u8 = 16;
/// A draw that was dropped (a build with no tile, a delete the game would not take), kept as a
/// record of its own before its decision's record (`policy econ9 on`): the mask as it was at
/// that draw, the action drawn, its log-probability under that mask; source `SOURCE_DROPPED`,
/// not accepted. With these a decision's whole path of draws can be scored again by the
/// trainer: before, only the last draw was, under a mask the earlier draws had already shrunk.
pub const FLAG_DROPPED: u8 = 32;
pub const SOURCE_DROPPED: u8 = 3;

/// One decision's pick: the action, the builds drawn and dropped for want of a tile, the record's
/// flags. `place(a, mask, remember)` says whether action `a` can be carried out (a build: a tile
/// was found; anything else: true); when it cannot and `remember` is set it may clear more of the
/// mask (builds now known to find no tile). `mask` ends as the record keeps it.
///
/// Drawn (`force` None): by the masked softmax (`scores`: flat, or down the tree) with one number of `rng` per draw (none when
/// greedy); a build with no tile is cleared from the mask and the draw made again.
///
/// Forced (`force` Some(a)): `a` is taken when the mask allows it and `place` finds it possible
/// (asked with `remember` off, so a forced build with no tile changes nothing); `rng` is advanced
/// as one draw would (once, or not when greedy), so the decisions after use the same numbers as a
/// game whose draw here took one number. Otherwise the decision is drawn as above and flagged
/// force not possible.
pub fn draw(scores: &Scores, mask: &mut [bool], rng: &mut Rng, greedy: bool, force: Option<usize>, place: impl FnMut(usize, &mut [bool], bool) -> bool) -> (usize, u8, u8) {
    draw_path(scores, mask, rng, greedy, force, place, &mut Vec::new())
}

/// `draw`, giving in `path` each dropped draw in order: the action and the mask it was drawn
/// under.
pub fn draw_path(scores: &Scores, mask: &mut [bool], rng: &mut Rng, greedy: bool, force: Option<usize>, mut place: impl FnMut(usize, &mut [bool], bool) -> bool, path: &mut Vec<(usize, Vec<bool>)>) -> (usize, u8, u8) {
    let mut flags = if greedy { FLAG_GREEDY } else { 0 };
    if let Some(f) = force {
        if f < mask.len() && mask[f] && place(f, mask, false) {
            if !greedy {
                rng.next_f64();
            }
            return (f, 0, flags | FLAG_FORCED);
        }
        flags |= FLAG_FORCE_NOT_POSSIBLE;
    }
    let mut dropped = 0u8;
    loop {
        let u = if greedy { None } else { Some(rng.next_f64()) };
        let a = scores.choose(mask, u).unwrap_or(0);
        let before = mask.to_vec();
        if place(a, mask, true) {
            return (a, dropped, flags);
        }
        path.push((a, before));
        mask[a] = false;
        dropped = dropped.saturating_add(1);
    }
}

// ---- the gap round a policy build ----

/// `policy gap N`: whether a footprint of `size` x `size` tiles with its top-left tile at (x, y)
/// keeps `gap` tiles from every building: no tile within `gap` tiles of it (on either axis, its
/// own tiles included) holds a building of any player. `at(x, y)`: the building record standing on
/// a tile (0 none), None off the map (the map's edge does not count, nor trees, rocks or water:
/// only the buildings layer is read). Gap 0: always true.
pub fn gap_clear(x: i32, y: i32, size: i32, gap: i32, at: impl Fn(i32, i32) -> Option<i64>) -> bool {
    gap <= 0 || (y - gap..y + size + gap).all(|v| (x - gap..x + size + gap).all(|u| at(u, v).is_none_or(|id| id == 0)))
}

/// Of a footprint (`tiles`, record `id`): its unit edges (a side of one of its tiles not shared
/// with another of its tiles) and how many of them face a tile of another building (`at`: the
/// record on a tile, 0 none, as the map's buildings layer). The map's edge faces nothing.
pub fn edges(tiles: &[(i32, i32)], id: i64, at: impl Fn(i32, i32) -> i64) -> (u32, u32) {
    let (mut n, mut touch) = (0, 0);
    for &(x, y) in tiles {
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let o = at(x + dx, y + dy);
            if o == id {
                continue;
            }
            n += 1;
            touch += (o != 0) as u32;
        }
    }
    (n, touch)
}

/// Whether a worker can reach a building: a tile next to its footprint (on an edge or at a
/// corner) holds no building and is `reached` (walked to from the keep). Measured 2026-12-10 on
/// three of the champion's towns (175 + 171 + 160 workplaces): every workplace this calls
/// unreachable had no worker, or one shut in with it since before it was closed off; a
/// worker's door is the free tile in front, else any free tile next to it (map.md).
pub fn reached_beside(tiles: &[(i32, i32)], id: i64, at: impl Fn(i32, i32) -> i64, reached: impl Fn(i32, i32) -> bool) -> bool {
    tiles.iter().any(|&(x, y)| {
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (u, v) = (x + dx, y + dy);
                let o = at(u, v);
                o != id && o == 0 && reached(u, v)
            })
        })
    })
}

/// A walking distance as an input: steps / 200, at most 1; 1 when there is no way (-1).
pub fn walk_input(steps: i64) -> f32 {
    if steps < 0 {
        1.0
    } else {
        (steps as f32 / 200.0).min(1.0)
    }
}

// ---- the high ground ----

/// The least tiles a walking region needs to count as high ground: the insides of keeps (a keep
/// is at most 15 x 15 = 225 tiles) and small pockets between rocks stay out. Aw-Lub's two plateaus
/// have 8,584 and 8,345 tiles (map_data.md; the east one is the Sultan's base, left out:
/// `high_tiles`); its other unreachable regions are keeps and pockets.
pub const HIGH_REGION_MIN: usize = 500;

/// A region within this many tiles (on both axes) of another player's keep, campfire, stockpile or
/// granary is that player's base ground, not high ground. A keep's floor is a walking region of its
/// own, walled off: on Aw-Lub the Sultan's floor and the east plateau round it are one unwalkable
/// column apart (2 tiles); 3 leaves a tile to spare and is far below the gap to any other region
/// there (the west plateau is 250 tiles off).
pub const BASE_REACH: i32 = 3;

/// The high ground from the map's tiles `(x, y, region, reached from the keep)`: the tiles of
/// walking regions (the game's ids; 0, not walkable, never counts) not reached from the keep and
/// of at least `HIGH_REGION_MIN` such tiles, and not another player's base (`others`: the regions
/// of the tiles within `BASE_REACH` of another player's keep, campfire, stockpile or granary), every such
/// region alike, nearest to `home` first (Chebyshev, then y, then x). Empty when nothing is
/// reached at all (no keep). On Aw-Lub the Sultan's keep stands on the east plateau's edge: its
/// floor is a region of its own, the plateau 2 tiles off, so only the west plateau is left.
pub fn high_tiles(tiles: impl Iterator<Item = (i32, i32, i64, bool)>, home: (i32, i32), others: &[i64]) -> Vec<(i32, i32)> {
    let mut size: std::collections::BTreeMap<i64, usize> = Default::default();
    let mut out = Vec::new();
    let mut any_reached = false;
    for (x, y, region, reached) in tiles {
        any_reached |= reached;
        if region != 0 && !reached {
            *size.entry(region).or_insert(0) += 1;
            out.push((x, y, region));
        }
    }
    if !any_reached {
        return Vec::new();
    }
    let mut v: Vec<(i32, i32, i32)> = out
        .into_iter()
        .filter(|t| size[&t.2] >= HIGH_REGION_MIN && !others.contains(&t.2))
        .map(|(x, y, _)| ((x - home.0).abs().max((y - home.1).abs()), y, x))
        .collect();
    v.sort_unstable();
    v.into_iter().map(|(_, y, x)| (x, y)).collect()
}

// ---- records ----

pub const RECORD_MAGIC: &[u8; 4] = b"SHCR";
pub const RECORD_HEADER: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Refusal {
    None = 0,
    CannotAfford = 1,
    Placement = 2,
    NoMarketplace = 3,
    /// The build was ordered but no building stood there 4 ticks later.
    NotPlaced = 4,
    /// The market order moved nothing in 5 ticks (not enough gold or goods, or no room).
    NoTrade = 5,
    TaxKept = 6,
    RationsKept = 7,
    /// The sleep order did not change the kind's state.
    NoChange = 8,
    Other = 9,
}

pub const REFUSALS: [&str; 10] =
    ["none", "cannot_afford", "placement", "no_marketplace", "not_placed", "no_trade", "tax_kept", "rations_kept", "no_change", "other"];

/// A refusal's code from an action's error text (the texts of actions.rs, as why.rs reads them).
pub fn refusal(err: &str) -> Refusal {
    if err.starts_with("cannot afford") {
        Refusal::CannotAfford
    } else if err.starts_with("the game refuses") {
        Refusal::Placement
    } else if err.starts_with("you have no marketplace") {
        Refusal::NoMarketplace
    } else if err.starts_with("the game kept tax") {
        Refusal::TaxKept
    } else if err.starts_with("the game kept rations") {
        Refusal::RationsKept
    } else {
        Refusal::Other
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub hash: u32,
    pub n_obs: u32,
    pub n_act: u32,
    pub every: u32,
    pub teacher: bool,
    pub seed: u64,
    pub home: u32,
    pub greedy: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub tick: u32,
    pub gold: i32,
    pub people: i32,
    pub action: u32,
    pub logp: f32,
    /// 0 policy, 1 teacher, 2 teacher nothing
    pub source: u8,
    pub accepted: bool,
    pub code: u16,
    pub x: i16,
    pub y: i16,
    pub dropped: u8,
    pub flags: u8,
    /// A build's tiles from its anchor's resolved tile (`NO_OFF`: not a build).
    pub off: u16,
    pub obs: Vec<f32>,
    pub mask: Vec<bool>,
}

pub const RECORD_VERSION: u32 = 2;
pub const NO_OFF: u16 = 0xFFFF;

pub fn mask_bytes(n_act: usize) -> usize {
    n_act.div_ceil(8)
}

pub fn record_size(n_obs: usize, n_act: usize) -> usize {
    (32 + 4 * n_obs + mask_bytes(n_act)).div_ceil(4) * 4
}

impl Header {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(RECORD_HEADER);
        b.extend_from_slice(RECORD_MAGIC);
        for v in [RECORD_VERSION, RECORD_HEADER as u32, record_size(self.n_obs as usize, self.n_act as usize) as u32, self.hash, self.n_obs, self.n_act] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&(mask_bytes(self.n_act as usize) as u32).to_le_bytes());
        b.extend_from_slice(&self.every.to_le_bytes());
        b.extend_from_slice(&(self.teacher as u32).to_le_bytes());
        b.extend_from_slice(&self.seed.to_le_bytes());
        b.extend_from_slice(&self.home.to_le_bytes());
        b.extend_from_slice(&(self.greedy as u32).to_le_bytes());
        b.resize(RECORD_HEADER, 0);
        b
    }

    #[cfg_attr(not(test), allow(dead_code))] // (the agent writes records; Python and the tests read them)
    pub fn decode(b: &[u8]) -> Result<Header, String> {
        if b.len() < RECORD_HEADER || &b[..4] != RECORD_MAGIC || u32_at(b, 4) != RECORD_VERSION || u32_at(b, 8) as usize != RECORD_HEADER {
            return Err(format!("not a version {RECORD_VERSION} record file"));
        }
        let h = Header {
            hash: u32_at(b, 16),
            n_obs: u32_at(b, 20),
            n_act: u32_at(b, 24),
            every: u32_at(b, 32),
            teacher: u32_at(b, 36) != 0,
            seed: u32_at(b, 40) as u64 | (u32_at(b, 44) as u64) << 32,
            home: u32_at(b, 48),
            greedy: u32_at(b, 52) != 0,
        };
        if u32_at(b, 12) as usize != record_size(h.n_obs as usize, h.n_act as usize) {
            return Err("the record size does not match n_obs and n_act".into());
        }
        Ok(h)
    }
}

impl Record {
    pub fn encode(&self, out: &mut Vec<u8>) {
        let start = out.len();
        out.extend_from_slice(&self.tick.to_le_bytes());
        out.extend_from_slice(&self.gold.to_le_bytes());
        out.extend_from_slice(&self.people.to_le_bytes());
        out.extend_from_slice(&self.action.to_le_bytes());
        out.extend_from_slice(&self.logp.to_le_bytes());
        out.extend_from_slice(&[self.source, self.accepted as u8]);
        out.extend_from_slice(&self.code.to_le_bytes());
        out.extend_from_slice(&self.x.to_le_bytes());
        out.extend_from_slice(&self.y.to_le_bytes());
        out.extend_from_slice(&[self.dropped, self.flags]);
        out.extend_from_slice(&self.off.to_le_bytes());
        for v in &self.obs {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let mut m = vec![0u8; mask_bytes(self.mask.len())];
        for (i, &ok) in self.mask.iter().enumerate() {
            if ok {
                m[i / 8] |= 1 << (i % 8);
            }
        }
        out.extend_from_slice(&m);
        out.resize(start + record_size(self.obs.len(), self.mask.len()), 0);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn decode(b: &[u8], n_obs: usize, n_act: usize) -> Record {
        let i16_at = |at: usize| i16::from_le_bytes([b[at], b[at + 1]]);
        let obs = (0..n_obs).map(|i| f32::from_le_bytes(b[32 + 4 * i..36 + 4 * i].try_into().unwrap())).collect();
        let m0 = 32 + 4 * n_obs;
        Record {
            tick: u32_at(b, 0),
            gold: u32_at(b, 4) as i32,
            people: u32_at(b, 8) as i32,
            action: u32_at(b, 12),
            logp: f32::from_bits(u32_at(b, 16)),
            source: b[20],
            accepted: b[21] != 0,
            code: u16::from_le_bytes([b[22], b[23]]),
            x: i16_at(24),
            y: i16_at(26),
            dropped: b[28],
            flags: b[29],
            off: u16::from_le_bytes([b[30], b[31]]),
            obs,
            mask: (0..n_act).map(|i| b[m0 + i / 8] >> (i % 8) & 1 == 1).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space() -> Space {
        Space {
            types: vec![(54, 1), (80, 19)],
            goods: vec![("wood".into(), 2), ("bread".into(), 10)],
            sleep: vec![1, 19],
            high: vec![],
            army: false,
            layout: false,
            wealth: false,
            info: false,
            workers: vec![],
            hands: false,
            view: false,
            pictures: Vec::new(),
            sizes: vec![],
            costs: vec![],
            ground: false,
            jobs: false,
            v9: false,
        }
    }

    fn town(s: &Space) -> Town {
        Town {
            gold: 100,
            goods: s.goods.iter().map(|g| g.1).collect(),
            granary_room: 250,
            pile_room: vec![1000; s.goods.len()],
            tax: 3,
            rations: 2,
            stock: vec![12, 0],
            buy5: vec![20, 60],
            sell5: vec![10, 30],
            afford: vec![true, false],
            built: vec![0, 0],
            asleep: vec![false; s.types.len()],
            sleep_works: vec![true, true],
            sleep_have: vec![true, false],
            sleep_on: vec![false, false],
            anchors: [true, true, false, true, true, true, false, false, false, false, false, false, false],
            market: true,
            ..Default::default()
        }
    }

    fn index(acts: &[Act], a: Act) -> usize {
        acts.iter().position(|&b| b == a).unwrap()
    }

    #[test]
    fn the_action_list_has_every_combination_once_and_nothing_first() {
        let s = space();
        let a = actions(&s);
        assert_eq!(a.len(), 1 + 2 * 8 + 12 + 5 + 2 * 2 * 3 + 2 * 2);
        assert_eq!(a[0], Act::Nothing);
        assert_eq!(text(&s, a[1]), "build 54 near keep");
        assert_eq!(text(&s, a[16]), "build 80 near same");
        assert_eq!(text(&s, Act::Market { sell: true, g: 1, n: 20 }), "market sell bread 20");
        assert_eq!(text(&s, Act::Sleep { k: 1, on: false }), "sleep 19 off");
        let texts: Vec<String> = a.iter().map(|&x| text(&s, x)).collect();
        let mut uniq = texts.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), texts.len());
    }

    #[test]
    fn the_mask_allows_only_what_the_town_can_do() {
        let s = space();
        let acts = actions(&s);
        let t = town(&s);
        let m = mask(&acts, &t);
        let ok = |a: Act| m[index(&acts, a)];
        assert!(ok(Act::Nothing));
        // Affordable type: its existing anchors only; "same" needs one of its kind.
        assert!(ok(Act::Build { t: 0, anchor: A_KEEP }));
        assert!(!ok(Act::Build { t: 0, anchor: A_GRANARY }));
        assert!(!ok(Act::Build { t: 0, anchor: A_LAST }));
        assert!(!ok(Act::Build { t: 0, anchor: A_SAME }));
        // Not affordable: no anchor.
        assert!((0..8).all(|anchor| !ok(Act::Build { t: 1, anchor })));
        // Tax and rations: every level but the one in force.
        assert!(!ok(Act::Tax(3)) && ok(Act::Tax(0)) && ok(Act::Tax(11)));
        assert!(!ok(Act::Rations(2)) && ok(Act::Rations(4)));
        // Buying: gold for N batches at the batch price (100 gold, wood 20, bread 60).
        assert!(ok(Act::Market { sell: false, g: 0, n: 5 }));
        assert!(!ok(Act::Market { sell: false, g: 0, n: 20 }));
        assert!(ok(Act::Market { sell: false, g: 1, n: 1 }));
        assert!(!ok(Act::Market { sell: false, g: 1, n: 5 }));
        // Selling: 12 wood is one batch (or more than 5) but not five; no bread, nothing.
        assert!(ok(Act::Market { sell: true, g: 0, n: 1 }));
        assert!(!ok(Act::Market { sell: true, g: 0, n: 5 }));
        assert!(!ok(Act::Market { sell: true, g: 1, n: 1 }));
        // Sleep: kind 1 stands and is awake (on allowed, off not); kind 19 does not stand.
        assert!(ok(Act::Sleep { k: 0, on: true }) && !ok(Act::Sleep { k: 0, on: false }));
        assert!(!ok(Act::Sleep { k: 1, on: true }) && !ok(Act::Sleep { k: 1, on: false }));
    }

    #[test]
    fn food_is_bought_only_with_granary_room_and_weapons_with_armoury_room() {
        let s = Space { goods: vec![("wood".into(), 2), ("bread".into(), 10), ("bows".into(), 17)], ..space() };
        let acts = actions(&s);
        let mut t = town(&s);
        (t.gold, t.buy5, t.stock, t.sell5) = (1000, vec![10, 10, 10], vec![0, 0, 0], vec![5, 5, 5]);
        let buy = |m: &[bool], g| m[index(&acts, Act::Market { sell: false, g, n: 1 })];
        (t.granary_room, t.armory_room) = (4, 0);
        let m = mask(&acts, &t);
        assert!(buy(&m, 0) && !buy(&m, 1) && !buy(&m, 2));
        (t.granary_room, t.armory_room) = (5, 50);
        let m = mask(&acts, &t);
        assert!(buy(&m, 0) && buy(&m, 1) && buy(&m, 2));
        t.pile_room = vec![4, 0, 0];
        let m = mask(&acts, &t);
        assert!(!buy(&m, 0) && buy(&m, 1) && buy(&m, 2));
        assert_eq!(store_of(14), Store::Stockpile); // ale
    }

    #[test]
    fn sleep_only_for_kinds_that_take_workers_on_when_awake_off_when_asleep() {
        let s = space();
        let acts = actions(&s);
        let mut t = town(&s);
        let at = |m: &[bool], k, on| m[index(&acts, Act::Sleep { k, on })];
        // Both kinds stand and are awake: on for both, off for neither.
        t.sleep_have = vec![true, true];
        t.sleep_on = vec![false, false];
        let m = mask(&acts, &t);
        assert!(at(&m, 0, true) && at(&m, 1, true) && !at(&m, 0, false) && !at(&m, 1, false));
        // Kind 1 takes no workers: never offered, whatever its buildings or flag.
        t.sleep_works = vec![true, false];
        for (have, on) in [(true, false), (true, true), (false, false)] {
            (t.sleep_have[1], t.sleep_on[1]) = (have, on);
            let m = mask(&acts, &t);
            assert!(!at(&m, 1, true) && !at(&m, 1, false));
            assert!(at(&m, 0, true));
        }
        // Asleep: only off. None standing: neither.
        t.sleep_on[0] = true;
        let m = mask(&acts, &t);
        assert!(!at(&m, 0, true) && at(&m, 0, false));
        t.sleep_have[0] = false;
        let m = mask(&acts, &t);
        assert!(!at(&m, 0, true) && !at(&m, 0, false));
    }

    #[test]
    fn no_marketplace_no_market_and_a_building_of_the_kind_opens_same() {
        let s = space();
        let acts = actions(&s);
        let mut t = town(&s);
        t.market = false;
        t.built = vec![2, 0];
        t.sleep_on = vec![true, false];
        let m = mask(&acts, &t);
        assert!(acts.iter().zip(&m).all(|(a, &ok)| !matches!(a, Act::Market { .. }) || !ok));
        assert!(m[index(&acts, Act::Build { t: 0, anchor: A_SAME })]);
        t.one_only = vec![true, false];
        let m = mask(&acts, &t);
        assert!((0..8).all(|anchor| !m[index(&acts, Act::Build { t: 0, anchor })]));
        (t.one_only, t.afford, t.wall) = (vec![false, false], vec![true, true], vec![false, true]);
        let m = mask(&acts, &t);
        assert!(m[index(&acts, Act::Build { t: 0, anchor: A_KEEP })]);
        assert!((0..8).all(|anchor| !m[index(&acts, Act::Build { t: 1, anchor })]));
        assert!(m[index(&acts, Act::Sleep { k: 0, on: false })] && !m[index(&acts, Act::Sleep { k: 0, on: true })]);
    }

    #[test]
    fn the_observation_matches_its_names() {
        let s = space();
        let mut t = town(&s);
        (t.tick, t.people, t.housing, t.popularity, t.food_months) = (12000, 30, 40, 50, 9999);
        t.lines = [-8, 7, 0, 0, 0, 24];
        let o = observe(&s, &t);
        let n = obs_names(&s);
        assert_eq!(o.len(), n.len());
        let at = |name: &str| o[n.iter().position(|x| x == name).unwrap()];
        assert_eq!(at("tick"), 0.5);
        assert_eq!(at("people"), 0.1);
        assert_eq!(at("beds"), 0.2);
        assert_eq!(at("popularity"), 0.5);
        assert_eq!(at("pop_food"), -8.0 / 24.0);
        assert_eq!(at("food_months"), 1.0);
        assert!((at("gold") - (101f64.ln() / 20001f64.ln()) as f32).abs() < 1e-6);
        assert_eq!(at("has_market"), 1.0);
        assert_eq!(at("has_granary"), 0.0);
        assert_eq!(at("buy:bread"), 0.06);
    }

    #[test]
    fn the_detail_comes_after_the_totals_and_matches_its_names() {
        let s = space();
        let mut t = town(&s);
        let n = obs_names(&s);
        let totals = 19 + 3 * s.goods.len() + 2 * s.types.len() + 2;
        // The totals keep their place; the detail follows.
        assert_eq!(n[totals - 1], "has_granary");
        assert_eq!(n[totals], "need:54");
        assert_eq!(n.len(), totals + 6 * s.types.len() + 5 * PLACE_ANCHORS + 11 + 6 + 4 * s.types.len());
        (t.need, t.have) = (vec![4, 0], vec![3, 0]);
        t.window = vec![Window { looks: 10, walking: 4, waiting: 1, delivered: 200, ..Window::default() }, Window::default()];
        t.walk = vec![Some(25.0), None];
        t.anchor_dist[A_PILE] = 50;
        t.free40[A_KEEP] = 6561;
        t.own10[A_STONE] = 5;
        (t.workers, t.walking_now, t.on_break) = (20, 5, 2);
        let o = observe(&s, &t);
        assert_eq!(o.len(), n.len());
        let at = |name: &str| o[n.iter().position(|x| x == name).unwrap_or_else(|| panic!("{name}"))];
        assert_eq!(at("need:54"), 0.08);
        assert_eq!(at("staffed:54"), 0.75);
        assert_eq!(at("staffed:80"), 0.0);
        assert_eq!(at("walking:54"), 0.4);
        assert_eq!(at("waiting:54"), 0.1);
        assert_eq!(at("delivered:54"), 1.0);
        assert_eq!(at("walking:80"), 0.0);
        assert_eq!(at("walk:54"), 0.25);
        assert_eq!(at("walk:80"), 0.0);
        assert_eq!(at("anchor:keep"), 1.0);
        assert_eq!(at("anchor:granary"), 0.0);
        assert_eq!(at("dist:stockpile"), 0.5);
        assert_eq!(at("free40:keep"), 1.0);
        assert_eq!(at("own10:stone"), 0.1);
        assert_eq!(at("walking_now"), 0.25);
        assert_eq!(at("on_break"), 0.1);
        assert!(!n.iter().any(|x| x.ends_with(":same") && !x.starts_with("build")));
        // The appended group comes after the detail.
        let detail_end = totals + 6 * s.types.len() + 5 * PLACE_ANCHORS + 11;
        assert_eq!(n[detail_end - 1], "on_break");
        assert_eq!(n[detail_end], "arrived_win");
        assert_eq!(n.len(), detail_end + 6 + 4 * s.types.len());
    }

    #[test]
    fn the_appended_values_follow_the_window_and_do_not_stop_early() {
        let s = space();
        let mut t = town(&s);
        (t.win_arrived, t.win_left, t.win_lost, t.win_people, t.win_gold) = (10, 4, 2, -6, -500);
        t.lost = vec![2, 0];
        t.unstaffed = vec![0, 3];
        (t.built, t.need, t.food_months) = (vec![200, 51], vec![400, 0], 9999);
        let o = observe(&s, &t);
        let n = obs_names(&s);
        assert_eq!(o.len(), n.len());
        let at = |name: &str| o[n.iter().position(|x| x == name).unwrap_or_else(|| panic!("{name}"))];
        assert_eq!(at("arrived_win"), 0.5);
        assert_eq!(at("left_win"), 0.2);
        assert_eq!(at("lost_win"), 0.1);
        assert_eq!(at("people_change_win"), -0.3);
        assert_eq!(at("gold_change_win"), -0.5);
        assert!((at("lost:54") - (3f64.ln() / 21f64.ln()) as f32).abs() < 1e-6);
        assert_eq!(at("unstaffed:54"), 0.0);
        assert!(at("unstaffed:80") > 0.0);
        assert_eq!(at("built_log:54"), 1.0);
        assert_eq!(at("need_log:54"), 1.0);
        assert!(at("built_log:80") < at("built_log:54"));
        assert_eq!(at("food_months"), 1.0);
        assert!(at("food_months_log") > 1.0);
        // The old linear ones go past 1 (they are not clipped).
        assert_eq!(at("built:54"), 10.0);
    }

    #[test]
    fn a_failed_search_is_known_until_what_it_depended_on_changes() {
        let mut f = Failures::default();
        let key = FailKey { from: Some((10, 20)), gone: 3, kin: 0 };
        f.remember(5, Some(A_TREES), key, 1000);
        // The same start, nothing gone, younger than FORGET_AFTER: known.
        assert!(f.known(5, A_TREES, Some((10, 20)), 3, 0, 1000));
        assert!(f.known(5, A_TREES, Some((10, 20)), 3, 0, 1000 + FORGET_AFTER - 1));
        // Another anchor or type: not known.
        assert!(!f.known(5, A_KEEP, Some((10, 20)), 3, 0, 1100));
        assert!(!f.known(6, A_TREES, Some((10, 20)), 3, 0, 1100));
        // Old enough: forgotten (and stays forgotten).
        assert!(!f.known(5, A_TREES, Some((10, 20)), 3, 0, 1000 + FORGET_AFTER));
        assert!(!f.known(5, A_TREES, Some((10, 20)), 3, 0, 1100));
        // A building gone, or the anchor moved: forgotten.
        f.remember(5, Some(A_TREES), key, 1000);
        assert!(!f.known(5, A_TREES, Some((10, 20)), 4, 0, 1100));
        assert_eq!(f.len(), 0);
        // The anchor moved a little: still known; further than MOVED_WITHIN: forgotten.
        f.remember(5, Some(A_TREES), key, 1000);
        assert!(f.known(5, A_TREES, Some((10 + MOVED_WITHIN, 20 - MOVED_WITHIN)), 3, 0, 1100));
        assert!(!f.known(5, A_TREES, Some((11 + MOVED_WITHIN, 20)), 3, 0, 1100));
        assert!(!f.known(5, A_TREES, Some((10, 20)), 3, 0, 1100));
        // A new game's earlier tick (a load): not known.
        f.remember(5, Some(A_TREES), key, 1000);
        assert!(!f.known(5, A_TREES, Some((10, 20)), 3, 0, 900));
    }

    #[test]
    fn a_type_beside_its_own_kind_fails_for_every_anchor_until_one_more_stands() {
        let mut f = Failures::default();
        f.remember(2, None, FailKey { from: None, gone: 0, kin: 7 }, 500);
        for a in 0..BASE_ANCHORS {
            assert!(f.known(2, a, Some((a as i32, 0)), 0, 7, 600), "anchor {a}");
        }
        // (`high` looks beside those of its kind on the high ground: not covered.)
        assert!(!f.known(2, A_HIGH, None, 0, 7, 600));
        assert!(!f.known(1, A_KEEP, Some((0, 0)), 0, 7, 600));
        // One more of its kind: offered again.
        assert!(!f.known(2, A_KEEP, Some((0, 0)), 0, 8, 600));
        assert!(!f.known(2, A_KEEP, Some((0, 0)), 0, 7, 600));
    }

    /// A 2-input, 2-2 hidden, 3-action network worked out by hand.
    fn tiny() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"SHCW");
        for v in [1u32, 0, 2, 2, 2, 3] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        // W1 = [[1, 0], [0, -1]], b1 = [0, 0.5]; W2 = [[1, 1], [0.5, 0]], b2 = [0, 0];
        // W3 = [[1, 0], [0, 1], [-1, -1]], b3 = [0, 0, 1]
        let p: [f32; 6 + 6 + 9] = [1., 0., 0., -1., 0., 0.5, 1., 1., 0.5, 0., 0., 0., 1., 0., 0., 1., -1., -1., 0., 0., 1.];
        for v in p {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }

    #[test]
    fn the_forward_pass_is_the_hand_computed_one() {
        let net = Net::parse(&tiny(), 2, 3, 1234).unwrap();
        let out = net.forward(&[0.5, 1.0]);
        // h1 = tanh([0.5, -1 + 0.5]) = [tanh 0.5, tanh -0.5] = [a, -a]
        let a = 0.5f32.tanh();
        // h2 = tanh([a - a, 0.5 a]) = [0, tanh(a / 2)]
        let c = (0.5 * a).tanh();
        let want = [0.0, c, 1.0 - c];
        for (o, w) in out.iter().zip(want) {
            assert!((o - w).abs() < 1e-6, "{out:?} vs {want:?}");
        }
    }

    #[test]
    fn weights_of_the_wrong_shape_or_spec_are_refused() {
        assert!(Net::parse(&tiny(), 3, 3, 0).is_err());
        assert!(Net::parse(&tiny()[..tiny().len() - 4], 2, 3, 0).is_err());
        let mut b = tiny();
        b[8..12].copy_from_slice(&7u32.to_le_bytes());
        assert!(Net::parse(&b, 2, 3, 8).is_err());
        assert!(Net::parse(&b, 2, 3, 7).is_ok());
    }

    #[test]
    fn sampling_follows_the_masked_softmax_and_repeats_with_the_seed() {
        let logits = [0.0f32, 1.0, 2.0, 100.0];
        let mask = [true, true, true, false];
        // Greedy: the best allowed one (not the masked 100).
        assert_eq!(choose(&logits, &mask, None), Some(2));
        // The probabilities: e^0, e^1, e^2 over their sum.
        let z = 1.0 + 1f64.exp() + 2f64.exp();
        assert!((logp(&logits, &mask, 1) - (1.0 - z.ln())).abs() < 1e-12);
        assert_eq!(logp(&logits, &mask, 3), f64::NEG_INFINITY);
        // u below the first share picks 0, past the first two picks 2.
        assert_eq!(choose(&logits, &mask, Some(0.5 / z)), Some(0));
        assert_eq!(choose(&logits, &mask, Some((1.0 + 1f64.exp() + 0.1) / z)), Some(2));
        // The same seed draws the same actions; a masked action is never drawn.
        let run = |seed| {
            let mut r = Rng(seed);
            (0..2000).map(|_| choose(&logits, &mask, Some(r.next_f64())).unwrap()).collect::<Vec<_>>()
        };
        let (a, b, c) = (run(7), run(7), run(8));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(!a.contains(&3));
        // Shares near the softmax's.
        let share2 = a.iter().filter(|&&i| i == 2).count() as f64 / 2000.0;
        assert!((share2 - 2f64.exp() / z).abs() < 0.04, "{share2}");
        assert_eq!(choose(&logits, &[false; 4], Some(0.3)), None);
    }

    #[test]
    fn the_random_numbers_are_splitmix64() {
        // SplitMix64 from 0: its published first output.
        assert_eq!(Rng(0).next_u64(), 0xE220_A839_7B1D_CDAF);
        let mut r = Rng(42);
        assert!((0..1000).map(|_| r.next_f64()).all(|u| (0.0..1.0).contains(&u)));
    }

    /// The same bytes as the Python test's golden record (trainer/tests/test_policy_io.py).
    pub(crate) fn golden() -> (Header, Record) {
        let h = Header { hash: 0xDEADBEEF, n_obs: 3, n_act: 10, every: 100, teacher: true, seed: 0x1_0000_0002, home: 100, greedy: false };
        let r = Record {
            tick: 300,
            gold: -5,
            people: 42,
            action: 9,
            logp: -1.5,
            source: 1,
            accepted: false,
            code: 4,
            x: 210,
            y: -1,
            dropped: 2,
            flags: 6,
            off: 37,
            obs: vec![0.25, -1.0, 3.5],
            mask: vec![true, false, false, true, false, false, false, false, false, true],
        };
        (h, r)
    }

    #[test]
    fn records_encode_and_decode() {
        let (h, r) = golden();
        let mut b = h.encode();
        assert_eq!(b.len(), RECORD_HEADER);
        r.encode(&mut b);
        let size = record_size(3, 10);
        assert_eq!(size, 48); // 32 + 12 + 2, padded to 4
        assert_eq!(b.len(), RECORD_HEADER + size);
        assert_eq!(Header::decode(&b).unwrap(), h);
        assert_eq!(Record::decode(&b[RECORD_HEADER..], 3, 10), r);
        // Fixed bytes: the layout of the module notes (the Python test checks the same hex).
        let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
        assert_eq!(
            hex,
            "53484352020000004000000030000000efbeadde030000000a00000002000000640000000100000002000000010000006400000000000000\
             0000000000000000\
             2c010000fbffffff2a00000009000000\
             0000c0bf01000400d200ffff02062500\
             0000803e000080bf00006040\
             09020000"
        );
    }

    #[test]
    fn refusal_codes_come_from_the_error_texts() {
        assert_eq!(refusal("cannot afford building type 54 (goods must be in your stores)"), Refusal::CannotAfford);
        assert_eq!(refusal("the game refuses 54 at 1,2: x (reason 3)"), Refusal::Placement);
        assert_eq!(refusal("you have no marketplace (build type 77)"), Refusal::NoMarketplace);
        assert_eq!(refusal("the game kept rations at 2"), Refusal::RationsKept);
        assert_eq!(refusal("something else"), Refusal::Other);
    }

    /// The live econ5 run's space (runs/train/econ5/spec.json: 709 inputs, 588 actions). Kinds and
    /// good ids do not enter the lists' texts.
    fn econ5() -> Space {
        let types = [
            50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 160, 166, 169, 175, 176, 177, 301, 305, 306, 307, 308, 310, 311,
            313, 318, 322, 324, 325, 327, 330, 342,
        ];
        let goods = [
            "wood", "stone", "iron", "pitch", "hops", "wheat", "flour", "bread", "cheese", "meat", "apples", "ale", "bows", "crossbows", "spears", "pikes", "maces", "swords", "leather_armor",
            "metal_armor",
        ];
        Space {
            types: types.iter().map(|&t| (t, 0)).collect(),
            goods: goods.iter().enumerate().map(|(i, g)| (g.to_string(), i as u32)).collect(),
            sleep: vec![1, 3, 4, 5, 7, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 23, 26, 27, 30, 31, 32, 33, 34, 36, 37, 38, 62, 63, 65, 66, 70],
            high: vec![],
            army: false,
            layout: false,
            wealth: false,
            info: false,
            workers: vec![],
            hands: false,
            view: false,
            pictures: Vec::new(),
            sizes: vec![],
            costs: vec![],
            ground: false,
            jobs: false,
            v9: false,
        }
    }

    fn spec_of(s: &Space) -> (Vec<String>, Vec<String>, u32) {
        let names = obs_names(s);
        let texts: Vec<String> = actions(s).iter().map(|&a| text(s, a)).collect();
        let h = spec_hash(&names, &texts);
        (names, texts, h)
    }

    #[test]
    fn with_high_off_the_lists_and_their_hash_are_the_live_runs() {
        let (names, texts, h) = spec_of(&econ5());
        assert_eq!((names.len(), texts.len(), h), (709, 588, 2111560682));
        assert!(!texts.iter().chain(&names).any(|x| x.contains("high")));
        let mut t = town(&econ5());
        t.anchors[A_HIGH] = true; // (ground there or not: off, nothing reads it)
        assert_eq!(observe(&econ5(), &t).len(), 709);
        assert_eq!(mask(&actions(&econ5()), &t).len(), 588);
    }

    #[test]
    fn with_high_on_the_old_lists_come_first_unchanged_and_high_follows() {
        let off = econ5();
        let on = Space { high: (0..48).collect(), ..econ5() };
        let (n0, a0, h0) = spec_of(&off);
        let (n1, a1, h1) = spec_of(&on);
        assert_eq!(&n1[..n0.len()], &n0[..]);
        assert_eq!(&a1[..a0.len()], &a0[..]);
        assert_eq!(&n1[n0.len()..], ["anchor:high", "dist:high", "free10:high", "free40:high", "own10:high"]);
        assert_eq!(a1.len(), 588 + 48);
        assert_eq!(a1[588], "build 50 near high");
        assert_eq!(a1[588 + 47], "build 342 near high");
        assert_ne!(h0, h1);
        // Every build's index, either way.
        for (sp, acts) in [(&off, actions(&off)), (&on, actions(&on))] {
            for (i, a) in acts.iter().enumerate() {
                if let Act::Build { t, anchor } = *a {
                    assert_eq!(build_index(sp, t, anchor), Some(i));
                }
            }
            assert_eq!(build_index(sp, 0, A_HIGH).is_some(), sp.has_high());
            assert_eq!(build_index(sp, 48, A_KEEP), None);
        }
    }

    #[test]
    fn high_for_named_types_appends_only_theirs_in_the_space_s_order() {
        let base = econ5();
        // Marketplace (77) and hovel (54), named in either order: hovel first, as in `types`.
        let hi = base.high_of(&[77, 54]).unwrap();
        assert_eq!(hi, base.high_of(&[54, 77]).unwrap());
        let on = Space { high: hi, ..econ5() };
        let (n0, a0, h0) = spec_of(&base);
        let (n1, a1, h1) = spec_of(&on);
        assert_eq!(a1.len(), 590);
        assert_eq!(&a1[..588], &a0[..]);
        assert_eq!(&a1[588..], ["build 54 near high", "build 77 near high"]);
        assert_eq!(n1.len(), n0.len() + 5);
        assert_ne!(h1, h0);
        let acts = actions(&on);
        for (i, a) in acts.iter().enumerate() {
            if let Act::Build { t, anchor } = *a {
                assert_eq!(build_index(&on, t, anchor), Some(i));
            }
        }
        assert_eq!(build_index(&on, 0, A_HIGH), None); // (type 50: no high build)
        // No list: every type; a type not in the space: refused.
        assert_eq!(base.high_of(&[]).unwrap(), (0..48).collect::<Vec<_>>());
        assert!(base.high_of(&[54, 999]).is_err());
    }

    #[test]
    fn the_army_inputs_come_last_after_high_s_and_read_back_exactly() {
        // Off: the live run's lists, hash and observation.
        let off = econ5();
        assert_eq!(spec_of(&off).2, 2111560682);
        let mut t = town(&off);
        (t.army_post, t.army_idle, t.army_people, t.army_archers) = (true, 24, 130, 13);
        assert_eq!(observe(&off, &t).len(), 709);
        // On alone: four inputs after need_log, the actions as they were.
        let on = Space { army: true, ..econ5() };
        let (n, a, h) = spec_of(&on);
        assert_eq!(&n[709..], ["army:post", "army:idle", "army:people", "army:archers"]);
        assert_eq!(a, spec_of(&off).1);
        assert_ne!(h, 2111560682);
        let o = observe(&on, &t);
        assert_eq!(o.len(), 713);
        let back = |v: f32| (v * 1000.0).round();
        assert_eq!((o[709], back(o[710]), back(o[711]), back(o[712])), (1.0, 24.0, 130.0, 13.0));
        // With high: high's five, then the army's four.
        let both = Space { army: true, high: vec![3, 20], ..econ5() };
        let (n, a, _) = spec_of(&both);
        assert_eq!(&n[709..], ["anchor:high", "dist:high", "free10:high", "free40:high", "own10:high", "army:post", "army:idle", "army:people", "army:archers"]);
        assert_eq!(a.len(), 590);
        assert_eq!(observe(&both, &t).len(), 718);
    }

    #[test]
    fn with_layout_off_the_lists_hash_and_observation_are_the_live_runs() {
        let off = econ5();
        assert_eq!(spec_of(&off).2, 2111560682);
        let mut t = town(&off);
        (t.gap_now, t.lay_n, t.lay_boxed, t.lay_free, t.lay_unreached) = (2, 10, 3, 4, 5);
        t.walk_pile = [7; PLACE_ANCHORS + 1];
        assert_eq!(observe(&off, &t), observe(&off, &town(&off)));
        assert_eq!(mask(&actions(&off), &t), mask(&actions(&off), &town(&off)));
        assert!(!spec_of(&off).1.iter().chain(&spec_of(&off).0).any(|x| x.starts_with("gap") || x.starts_with("layout") || x.starts_with("walk:keep")));
    }

    #[test]
    fn with_layout_on_three_gap_moves_and_the_layout_inputs_come_after_everything_else() {
        let all = Space { army: true, high: vec![3, 20], layout: true, ..econ5() };
        let before = Space { layout: false, ..all.clone() };
        let (n0, a0, h0) = spec_of(&before);
        let (n1, a1, h1) = spec_of(&all);
        assert_eq!(&a1[..a0.len()], &a0[..]);
        assert_eq!(&a1[a0.len()..], ["gap 0", "gap 1", "gap 2"]);
        assert_eq!(&n1[..n0.len()], &n0[..]);
        let mut want: Vec<String> = ["gap:now", "layout:boxed", "layout:free", "layout:unreached"].iter().map(|x| x.to_string()).collect();
        for a in ["keep", "stockpile", "granary", "trees", "stone", "iron", "last", "high"] {
            want.push(format!("walk:{a}:stockpile"));
            want.push(format!("walk:{a}:granary"));
        }
        assert_eq!(&n1[n0.len()..], &want[..]);
        assert_ne!(h0, h1);
        // Without high: no walk:high inputs.
        let plain = Space { layout: true, ..econ5() };
        let (n, a, _) = spec_of(&plain);
        assert_eq!((n.len(), a.len()), (709 + 4 + 14, 591));
        assert_eq!(&a[588..], ["gap 0", "gap 1", "gap 2"]);
        assert!(!n.iter().any(|x| x.contains("high")));
    }

    #[test]
    fn with_wealth_on_one_input_comes_last_and_reads_back_exactly() {
        let off = econ5();
        let mut t = town(&off);
        t.wealth_goods = 12345.4;
        assert_eq!(spec_of(&off).2, 2111560682);
        assert_eq!(observe(&off, &t), observe(&off, &town(&off)));
        let all = Space { army: true, high: vec![3], layout: true, wealth: true, ..econ5() };
        let before = Space { wealth: false, ..all.clone() };
        let (n0, a0, h0) = spec_of(&before);
        let (n1, a1, h1) = spec_of(&all);
        assert_eq!(a1, a0);
        assert_eq!(&n1[..n0.len()], &n0[..]);
        assert_eq!(&n1[n0.len()..], ["wealth:goods"]);
        assert_ne!(h0, h1);
        let o = observe(&all, &t);
        assert_eq!(o.len(), n1.len());
        assert!((o[o.len() - 1] as f64 * 100000.0 - 12345.4).abs() < 0.01);
        t.wealth_goods = 250000.0; // (not capped)
        assert_eq!(*observe(&all, &t).last().unwrap(), 2.5);
    }

    #[test]
    fn with_info_off_the_lists_hash_and_observation_are_the_live_runs() {
        let off = econ5();
        assert_eq!(spec_of(&off).2, 2111560682);
        let mut t = town(&off);
        t.food_win = [5, 3];
        t.moves[0] = Some(("tax", 2));
        t.since = [Some(1); 5];
        assert_eq!(observe(&off, &t), observe(&off, &town(&off)));
        let w = Space { wealth: true, ..econ5() };
        assert_eq!(observe(&w, &t), observe(&w, &town(&w)));
    }

    #[test]
    fn with_info_on_its_inputs_come_after_wealth_s_in_their_documented_order() {
        let all = Space { army: true, high: vec![3], layout: true, wealth: true, info: true, ..econ5() };
        let before = Space { info: false, ..all.clone() };
        let (n0, a0, h0) = spec_of(&before);
        let (n1, a1, h1) = spec_of(&all);
        assert_eq!(a1, a0);
        assert_ne!(h0, h1);
        // The older inputs that stay, in their order; then the info inputs, then the second part.
        let kept: Vec<String> = n0.iter().filter(|n| super::super::info::keep_legacy(&all, n)).cloned().collect();
        assert_eq!(&n1[..kept.len()], &kept[..]);
        assert_eq!(kept.last().map(|x| x.as_str()), Some("wealth:goods"));
        let both = &n1[kept.len()..];
        let first = info_names(&all);
        assert_eq!(&both[..first.len()], &first[..]);
        assert_eq!(&both[first.len()..], &super::super::info::names(&all)[..]);
        let new = &both[..first.len()];
        let g = all.goods.len();
        let special: Vec<i32> = special_types(&all).iter().map(|&i| all.types[i].0).collect();
        assert!(!special.is_empty() && special.iter().all(|t| [56, 90, 70, 71, 72, 73].contains(t)));
        let kinds = move_kinds(&all);
        assert_eq!(kinds, ["build", "tax", "rations", "market buy", "market sell", "sleep", "gap"]);
        assert_eq!(new.len(), 4 * g + 8 + 2 * special.len() + 2 + 24 + 10 + 2 + 4 * (kinds.len() + 1) + 5 + 4);
        assert_eq!(new[0], format!("made:{}", all.goods[0].0));
        assert_eq!(new[4 * g], "food_made_win");
        assert_eq!(&new[new.len() - 4..], ["score:people", "score:wealth", "score:wealth_log", "score:now"]);
        // Every name is new: none repeats one before it.
        let mut seen = std::collections::BTreeSet::new();
        assert!(n1.iter().all(|x| seen.insert(x.clone())), "a name repeats");
        // Without wealth: no score inputs; without gap moves: no gap kind.
        let plain = Space { info: true, ..econ5() };
        let n = info_names(&plain);
        assert!(!n.iter().any(|x| x.starts_with("score:") || x.contains(":gap")));
        assert_eq!(observe(&plain, &town(&plain)).len(), obs_names(&plain).len());
        assert_eq!(observe(&all, &town(&all)).len(), n1.len());
    }

    #[test]
    fn the_info_flows_sites_tables_memory_and_score_read_back() {
        let s = Space { wealth: true, info: true, ..econ5() };
        let names = obs_names(&s);
        let mut t = town(&s);
        let g = s.goods.len();
        t.flow = vec![[0; 4]; g];
        t.flow[0] = [1000, 10, 0, 999999];
        t.food_win = [100, 300];
        t.gold_win = [10000, 0, 0, 0, 0];
        let special = special_types(&s);
        t.sites = vec![0; special.len()];
        t.sites[0] = 30;
        t.built = vec![0; s.types.len()];
        t.built[special[0]] = 10;
        t.trees_reach = 200;
        t.trees_change = -50;
        t.info_people = 300;
        t.tax_pop = vec![1, 5, 3, 1, -2, -4, -6, -8, -12, -16, -20, -24];
        t.tax_gold10 = vec![-10, -8, -6, 0, 6, 8, 10, 12, 14, 16, 18, 20];
        (t.food, t.food_kinds, t.pop_exact, t.pop_total) = (240, 3, 9000, 16);
        t.moves = [Some(("build", 0)), Some(("tax", 40)), None, None];
        t.since = [Some(0), Some(40), None, Some(100), Some(25)];
        (t.people, t.gold, t.wealth_goods) = (150, 10017, 3000.0);
        let o = observe(&s, &t);
        let at = |n: &str| o[names.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n}"))];
        let g0 = &s.goods[0].0;
        assert_eq!((at(&format!("made:{g0}")), at(&format!("used:{g0}"))), (1.0, slog(10, 1000.0)));
        assert!(at(&format!("sold:{g0}")) > 1.0); // (a log grows past its cap)
        assert_eq!((at("food_made_win"), at("food_eaten_win"), at("food_net_win")), (slog(100, 1000.0), slog(300, 1000.0), -slog(200, 1000.0)));
        assert_eq!(at("gold_tax_win"), 1.0);
        let t0 = s.types[special[0]].0;
        assert_eq!((at(&format!("sites:{t0}")), at(&format!("sites_used:{t0}"))), (1.0, 10.0 / 40.0));
        assert_eq!((at("trees_reach"), at("trees_change_win")), (1.0, -1.0));
        assert_eq!((at("taxpop:0"), at("taxpop:11"), at("taxgold:0"), at("taxgold:11")), (1.0 / 24.0, -1.0, -0.3, 0.6));
        // Rations: 3 kinds give +2 from normal up; months = 240 / (0.08 * L * 300).
        assert_eq!((at("ratpop:0"), at("ratpop:1"), at("ratpop:2"), at("ratpop:4")), (-1.0, -0.5, 0.25, 1.25));
        assert_eq!(at("ratmonths:0"), 1.0);
        let m2 = (240.0f64 / (0.08 * 2.0 * 300.0)).ln_1p() / 120f64.ln_1p();
        assert!((at("ratmonths:2") as f64 - m2).abs() < 1e-6);
        assert_eq!((at("pop_target"), at("pop_step")), (1.0, 0.4));
        assert_eq!((at("move1:build"), at("move1:tax"), at("move1:ago")), (1.0, 0.0, 0.0));
        assert_eq!((at("move2:tax"), at("move2:ago"), at("move3:build"), at("move3:ago")), (1.0, 1.0, 0.0, 1.0));
        assert_eq!((at("since_build"), at("since_tax"), at("since_rations"), at("since_market"), at("since_people_change")), (0.0, 0.8, 1.0, 1.0, 0.5));
        assert_eq!((at("score:people"), at("score:wealth")), (0.5, 1.0));
        assert!((at("score:now") - 0.5f32.sqrt()).abs() < 1e-6);
        // Without food every level is -8 (the game's "no food").
        t.food = 0;
        let o = observe(&s, &t);
        assert_eq!(o[names.iter().position(|x| x == "ratpop:4").unwrap()], -1.0);
    }

    #[test]
    fn the_gap_in_force_is_masked_and_the_layout_inputs_read_back() {
        let s = Space { layout: true, high: vec![0], ..econ5() };
        let acts = actions(&s);
        let mut t = town(&s);
        let gaps = |t: &Town| mask(&acts, t)[acts.len() - 3..].to_vec();
        assert_eq!(gaps(&t), [false, true, true]);
        t.gap_now = 2;
        assert_eq!(gaps(&t), [true, true, false]);
        (t.lay_n, t.lay_boxed, t.lay_free, t.lay_unreached) = (20, 5, 10, 25);
        t.walk_pile = [0, 50, -1, 400, 100, 100, 100, 100];
        t.walk_granary = [-1; PLACE_ANCHORS + 1];
        t.walk_granary[PLACE_ANCHORS] = 20;
        let o = observe(&s, &t);
        let n = obs_names(&s);
        let at = |name: &str| o[n.iter().position(|x| x == name).unwrap()];
        assert_eq!(o.len(), n.len());
        assert_eq!((at("gap:now"), at("layout:boxed"), at("layout:free"), at("layout:unreached")), (1.0, 0.25, 0.5, 1.0));
        assert_eq!((at("walk:keep:stockpile"), at("walk:stockpile:stockpile"), at("walk:granary:stockpile"), at("walk:trees:stockpile")), (0.0, 0.25, 1.0, 1.0));
        assert_eq!((at("walk:keep:granary"), at("walk:high:granary")), (1.0, 0.1));
        // No buildings: shares 0.
        t.lay_n = 0;
        let o = observe(&s, &t);
        assert_eq!((o[n.iter().position(|x| x == "layout:boxed").unwrap()], o[n.iter().position(|x| x == "layout:free").unwrap()]), (0.0, 0.0));
    }

    #[test]
    fn a_footprint_s_edge_against_others_counts_sides_not_corners() {
        // A 2x2 hut (id 1) at (2,2); id 2 fills the row above it; id 3 touches only its corner.
        let at = |x: i32, y: i32| match (x, y) {
            (2..=3, 2..=3) => 1,
            (0..=5, 1) => 2,
            (4, 4) => 3,
            _ => 0,
        };
        let hut = [(2, 2), (3, 2), (2, 3), (3, 3)];
        assert_eq!(edges(&hut, 1, at), (8, 2));
        assert_eq!(edges(&hut, 1, |x, y| if (2..=3).contains(&x) && (2..=3).contains(&y) { 1 } else { 0 }), (8, 0));
        // Walled in on every side and corner: no free tile beside it is reached.
        let shut = |x: i32, y: i32| if (2..=3).contains(&x) && (2..=3).contains(&y) { 1 } else if (1..=4).contains(&x) && (1..=4).contains(&y) { 2 } else { 0 };
        assert!(!reached_beside(&hut, 1, shut, |_, _| true));
        assert_eq!(edges(&hut, 1, shut), (8, 8));
        // One free corner tile, reached: reachable; not reached: not.
        let corner = |x: i32, y: i32| if (x, y) == (4, 4) { 0 } else { shut(x, y) };
        assert!(reached_beside(&hut, 1, corner, |x, y| (x, y) == (4, 4)));
        assert!(!reached_beside(&hut, 1, corner, |_, _| false));
        assert_eq!((walk_input(-1), walk_input(0), walk_input(100), walk_input(999)), (1.0, 0.0, 0.5, 1.0));
    }

    #[test]
    fn horse_archers_are_the_least_of_people_gold_and_cap_room_and_none_without_a_post() {
        assert_eq!(archers(true, 24, 58680, 80, 1160), 24);
        assert_eq!(archers(true, 24, 1000, 80, 1160), 12); // 1000 / 80 = 12.5
        assert_eq!(archers(true, 24, 79, 80, 1160), 0);
        assert_eq!(archers(true, 24, 80, 80, 1160), 1);
        assert_eq!(archers(true, 24, 58680, 80, 5), 5);
        assert_eq!(archers(true, 24, -300, 80, 1160), 0);
        assert_eq!(archers(true, 0, 58680, 80, 1160), 0);
        assert_eq!(archers(true, 24, 58680, 80, -2), 0);
        assert_eq!(archers(false, 24, 58680, 80, 1160), 0);
        assert_eq!(archers(true, 24, 58680, 0, 1160), 0);
    }

    #[test]
    fn high_is_offered_like_any_anchor_when_such_ground_exists_and_its_inputs_come_last() {
        let s = Space { high: vec![0, 1], ..space() };
        let acts = actions(&s);
        let mut t = town(&s);
        let hi = |m: &[bool], ty| m[build_index(&s, ty, A_HIGH).unwrap()];
        let m = mask(&acts, &t);
        assert!(!hi(&m, 0) && !hi(&m, 1));
        t.anchors[A_HIGH] = true;
        let m = mask(&acts, &t);
        // Type 0 affordable: offered; type 1 not affordable: not.
        assert!(hi(&m, 0) && !hi(&m, 1));
        t.one_only = vec![true, false];
        assert!(!hi(&mask(&acts, &t), 0));
        (t.one_only, t.wall) = (vec![false, false], vec![true, false]);
        assert!(!hi(&mask(&acts, &t), 0));
        // Its inputs.
        (t.high_dist, t.high_free10, t.high_free40, t.high_own10) = (150, 441, 0, 5);
        let o = observe(&s, &t);
        let n = obs_names(&s);
        assert_eq!(o.len(), n.len());
        assert_eq!(n.len(), obs_names(&space()).len() + 5);
        let at = |name: &str| o[n.iter().position(|x| x == name).unwrap()];
        assert_eq!((at("anchor:high"), at("dist:high"), at("free10:high"), at("free40:high"), at("own10:high")), (1.0, 1.5, 1.0, 0.0, 0.1));
    }

    #[test]
    fn a_high_failure_is_its_own_not_every_anchor_s() {
        let mut f = Failures::default();
        // No tile in home for any anchor: high is not taken out by it.
        f.remember(3, None, FailKey { from: None, gone: 0, kin: 0 }, 100);
        assert!(f.known(3, A_KEEP, Some((1, 1)), 0, 0, 200));
        assert!(!f.known(3, A_HIGH, None, 0, 0, 200));
        // No tile on high ground: only high is taken out, until a building goes or time passes.
        let mut f = Failures::default();
        f.remember(3, Some(A_HIGH), FailKey { from: None, gone: 0, kin: 0 }, 100);
        assert!(f.known(3, A_HIGH, None, 0, 0, 200));
        assert!(!f.known(3, A_KEEP, Some((1, 1)), 0, 0, 200));
        assert!(!f.known(3, A_HIGH, None, 1, 0, 200));
        f.remember(3, Some(A_HIGH), FailKey { from: None, gone: 0, kin: 0 }, 100);
        assert!(!f.known(3, A_HIGH, None, 0, 0, 100 + FORGET_AFTER));
    }

    #[test]
    fn high_ground_is_every_large_unreached_region_nearest_to_home_first() {
        // A 40 x 30 map: region 1 (x < 10) reached; region 2 (x 10..30: 600 tiles) not reached;
        // region 3 (x 30..40, y < 25: 250 tiles) not reached but too small; region 0 (the rest of
        // x 30..40) not walkable.
        let cells = |reach1: bool| {
            (0..30).flat_map(move |y| {
                (0..40).map(move |x| {
                    let r = if x < 10 { 1 } else if x < 30 { 2 } else if y < 25 { 3 } else { 0 };
                    (x, y, r as i64, r == 1 && reach1)
                })
            })
        };
        let v = high_tiles(cells(true), (0, 0), &[]);
        assert_eq!(v.len(), 600);
        assert!(v.iter().all(|&(x, _)| (10..30).contains(&x)));
        // Nearest to home first (Chebyshev, then y, then x).
        assert_eq!(&v[..3], &[(10, 0), (10, 1), (10, 2)]);
        assert_eq!(v[10], (10, 10));
        assert_eq!(v[11], (11, 0));
        // Every large region alike.
        let big3 = (0..30).flat_map(|y| (0..60).map(move |x| (x, y, if x < 10 { 1 } else if x < 30 { 2 } else { 3 }, x < 10)));
        assert_eq!(high_tiles(big3.clone(), (0, 0), &[]).len(), 600 + 900);
        // Another player's base touches region 3 (and its own keep floor, region 9, a pocket):
        // region 3 is left out, region 2 stays; one on our own ground (region 1) changes nothing.
        let v = high_tiles(big3.clone(), (0, 0), &[3, 9, 1]);
        assert_eq!(v.len(), 600);
        assert!(v.iter().all(|&(x, _)| (10..30).contains(&x)));
        assert_eq!(high_tiles(big3, (0, 0), &[2, 3]), Vec::new());
        // Nothing reached (no keep): no high ground.
        assert!(high_tiles(cells(false), (0, 0), &[]).is_empty());
    }

    /// A game's decisions on made-up logits and masks: each (action, dropped, flags, mask), and the
    /// stream's next number after the game. Actions 2 and 5 stand for builds that find no tile.
    fn play(seed: u64, n: u64, greedy: bool, force: Option<Force>) -> (Vec<(usize, u8, u8, Vec<bool>)>, u64) {
        let mut rng = Rng(seed);
        let mut out = Vec::new();
        for d in 0..n {
            let logits: Vec<f32> = (0..8).map(|i| ((d * 7 + i * 3) % 5) as f32 * 0.7).collect();
            let mut mask: Vec<bool> = (0..8).map(|i| (d + i) % 4 != 0 || i == 0).collect();
            let f = force.filter(|f| f.k == d);
            let (a, dropped, flags) = draw(&Scores::Flat(&logits), &mut mask, &mut rng, greedy, f.map(|f| f.a), |a, _, _| a != 2 && a != 5);
            if let Some(seed) = f.and_then(|f| f.reseed) {
                rng = Rng(seed);
            }
            out.push((a, dropped, flags, mask));
        }
        (out, rng.next_u64())
    }

    #[test]
    fn forcing_the_action_the_game_would_draw_anyway_changes_nothing_but_the_forced_flag() {
        for greedy in [false, true] {
            let (base, next) = play(11, 40, greedy, None);
            let mut tried = 0;
            for k in 0..40u64 {
                let (a, dropped, flags, _) = base[k as usize].clone();
                if dropped > 0 {
                    continue; // (a draw that dropped builds took more than one number)
                }
                tried += 1;
                let (forced, next2) = play(11, 40, greedy, Some(Force { k, a, reseed: None }));
                assert_eq!(next2, next);
                for (i, (b, f)) in base.iter().zip(&forced).enumerate() {
                    let want_flags = if i as u64 == k { flags | FLAG_FORCED } else { b.2 };
                    assert_eq!((b.0, b.1, want_flags, &b.3), (f.0, f.1, f.2, &f.3), "k {k} decision {i}");
                }
            }
            assert!(tried > 10, "{tried}");
        }
    }

    #[test]
    fn a_force_that_is_not_possible_is_drawn_as_usual_and_flagged() {
        let (base, next) = play(3, 20, false, None);
        // Action 2 never finds a tile; at decision 5 action 3 is masked; 99 is not in the list.
        assert!(!base[5].3[3]);
        for a in [2, 3, 99] {
            let (f, next2) = play(3, 20, false, Some(Force { k: 5, a, reseed: None }));
            assert_eq!(next2, next);
            for (i, (b, g)) in base.iter().zip(&f).enumerate() {
                let want = if i == 5 { b.2 | FLAG_FORCE_NOT_POSSIBLE } else { b.2 };
                assert_eq!((b.0, b.1, want, &b.3), (g.0, g.1, g.2, &g.3), "a {a} decision {i}");
            }
        }
    }

    #[test]
    fn a_forced_other_action_is_taken_and_reseed_restarts_the_stream_after_it() {
        let (base, _) = play(9, 30, false, None);
        let other = (1..8).find(|&i| i != base[4].0 && base[4].3[i] && i != 2 && i != 5).unwrap();
        let (f, _) = play(9, 30, false, Some(Force { k: 4, a: other, reseed: None }));
        assert_eq!((f[4].0, f[4].2), (other, FLAG_FORCED));
        assert_eq!(&f[..4], &base[..4]);
        if base[4].1 == 0 {
            // (Same numbers after K; here logits and masks do not depend on what was taken.)
            assert_eq!(&f[5..], &base[5..]);
        }
        // With reseed: after decision K the game of a stream started from S.
        let (r, next) = play(9, 30, false, Some(Force { k: 4, a: other, reseed: Some(77) }));
        assert_eq!(&r[..5], &f[..5]);
        let mut rng = Rng(77);
        for (d, rec) in r.iter().enumerate().skip(5) {
            let logits: Vec<f32> = (0..8).map(|i| ((d as u64 * 7 + i * 3) % 5) as f32 * 0.7).collect();
            let mut mask: Vec<bool> = (0..8).map(|i| (d as u64 + i) % 4 != 0 || i == 0).collect();
            let (a, dropped, flags) = draw(&Scores::Flat(&logits), &mut mask, &mut rng, false, None, |a, _, _| a != 2 && a != 5);
            assert_eq!((a, dropped, flags, &mask), (rec.0, rec.1, rec.2, &rec.3));
        }
        assert_eq!(rng.next_u64(), next);
    }

    #[test]
    fn the_spec_hash_changes_with_the_lists() {
        let n = vec!["a".to_string(), "b".to_string()];
        let a = vec!["nothing".to_string()];
        assert_eq!(spec_hash(&n, &a), spec_hash(&n, &a));
        assert_ne!(spec_hash(&n, &a), spec_hash(&a, &n));
        assert_ne!(spec_hash(&n, &a), spec_hash(&n, &["nothing ".to_string()]));
    }

    // ---- the tree (count weight) ----

    fn tx(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a == b) || (a - b).abs() < tol
    }

    #[test]
    fn the_tree_is_the_trainers_kinds_then_groups_in_list_order() {
        let t = Tree::of(&tx(&["nothing", "build 54 near keep", "build 54 near high", "build 80 near keep", "tax 3", "rations 2", "market buy wood 5", "market sell wood 5", "market buy wood 10", "sleep 3 on", "sleep 3 off"]));
        assert_eq!(t.kinds, ["nothing", "build", "tax", "rations", "market buy", "market sell", "sleep"]);
        assert_eq!(t.mids, ["build 54", "build 80", "market buy wood", "market sell wood", "sleep 3"]);
        assert_eq!(t.kind_of, [0, 1, 1, 1, 2, 3, 4, 5, 4, 6, 6]);
        assert_eq!(t.mid_of, [None, Some(0), Some(0), Some(1), None, None, Some(2), Some(3), Some(2), Some(4), Some(4)]);
        assert_eq!(t.groups(), 12);
        // econ5's list: 7 kinds; a group per type, per good bought, per good sold, per sleep kind.
        let sp = econ5();
        let t = Tree::of(&spec_of(&sp).1);
        assert_eq!((t.kinds.len(), t.mids.len()), (7, sp.types.len() + 2 * sp.goods.len() + sp.sleep.len()));
        // With high on, a type's `high` build is in its type's group.
        let sp = Space { high: vec![3], ..econ5() };
        let texts = spec_of(&sp).1;
        let t2 = Tree::of(&texts);
        assert_eq!(t2.groups(), t.groups());
        let a = texts.iter().position(|x| x == "build 54 near high").unwrap();
        assert_eq!(t2.mids[t2.mid_of[a].unwrap()], "build 54");        // With layout on, `gap` is a kind with its three moves straight under it.
        let sp = Space { layout: true, ..econ5() };
        let texts = spec_of(&sp).1;
        let t3 = Tree::of(&texts);
        assert_eq!(t3.kinds.last().map(|k| k.as_str()), Some("gap"));
        assert_eq!(t3.mids.len(), t.mids.len());
        let n = texts.len();
        assert_eq!(&t3.kind_of[n - 3..], [7, 7, 7]);
        assert_eq!(&t3.mid_of[n - 3..], [None, None, None]);
        assert_eq!(t3.groups(), t.groups() + 1);
    }

    #[test]
    fn the_joint_is_the_hand_computed_one() {
        // nothing | build 1 (keep, same) | build 2 (keep); logits 0, 0, ln 3, 0; beta 1/2, h 0:
        // S(build 1) = ln 4 / 2 = ln 2, S(build 2) = 0, S(build) = ln(2 + 1) / 2, S(nothing) = 0.
        let t = Tree::of(&tx(&["nothing", "build 1 near keep", "build 1 near same", "build 2 near keep"]));
        let l = [0.0, 0.0, 3f32.ln(), 0.0];
        let r3 = 3f64.sqrt();
        let pb = r3 / (1.0 + r3);
        let want = [1.0 / (1.0 + r3), pb * 2.0 / 3.0 / 4.0, pb * 2.0 / 3.0 * 3.0 / 4.0, pb / 3.0];
        let got = joint(&l, &[0.0; 4], &t, &[true; 4], 0.5);
        for (g, w) in got.iter().zip(want) {
            assert!(close(g.exp(), w, 1e-6), "{got:?} vs {want:?}");
        }
        assert!(close(got.iter().map(|x| x.exp()).sum::<f64>(), 1.0, 1e-9));
        // h(nothing) = ln 2: S(nothing) = ln 2, the rest as before.
        let got = joint(&l, &[2f32.ln(), 0.0, 0.0, 0.0], &t, &[true; 4], 0.5);
        assert!(close(got[0].exp(), 2.0 / (2.0 + r3), 1e-6));
        assert!(close(got[3].exp(), r3 / (2.0 + r3) / 3.0, 1e-6));
    }

    #[test]
    fn a_group_with_no_allowed_move_is_not_allowed() {
        let t = Tree::of(&tx(&["nothing", "build 1 near keep", "build 1 near same", "build 2 near keep"]));
        let l = [0.0, 0.0, 3f32.ln(), 0.0];
        // build 2's only move hidden: build has build 1 alone, S(build) = beta * S(build 1).
        let got = joint(&l, &[0.0, 0.0, 5.0, 5.0], &t, &[true, true, true, false], 0.5);
        assert_eq!(got[3], f64::NEG_INFINITY);
        let s1 = 5.0 + 0.5 * 4f64.ln();
        let sb = 0.5 * s1;
        assert!(close(got[0].exp(), 1.0 / (1.0 + sb.exp()), 1e-6));
        assert!(close(got[2].exp(), sb.exp() / (1.0 + sb.exp()) * 0.75, 1e-6));
        // Every build hidden: the build kind is not allowed, whatever its h; nothing is certain.
        let got = joint(&l, &[0.0, 50.0, 50.0, 50.0], &t, &[true, false, false, false], 0.0);
        assert_eq!(got, [0.0, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY]);
        // Nothing allowed at all: nothing to draw.
        let got = joint(&l, &[0.0; 4], &t, &[false; 4], 1.0);
        assert!(got.iter().all(|x| *x == f64::NEG_INFINITY));
        assert_eq!(choose_joint(&got, Some(0.5)), None);
    }

    fn random_case(rng: &mut Rng, n: usize, g: usize) -> (Vec<f32>, Vec<f32>, Vec<bool>) {
        let l: Vec<f32> = (0..n).map(|_| (rng.next_f64() * 8.0 - 4.0) as f32).collect();
        let h: Vec<f32> = (0..g).map(|_| (rng.next_f64() * 4.0 - 2.0) as f32).collect();
        let mut m: Vec<bool> = (0..n).map(|_| rng.next_f64() < 0.4).collect();
        m[0] = true;
        (l, h, m)
    }

    #[test]
    fn at_beta_one_the_tree_is_the_flat_softmax_of_the_summed_logits() {
        let sp = Space { high: vec![3, 13], ..econ5() };
        let texts = spec_of(&sp).1;
        let t = Tree::of(&texts);
        let nk = t.kinds.len();
        let mut rng = Rng(7);
        for case in 0..40 {
            let (l, h, mut m) = random_case(&mut rng, texts.len(), t.groups());
            if case % 4 == 0 {
                // (whole groups hidden: every buy, and build 54)
                for a in 0..texts.len() {
                    if texts[a].starts_with("market buy") || texts[a].starts_with("build 54 ") {
                        m[a] = false;
                    }
                }
            }
            // h 0: the flat masked softmax.
            let j = joint(&l, &vec![0.0; t.groups()], &t, &m, 1.0);
            for a in 0..texts.len() {
                assert!(close(j[a], logp(&l, &m, a), 1e-9), "case {case} action {a}: {} vs {}", j[a], logp(&l, &m, a));
            }
            // Any h: the flat softmax of logit + h(group) + h(kind).
            let summed: Vec<f32> = (0..texts.len()).map(|a| l[a] + h[t.kind_of[a]] + t.mid_of[a].map_or(0.0, |g| h[nk + g])).collect();
            let j = joint(&l, &h, &t, &m, 1.0);
            for a in 0..texts.len() {
                assert!(close(j[a], logp(&summed, &m, a), 1e-5), "case {case} action {a}: {} vs {}", j[a], logp(&summed, &m, a));
            }
            // Any beta: a distribution over the allowed moves.
            let j = joint(&l, &h, &t, &m, 0.3);
            assert!(close(j.iter().map(|x| x.exp()).sum::<f64>(), 1.0, 1e-9));
            assert!(j.iter().zip(&m).all(|(x, &ok)| ok == x.is_finite()));
        }
    }

    #[test]
    fn the_path_of_dropped_draws_is_each_action_and_the_mask_it_was_drawn_under() {
        let logits = [0.0f32, 1.0, 2.0, 0.5, 0.0, 3.0];
        for seed in 0..200u64 {
            let (mut mask, mut rng, mut path) = (vec![true; 6], Rng(seed), Vec::new());
            let (a, dropped, _) = draw_path(&Scores::Flat(&logits), &mut mask, &mut rng, false, None, |a, m, _| {
                if a == 5 {
                    m[2] = false; // (a failure may hide more than the action itself)
                }
                a != 2 && a != 5
            }, &mut path);
            assert_eq!(path.len(), dropped as usize);
            // Replaying the path from the full mask gives the final mask, and no drop is the pick.
            let mut m = vec![true; 6];
            for (d, before) in &path {
                assert_eq!(before, &m);
                assert!(m[*d] && *d != a && logp(&logits, before, *d).is_finite());
                if *d == 5 {
                    m[2] = false;
                }
                m[*d] = false;
            }
            assert_eq!(m, mask);
        }
    }

    #[test]
    fn a_dropped_build_is_hidden_and_the_tree_drawn_again() {
        let sp = econ5();
        let texts = spec_of(&sp).1;
        let t = Tree::of(&texts);
        let mut rng = Rng(11);
        let (l, h, m0) = random_case(&mut rng, texts.len(), t.groups());
        let sc = Scores::Tree { leaf: &l, groups: &h, tree: &t, beta: 0.5 };
        for seed in 0..30u64 {
            // By hand: the first pick is refused (when it is a build), hidden, and drawn again.
            let mut r = Rng(seed);
            let mut m = m0.clone();
            let first = choose_joint(&joint(&l, &h, &t, &m, 0.5), Some(r.next_f64())).unwrap();
            let is_build = texts[first].starts_with("build");
            let want = if is_build {
                m[first] = false;
                choose_joint(&joint(&l, &h, &t, &m, 0.5), Some(r.next_f64())).unwrap()
            } else {
                first
            };
            let mut mask = m0.clone();
            let mut rr = Rng(seed);
            let mut asked = 0;
            let (a, dropped, flags) = draw(&sc, &mut mask, &mut rr, false, None, |a, _, _| {
                asked += 1;
                !(asked == 1 && texts[a].starts_with("build"))
            });
            assert_eq!((a, dropped as usize, flags), (want, is_build as usize, 0));
            assert_eq!(mask, m);
            assert_eq!(rr.0, r.0);
            // The record's logp: the joint under the final mask.
            assert!(close(sc.logp(&mask, a), joint(&l, &h, &t, &mask, 0.5)[a], 0.0));
        }
    }

    #[test]
    fn a_tree_draw_repeats_with_its_seed_and_follows_the_joint() {
        let sp = econ5();
        let texts = spec_of(&sp).1;
        let t = Tree::of(&texts);
        let mut rng = Rng(3);
        let (l, h, m) = random_case(&mut rng, texts.len(), t.groups());
        let sc = Scores::Tree { leaf: &l, groups: &h, tree: &t, beta: 0.25 };
        let run = |seed: u64| {
            let mut r = Rng(seed);
            (0..2000).map(|_| draw(&sc, &mut m.clone(), &mut r, false, None, |_, _, _| true).0).collect::<Vec<_>>()
        };
        let a = run(5);
        assert_eq!(a, run(5));
        assert_ne!(a, run(6));
        // The draws follow the joint: the most likely move comes up about as often as it should.
        let j = joint(&l, &h, &t, &m, 0.25);
        let best = choose_joint(&j, None).unwrap();
        let seen = a.iter().filter(|&&x| x == best).count() as f64 / a.len() as f64;
        assert!((seen - j[best].exp()).abs() < 0.05, "{seen} vs {}", j[best].exp());
        // Greedy: the most likely, as the flat draw does.
        assert_eq!(draw(&sc, &mut m.clone(), &mut Rng(1), true, None, |_, _, _| true).0, best);
    }

    /// `tiny()` as a tree file: version 2, two group outputs Wg = [[1, 0], [0, -2]], bg = [0.5, 0].
    fn tiny_tree(beta: f32) -> Vec<u8> {
        let mut b = tiny();
        b[4..8].copy_from_slice(&2u32.to_le_bytes());
        let mut head = b[..28].to_vec();
        head.extend_from_slice(&2u32.to_le_bytes());
        head.extend_from_slice(&beta.to_le_bytes());
        head.extend_from_slice(&b[28..]);
        for v in [1f32, 0., 0., -2., 0.5, 0.] {
            head.extend_from_slice(&v.to_le_bytes());
        }
        head
    }

    #[test]
    fn a_flat_file_reads_as_before_and_a_tree_file_adds_its_groups_and_beta() {
        let flat = Net::parse(&tiny(), 2, 3, 1234).unwrap();
        assert_eq!((flat.groups, flat.beta), (0, 1.0));
        let (l, g) = flat.forward_all(&[0.5, 1.0]);
        assert_eq!(l, flat.forward(&[0.5, 1.0]));
        assert!(g.is_empty());
        let tree = Net::parse(&tiny_tree(0.5), 2, 3, 1234).unwrap();
        assert_eq!((tree.groups, tree.beta), (2, 0.5));
        let (l2, g2) = tree.forward_all(&[0.5, 1.0]);
        assert_eq!(l2, l);
        // h2 = [0, c] (the_forward_pass_is_the_hand_computed_one): groups [0.5, -2c].
        let c = (0.5 * 0.5f32.tanh()).tanh();
        assert!((g2[0] - 0.5).abs() < 1e-6 && (g2[1] + 2.0 * c).abs() < 1e-6, "{g2:?}");
        // Cut short, or a version this agent does not know: refused.
        let b = tiny_tree(0.5);
        assert!(Net::parse(&b[..b.len() - 4], 2, 3, 0).is_err());
        let mut v3 = b.clone();
        v3[4..8].copy_from_slice(&3u32.to_le_bytes());
        assert!(Net::parse(&v3, 2, 3, 0).is_err());
        assert!(Net::parse(&tiny_tree(f32::NAN), 2, 3, 0).is_err());
        // A flat file's draws are the flat softmax's, number for number.
        let m = [true, true, true];
        for seed in 0..50 {
            let (mut r1, mut r2) = (Rng(seed), Rng(seed));
            let u = r1.next_f64();
            assert_eq!(draw(&Scores::Flat(&l), &mut m.clone(), &mut r2, false, None, |_, _, _| true).0, choose(&l, &m, Some(u)).unwrap());
        }
    }

    /// The offline cross-check with the trainer's `tree.joint` (run by hand:
    /// `SHC_TREE_CHECK=DIR cargo test -p shc-agent -- --ignored tree_check`). DIR holds
    /// weights.bin, actions.txt (one action text a line) and rows.bin (u32 n, n_obs, n_act, then per
    /// row f32 obs[n_obs] and u8 mask[n_act]); it gets out.bin, per row f32 logits[n_act],
    /// f32 groups[n_groups], f64 joint[n_act] (-inf: not allowed), and the draw of `u` = 0.5.
    #[test]
    #[ignore]
    fn tree_check() {
        let Ok(dir) = std::env::var("SHC_TREE_CHECK") else { return };
        let p = std::path::Path::new(&dir);
        let w = std::fs::read(p.join("weights.bin")).unwrap();
        let texts: Vec<String> = std::fs::read_to_string(p.join("actions.txt")).unwrap().lines().map(|l| l.to_string()).collect();
        let rows = std::fs::read(p.join("rows.bin")).unwrap();
        let (n, n_obs, n_act) = (u32_at(&rows, 0) as usize, u32_at(&rows, 4) as usize, u32_at(&rows, 8) as usize);
        let net = Net::parse(&w, n_obs, n_act, u32_at(&w, 8)).unwrap();
        let tree = Tree::of(&texts);
        assert_eq!(texts.len(), n_act);
        assert_eq!(net.groups, tree.groups());
        let mut out = Vec::new();
        let mut at = 12;
        for _ in 0..n {
            let obs: Vec<f32> = rows[at..at + 4 * n_obs].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            at += 4 * n_obs;
            let mask: Vec<bool> = rows[at..at + n_act].iter().map(|&b| b != 0).collect();
            at += n_act;
            let (l, g) = net.forward_all(&obs);
            let j = joint(&l, &g, &tree, &mask, net.beta as f64);
            for v in &l {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for v in &g {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for v in &j {
                out.extend_from_slice(&v.to_le_bytes());
            }
            let sc = Scores::Tree { leaf: &l, groups: &g, tree: &tree, beta: net.beta as f64 };
            out.extend_from_slice(&(sc.choose(&mask, Some(0.5)).map_or(-1, |a| a as i32)).to_le_bytes());
        }
        std::fs::write(p.join("out.bin"), out).unwrap();
    }

    /// The layer as it was written before: one output at a time.
    fn layer_before(p: &[f32], at: &mut usize, x: &[f32], out: usize, tanh: bool) -> Vec<f32> {
        let n = x.len();
        let w = &p[*at..*at + out * n];
        let b = &p[*at + out * n..*at + out * n + out];
        *at += out * n + out;
        (0..out)
            .map(|j| {
                let row = &w[j * n..(j + 1) * n];
                let s = row.iter().zip(x).fold(b[j], |s, (w, x)| s + w * x);
                if tanh {
                    s.tanh()
                } else {
                    s
                }
            })
            .collect()
    }

    fn noise(n: usize, seed: u64) -> Vec<f32> {
        let mut r = Rng(seed);
        // (Spread over many sizes, zeros and signs among them, so that rounding shows.)
        (0..n).map(|i| if i % 7 == 0 { 0.0 } else { ((r.next_f64() - 0.5) * 2f64.powi((i % 23) as i32 - 11)) as f32 }).collect()
    }

    #[test]
    fn the_layer_side_by_side_gives_every_output_bit_for_bit_as_before() {
        for (n, out) in [(2533, 256), (256, 1023), (13, 7), (9, 8), (1, 17), (5, 0)] {
            let p = noise(out * n + out, n as u64 * 31 + out as u64);
            let x = noise(n, 7 + n as u64);
            for tanh in [false, true] {
                let (mut a, mut b) = (0, 0);
                let (now, before) = (layer(&p, &mut a, &x, out, tanh), layer_before(&p, &mut b, &x, out, tanh));
                assert_eq!(a, b);
                assert_eq!(now.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), before.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "{n} -> {out}");
            }
        }
    }

    /// (`cargo test layer_timing -- --ignored --nocapture`: the run's first layer.)
    #[test]
    #[ignore]
    fn layer_timing() {
        let (n, out) = (2533, 256);
        let p = noise(out * n + out, 1);
        let x = noise(n, 2);
        let t = std::time::Instant::now();
        for _ in 0..50 {
            std::hint::black_box(layer_before(&p, &mut 0, &x, out, true));
        }
        let a = t.elapsed() / 50;
        let t = std::time::Instant::now();
        for _ in 0..50 {
            std::hint::black_box(layer(&p, &mut 0, &x, out, true));
        }
        println!("before {:?} now {:?}", a, t.elapsed() / 50);
    }
}

#[cfg(test)]
mod hands_tests {
    use super::*;

    /// A small list: fletcher (kind 12), woodcutter (3), hovel (1); goods wood, bows, crossbows.
    fn small(hands: bool) -> Space {
        Space {
            types: vec![(50, 12), (51, 3), (54, 1)],
            goods: vec![("wood".into(), 2), ("bows".into(), 17), ("crossbows".into(), 18)],
            sleep: vec![12, 3],
            hands,
            ..Space::default()
        }
    }

    fn names_texts(s: &Space) -> (Vec<String>, Vec<String>, u32) {
        let names = obs_names(s);
        let texts: Vec<String> = actions(s).iter().map(|&a| text(s, a)).collect();
        let h = spec_hash(&names, &texts);
        (names, texts, h)
    }

    #[test]
    fn with_hands_off_nothing_changes_and_on_everything_new_comes_last() {
        for base in [small(false), Space { layout: true, info: true, wealth: true, high: vec![0], ..small(false) }] {
            let on = Space { hands: true, ..base.clone() };
            let (n0, a0, h0) = names_texts(&base);
            let (n1, a1, h1) = names_texts(&on);
            assert_ne!(h0, h1);
            assert_eq!(&a1[..a0.len()], &a0[..]);
            assert_eq!(&n1[..n0.len()], &n0[..]);
            let new: Vec<&str> = a1[a0.len()..].iter().map(|s| s.as_str()).collect();
            assert_eq!(&new[..9], ["delete 50 newest", "delete 50 oldest", "delete 50 idle", "delete 51 newest", "delete 51 oldest", "delete 51 idle", "delete 54 newest", "delete 54 oldest", "delete 54 idle"]);
            assert_eq!(&new[9..11], ["make 50 bows", "make 50 crossbows"]);
            assert_eq!(&new[11..19], ["side any", "side north", "side east", "side south", "side west", "reach near", "reach mid", "reach far"]);
            assert_eq!(&new[19..23], ["market buy wood 50", "market buy wood 100", "market sell wood 50", "market sell wood 100"]);
            assert_eq!(new.len(), 19 + 12 + 12);
            assert_eq!(&new[31..35], ["build 50 near trees2", "build 50 near trees3", "build 50 near stone2", "build 50 near iron2"]);
            // build_index agrees with the list for the new anchors.
            let acts = actions(&on);
            for t in 0..3 {
                for &a in &MORE_ANCHORS {
                    assert_eq!(acts[build_index(&on, t, a).unwrap()], Act::Build { t, anchor: a });
                }
                assert_eq!(build_index(&base, t, A_TREES2), None);
            }
            assert_eq!(observe(&on, &Town { anchors: [false; N_ANCHORS], ..Town::default() }).len(), n1.len());
            let extra: Vec<&str> = n1[n0.len()..].iter().map(|s| s.as_str()).collect();
            assert_eq!(&extra[..10], ["makes:50:bows", "makes:50:crossbows", "side:any", "side:north", "side:east", "side:south", "side:west", "reach:near", "reach:mid", "reach:far"]);
            let at = extra.iter().position(|&n| n == "anchor:trees2").unwrap();
            assert_eq!(at, if on.info { 10 + 4 * 4 + 4 } else { 10 });
            assert_eq!(&extra[at..at + 5], ["anchor:trees2", "dist:trees2", "free10:trees2", "free40:trees2", "own10:trees2"]);
        }
    }

    #[test]
    fn the_hands_mask_offers_a_delete_only_with_a_building_and_never_the_setting_in_force() {
        let s = small(true);
        let acts = actions(&s);
        let mut t = Town { del_ok: vec![[true, true, false, false], [false; 4], [false; 4]], make_now: vec![0, 0, 0], side_now: 2, reach_now: 0, ..Town::default() };
        t.anchors[A_TREES2] = true;
        t.afford = vec![true; 3];
        t.built = vec![0; 3];
        let m = mask(&acts, &t);
        let on = |a: Act| m[acts.iter().position(|&b| b == a).unwrap()];
        assert!(on(Act::Delete { t: 0, which: 0 }) && on(Act::Delete { t: 0, which: 1 }) && !on(Act::Delete { t: 0, which: 2 }));
        assert!(!on(Act::Delete { t: 1, which: 0 }));
        assert!(!on(Act::Make { t: 0, p: 0 }) && on(Act::Make { t: 0, p: 1 }));
        assert!(!on(Act::Side(2)) && on(Act::Side(0)) && !on(Act::Reach(0)) && on(Act::Reach(2)));
        assert!(on(Act::Build { t: 1, anchor: A_TREES2 }) && !on(Act::Build { t: 1, anchor: A_TREES3 }));
    }

    #[test]
    fn a_side_is_a_half_and_a_reach_starts_further_out() {
        assert!(in_zone(0, 0, 0, 0) && in_zone(5, -5, 1, 0) && !in_zone(5, 0, 1, 0));
        assert!(in_zone(3, 0, 2, 0) && !in_zone(-3, 0, 2, 0) && in_zone(0, 1, 3, 0) && in_zone(-1, 9, 4, 0));
        assert!(!in_zone(11, 0, 0, 1) && in_zone(12, 0, 0, 1) && in_zone(-3, 25, 0, 2) && !in_zone(24, 24, 0, 2));
    }

    #[test]
    fn groves_are_clusters_of_ten_by_their_tree_nearest_home_without_the_trees_anchor_s() {
        // Home (100, 100). Grove A (the anchor's) at x 100..105, y 120; B at x 60..69, y 100
        // (nearest tree (69, 100), 31 away); C at x 150..159, y 150 (50 away); D: 5 trees, too
        // few; E two rows 4 apart join into one grove of 10 at y 30; F two rows 5 apart stay two
        // groves of 5, too few.
        let mut trees: Vec<(i32, i32)> = (100..110).map(|x| (x, 120)).collect();
        trees.extend((60..70).map(|x| (x, 100)));
        trees.extend((150..160).map(|x| (x, 150)));
        trees.extend((0..5).map(|x| (100 + x, 80)));
        trees.extend((0..5).map(|x| (200 + 2 * x, 30)).chain((0..5).map(|x| (200 + 2 * x, 34))));
        trees.extend((0..5).map(|x| (300 + 2 * x, 300)).chain((0..5).map(|x| (300 + 2 * x, 305))));
        let g = groves(&trees, (100, 100), Some((100, 120)));
        assert_eq!(g, [(69, 100), (150, 150), (200, 30)]);
        assert_eq!(groves(&trees, (100, 100), None), []);
        // Ores: patches by 8-connection; the second nearest's tile nearest home.
        let ore = [(10, 10), (11, 11), (40, 40), (41, 40), (90, 95)];
        assert_eq!(second_patch(&ore, (100, 100)), Some((40, 40)));
    }
}

#[cfg(test)]
mod ground_tests {
    use super::*;
    use std::collections::HashMap;

    /// Hovel (kind 1, 4x4), stockpile (kind 10, 5), wheat farm (kind 30, 9), two gardens of one
    /// kind (66; 2x2 and 4x4), iron mine (kind 5, 4).
    fn small(ground: bool) -> Space {
        Space {
            types: vec![(54, 1), (52, 10), (70, 30), (160, 66), (169, 66), (90, 5)],
            goods: vec![("wood".into(), 2)],
            sleep: vec![1],
            sizes: vec![4, 5, 9, 2, 4, 4],
            ground,
            ..Space::default()
        }
    }

    #[test]
    fn with_jobs_off_nothing_changes_and_on_its_inputs_come_last() {
        // (hovel: no workers; the two gardens: none either; the second of a kind is left out)
        let base = Space { workers: vec![false, false, true, false, false, true], ..small(true) };
        let on = Space { jobs: true, ..base.clone() };
        let (n0, n1) = (obs_names(&base), obs_names(&on));
        assert_eq!(&n1[..n0.len()], &n0[..]);
        assert_eq!(&n1[n0.len()..], ["ahead:70", "ahead:90", "unfilled:70", "unfilled:90"]);
        assert_eq!(actions(&on), actions(&base));
        let t = Town { anchors: [false; N_ANCHORS], ..Town::default() };
        // Wheat farm (kind 30) before the iron mine (5) in the game's order: 2 open farm jobs and
        // 3 open mine jobs, 4 peasants waiting.
        let busy = Town { open_jobs: vec![(5, 3), (30, 2)], idle: 4, ..t.clone() };
        assert_eq!(observe(&base, &busy)[..n0.len()], observe(&on, &busy)[..n0.len()]);
        let got = &observe(&on, &busy)[n0.len()..];
        let want = [slog(2, AHEAD_CAP), slog(5, AHEAD_CAP), 0.0, slog(1, AHEAD_CAP)];
        assert_eq!(got, &want[..]);
        assert!(observe(&on, &t)[n0.len()..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn the_job_order_names_each_kind_once_and_food_comes_before_weapons() {
        let mut seen = JOB_ORDER.to_vec();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), JOB_ORDER.len());
        let at = |k: i64| JOB_ORDER.iter().position(|&o| o == k).unwrap();
        assert!(at(34) < at(13) && at(32) < at(12) && at(13) < at(22));       // mill < blacksmith, orchard < fletcher, blacksmith < inn
        // (blacksmith: the mill's 3 and its own 1. An unlisted kind: every listed one and its own, not another unlisted one's.)
        assert_eq!(ahead(&[13, 99], &[(34, 3), (13, 1), (22, 4), (36, 5), (99, 2)]), vec![4, 10]);
    }

    #[test]
    fn with_ground_off_nothing_changes_and_on_its_inputs_come_last() {
        for base in [small(false), Space { layout: true, info: true, wealth: true, hands: true, army: true, high: vec![0], ..small(false) }] {
            let on = Space { ground: true, ..base.clone() };
            let (n0, n1) = (obs_names(&base), obs_names(&on));
            assert_eq!(&n1[..n0.len()], &n0[..]);
            let new: Vec<&str> = n1[n0.len()..].iter().map(|s| s.as_str()).collect();
            assert_eq!(new.len(), 18);
            assert_eq!(&new[..6], ["under_stone:54", "under_stone:52", "under_stone:70", "under_stone:160", "under_stone:169", "under_stone:90"]);
            assert_eq!(new[6], "under_iron:54");
            assert_eq!(new[17], "under_farm:90");
            assert_eq!(actions(&on), actions(&base));
            assert_ne!(spec_hash(&n0, &Vec::<String>::new()), spec_hash(&n1, &Vec::<String>::new()));
            // Off, what is under his buildings is no input; on, it is read back at the end.
            let t = Town { anchors: [false; N_ANCHORS], ..Town::default() };
            let full = Town { under: vec![[36, 0, 0], [0, 0, 0], [0, 0, 81], [0; 3], [0; 3], [0, 16, 0]], ..t.clone() };
            assert_eq!(observe(&base, &full), observe(&base, &t));
            let (o0, o1) = (observe(&base, &t), observe(&on, &full));
            assert_eq!(o1.len(), n1.len());
            assert_eq!(&o1[..o0.len()], &o0[..]);
            let at = |n: &str| o1[n1.iter().position(|x| x == n).unwrap()];
            assert_eq!(at("under_stone:54"), slog(36, 500.0));
            assert_eq!(at("under_farm:70"), slog(81, 2000.0));
            assert_eq!(at("under_iron:90"), slog(16, 500.0));
            assert_eq!(at("under_stone:52"), 0.0);
        }
    }

    #[test]
    fn the_tiles_under_his_buildings_are_their_own_tiles_and_a_farm_s_square() {
        // A made-up map 40 x 20 (tiles outside it: off the map). Records: (id, kind, x, y).
        let mut bld: HashMap<(i32, i32), i64> = HashMap::new();
        let mut put = |id: i64, x: i32, y: i32, side: i32| {
            for v in y..y + side {
                for u in x..x + side {
                    bld.insert((u, v), id);
                }
            }
        };
        put(1, 2, 2, 4); // hovel
        put(8, 6, 2, 4); // a second hovel against it
        // A stockpile at (10, 10): four 2x2 piles, a lane of no record at x 12 and y 12.
        put(2, 10, 10, 2);
        put(3, 13, 10, 2);
        put(4, 10, 13, 2);
        put(5, 13, 13, 2);
        put(6, 20, 0, 3); // a wheat farm's hut at its corner; its field holds no record
        put(9, 30, 5, 4); // a garden of the larger size
        put(10, -2, 16, 4); // an iron mine at the map's edge, half off it
        let recs = [(1, 1, 2, 2), (8, 1, 6, 2), (2, 10, 10, 10), (3, 10, 13, 10), (4, 10, 10, 13), (5, 10, 13, 13), (6, 30, 20, 0), (7, 30, 20, 10), (9, 66, 30, 5), (10, 5, -2, 16)];
        let stone = |x: i32, y: i32| (x == 3 && (2..6).contains(&y)) || x == 12 || y == 12 || (x, y) == (6, 2);
        let iron = |x: i32, y: i32| x <= 1 && y >= 16;
        let farm = |x: i32, y: i32| (18..=30).contains(&x) && y < 9;
        let at = |x: i32, y: i32| {
            ((0..40).contains(&x) && (0..20).contains(&y)).then(|| (bld.get(&(x, y)).copied().unwrap_or(0), [stone(x, y), iron(x, y), farm(x, y)]))
        };
        let u = under(&small(true), &recs, at);
        // Hovels: 4 stone tiles in the first, 1 in the second (each tile once).
        assert_eq!(u[0], [5, 0, 0]);
        // The stockpile's lane is stone, and no pile stands on it.
        assert_eq!(u[1], [0, 0, 0]);
        // The farm: its 9x9 from its corner (y 0..8 farm ground, x 20..28): 81; the second
        // record's hut is not on the map there: nothing.
        assert_eq!(u[2], [0, 0, 81]);
        // Both garden types count the garden's 16 tiles (farm ground at x 30 only: 4).
        assert_eq!(u[3], [0, 0, 4]);
        assert_eq!(u[4], u[3]);
        // The mine: its 2 columns on the map, 4 rows of iron.
        assert_eq!(u[5], [0, 8, 0]);
        // His records only: none, nothing.
        assert_eq!(under(&small(true), &[], at), vec![[0; 3]; 6]);
    }
}
