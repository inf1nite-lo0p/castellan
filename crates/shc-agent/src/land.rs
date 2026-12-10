//! The map as a player sees it, once per map: the ground of every tile, its height, where a
//! walker may step, the game's own walking regions, every tree and ore, each player's keep,
//! campfire, stockpile and granary, and how far a walker from the keep and the stockpile has to
//! go to each resource. Facts only: nothing here says what is good.
//!
//! Everything is read in place from the game's per-tile arrays (atlas/mechanics/map_data.md in
//! the trainer's notes has how each was found and checked). A tile (x, y) of the 400x400 grid is
//! on the map when `VALID[y * 400 + x] != 0`; its index in every per-tile array is
//! `ROWS[y].start + x` (ROWS: 12-byte entries, the first i32 the start).
//!
//! Walking: the game keeps, for every tile, a byte with one bit per direction a walker may step
//! out of it (`WALK`, bit k = direction `DIRS[k]`). It is computed by the game (0x491B90) from
//! the tile flags (buildings, trees, rock, cliff lines, walls) and the height: a step may not
//! climb or drop more than 16. The game also labels every tile with a region (`REGION`): the
//! tiles a walker can reach from each other share it (0: none). A breadth-first search over
//! `WALK` from one tile reaches exactly the tiles of its region (checked on Aw-Lub for all
//! three large regions), so distances here are that search's step counts (8 directions, every
//! step the same: atlas/mechanics/map.md measured walks against it).


use shc_core::addresses::Layout;
use shc_core::json::{array, Obj};

pub const MAP: u32 = 0xFB_B5E8;
const ROWS: u32 = 0xB3_2340;
const VALID: u32 = 0x9A_9CD8;
const FLAGS: u32 = MAP + 0x16_5160; // u32
const GROUND: u32 = MAP + 0x1B_3FE0; // u8
const BUILDING: u32 = MAP + 0x20_29B0; // i16: building record id
const HEIGHT: u32 = MAP + 0x29_FA30; // u8
const REGION: u32 = MAP + 0x36_3ED0; // i16
const WALK: u32 = MAP + 0x38_B2F0; // u8: one bit per direction
pub const SIZE: i32 = 400;

/// The map's objects (trees): records of 0x9C bytes at `OBJECTS + id * 0x9C`, id 1..; the
/// table's i32 at +0x10 is one past the highest id in use (the game's allocator, 0x4E9640).
pub const OBJECTS: u32 = 0x161_BEE0;
pub const OBJECT_STRIDE: u32 = 0x9C;
const OBJECT_MAX: u32 = 2000;
// Object record fields (i16): +0x60 state (0 free), +0x62 kind, +0x7E x, +0x80 y, +0x92 1/2
// while a woodcutter cuts it (0 untouched), +0x94 cuts left (9 for a grown tree, falls by one a
// chop), +0x96 cuts when whole, +0x9C stage (3 standing, 5 felled until the record goes).
pub const OBJ_STATE: u32 = 0x60;
pub const OBJ_KIND: u32 = 0x62;
pub const OBJ_X: u32 = 0x7E;
pub const OBJ_Y: u32 = 0x80;
pub const OBJ_CUT: u32 = 0x92;
pub const OBJ_LEFT: u32 = 0x94;
pub const OBJ_FULL: u32 = 0x96;
pub const OBJ_STAGE: u32 = 0x9C;

/// Direction k of the walk byte's bit k: (dx, dy). The game's table at 0x6777EC.
pub const DIRS: [(i32, i32); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

// Tile flags (`FLAGS`) a player sees as resources.
pub const F_STONE: u32 = 0x2_0000; // a quarry's 6x6 must hold a whole core of these (map.md)
pub const F_IRON: u32 = 0x8_0000; // an iron mine's 4x4 must hold a whole core
/// Pitch: on Marshy Mayhem a pitch rig was accepted on 40 of 40 tiles with this flag and on 5 of
/// 40 marsh tiles without it (within reach of one); they lie inside the marsh (0x2000_0000).
pub const F_PITCH: u32 = 0x8000_0000;

// Building kinds.
const KEEP: i64 = 41;
const CAMPFIRE: i64 = 55;
const PILE: i64 = 10;
const GRANARY: i64 = 19;

fn r8(a: u32) -> i64 {
    unsafe { *(a as *const u8) as i64 }
}
fn r16(a: u32) -> i64 {
    unsafe { (a as *const i16).read_unaligned() as i64 }
}
fn r32(a: u32) -> i64 {
    unsafe { (a as *const u32).read_unaligned() as i64 }
}

pub fn on_map(x: i32, y: i32) -> bool {
    (0..SIZE).contains(&x) && (0..SIZE).contains(&y) && r8(VALID + (y * SIZE + x) as u32) != 0
}

/// A tile's index in the per-tile arrays (on the map only).
pub fn index(x: i32, y: i32) -> u32 {
    (unsafe { ((ROWS + 12 * y as u32) as *const i32).read_unaligned() } + x) as u32
}

pub fn walk(x: i32, y: i32) -> i64 {
    r8(WALK + index(x, y))
}
pub fn flags(x: i32, y: i32) -> i64 {
    r32(FLAGS + 4 * index(x, y))
}
/// The building record standing on a tile (0: none).
pub fn building_at(x: i32, y: i32) -> i64 {
    r16(BUILDING + 2 * index(x, y))
}

/// The ground byte (16 oasis and 128 grass take farms; see `map` in the help).
pub fn ground(x: i32, y: i32) -> i64 {
    r8(GROUND + index(x, y))
}
pub fn region(x: i32, y: i32) -> i64 {
    r16(REGION + 2 * index(x, y))
}

/// One layer as run-length rows: for each y, `[x0, v, n, v, n, ...]` from the first tile on the
/// map in that row (`[]` for a row with none): n tiles of value v, then the next run.
fn rle(f: impl Fn(i32, i32) -> i64) -> String {
    let mut rows = Vec::with_capacity(SIZE as usize);
    for y in 0..SIZE {
        let mut row: Vec<i64> = Vec::new();
        let mut run: Option<(i64, i64)> = None;
        for x in 0..SIZE {
            if !on_map(x, y) {
                continue;
            }
            if row.is_empty() {
                row.push(x as i64);
            }
            let v = f(x, y);
            run = match run {
                Some((rv, n)) if rv == v => Some((rv, n + 1)),
                Some((rv, n)) => {
                    row.push(rv);
                    row.push(n);
                    Some((v, 1))
                }
                None => Some((v, 1)),
            };
        }
        if let Some((rv, n)) = run {
            row.push(rv);
            row.push(n);
        }
        rows.push(format!("[{}]", row.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")));
    }
    array(rows)
}

/// Steps from the nearest source to every tile, over the walk bits (-1: not reached), by
/// `y * 400 + x`.
pub fn bfs(sources: &[(i32, i32)]) -> Vec<i32> {
    bfs_on(&Walks::read(), sources)
}

/// The walk bits of every tile, by `y * 400 + x` (0 off the map), read once for several walks,
/// and whether each tile is on the map (`on_map`, kept here so a walk need not read it again);
/// with the bits as a walk follows them (`new`).
#[derive(Clone, PartialEq)]
pub struct Walks(Vec<u8>, Vec<bool>, Vec<u8>);

impl Walks {
    pub fn read() -> Walks {
        let mut v = vec![0u8; (SIZE * SIZE) as usize];
        let mut on = vec![false; (SIZE * SIZE) as usize];
        for y in 0..SIZE {
            for x in 0..SIZE {
                if on_map(x, y) {
                    v[(y * SIZE + x) as usize] = walk(x, y) as u8;
                    on[(y * SIZE + x) as usize] = true;
                }
            }
        }
        Walks::new(v, on)
    }

    /// From the bits and the tiles on the map; the bits a walk follows are the same but those of
    /// the tiles at the grid's edge pointing off the grid (a walk never follows those).
    fn new(bits: Vec<u8>, on: Vec<bool>) -> Walks {
        let mut go = bits.clone();
        for y in 0..SIZE {
            for x in 0..SIZE {
                if x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1 {
                    let i = (y * SIZE + x) as usize;
                    for (k, (dx, dy)) in DIRS.iter().enumerate() {
                        if !((0..SIZE).contains(&(x + dx)) && (0..SIZE).contains(&(y + dy))) {
                            go[i] &= !(1u8 << k);
                        }
                    }
                }
            }
        }
        Walks(bits, on, go)
    }

    /// A hash of every tile's walk bits (FNV-1a over 8-byte words), to tell when they changed.
    pub fn key(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for c in self.0.chunks(8) {
            let mut w = [0u8; 8];
            w[..c.len()].copy_from_slice(c);
            h = (h ^ u64::from_le_bytes(w)).wrapping_mul(0x100000001b3);
        }
        h
    }
}

impl Walks {
    /// Every direction open on every tile of the map: a walk over it gives the Chebyshev distance
    /// (tiles on either axis) to the nearest source, over the map's tiles.
    pub fn open() -> Walks {
        let mut v = vec![0u8; (SIZE * SIZE) as usize];
        let mut on = vec![false; (SIZE * SIZE) as usize];
        for y in 0..SIZE {
            for x in 0..SIZE {
                if on_map(x, y) {
                    v[(y * SIZE + x) as usize] = 0xFF;
                    on[(y * SIZE + x) as usize] = true;
                }
            }
        }
        Walks::new(v, on)
    }

    /// The walk bits of a tile (0 off the map).
    pub fn at(&self, x: i32, y: i32) -> u8 {
        if (0..SIZE).contains(&x) && (0..SIZE).contains(&y) {
            self.0[(y * SIZE + x) as usize]
        } else {
            0
        }
    }
}

/// `bfs_on`, stopped once every tile of `wanted` (indices `y * 400 + x`) has its distance (or
/// the walk is over): the same distances on those tiles as the whole walk gives.
pub fn bfs_until(w: &Walks, sources: &[(i32, i32)], wanted: &[usize]) -> Vec<i32> {
    let mut want = vec![false; (SIZE * SIZE) as usize];
    let mut left = 0usize;
    for &i in wanted {
        if i < want.len() && !want[i] {
            want[i] = true;
            left += 1;
        }
    }
    let (dist, mut q) = seeded(w, sources, |x, y| on_map(x, y));
    for &i in &q {
        if want[i as usize] {
            left -= 1;
        }
    }
    spread(w, dist, &mut q, Some((&want, left)))
}

/// Where a walker starts from or stops at a player's buildings of a kind (`around`).
pub fn sources_of(l: &Layout, player: i64, kind: i64) -> Vec<(i32, i32)> {
    around(l, &all_of(l, player, kind))
}

/// `bfs` over walk bits read before (the same distances: a breadth-first walk's are unique).
/// A walk bit never points off the map (the bits of a tile at the edge were checked against
/// `on_map` here all the same, as `bfs` did).
pub fn bfs_on(w: &Walks, sources: &[(i32, i32)]) -> Vec<i32> {
    let (dist, mut q) = seeded(w, sources, |x, y| on_map(x, y));
    spread(w, dist, &mut q, None)
}

/// While walking, a tile off the map (`OFF`: never reached) and one not reached yet (-1); `spread`
/// gives every `OFF` back as -1.
const OFF: i32 = i32::MIN;

/// The walk's start: distance 0 at each source on the map (`on`), in the sources' order, each
/// once; the queue holding them.
fn seeded(w: &Walks, sources: &[(i32, i32)], on: impl Fn(i32, i32) -> bool) -> (Vec<i32>, Vec<u32>) {
    let mut dist: Vec<i32> = w.1.iter().map(|&o| if o { -1 } else { OFF }).collect();
    let mut q: Vec<u32> = Vec::with_capacity(1 << 15);
    for &(x, y) in sources {
        if on(x, y) {
            let i = (y * SIZE + x) as usize;
            if dist[i] < 0 {
                dist[i] = 0;
                q.push(i as u32);
            }
        }
    }
    (dist, q)
}

/// The index step to each of `DIRS`' neighbours.
const STEP: [isize; 8] = {
    let mut s = [0isize; 8];
    let mut k = 0;
    while k < 8 {
        s[k] = (DIRS[k].1 * SIZE + DIRS[k].0) as isize;
        k += 1;
    }
    s
};

/// The breadth-first walk from the queued tiles over the walk bits (tiles on the map only): a
/// tile is queued when first reached, its neighbours looked at in `DIRS`' order (the set bits only, lowest first; none off
/// the grid: `Walks::new`). With `want` (tiles, how many not yet reached): stopped once
/// none is left, after the tile being looked at (a tile's distance is final when it is set).
fn spread(w: &Walks, dist: Vec<i32>, q: &mut Vec<u32>, want: Option<(&[bool], usize)>) -> Vec<i32> {
    match want {
        Some((v, n)) => spread_as::<true>(w, dist, q, v, n),
        None => spread_as::<false>(w, dist, q, &[], usize::MAX),
    }
}

fn spread_as<const WANT: bool>(w: &Walks, mut dist: Vec<i32>, q: &mut Vec<u32>, want: &[bool], mut left: usize) -> Vec<i32> {
    let mut head = 0;
    while head < q.len() && left > 0 {
        let i = q[head] as usize;
        head += 1;
        let mut m = w.2[i];
        let d = dist[i] + 1;
        while m != 0 {
            let k = m.trailing_zeros() as usize;
            m &= m - 1;
            let j = (i as isize + STEP[k]) as usize;
            if dist[j] == -1 {
                dist[j] = d;
                q.push(j as u32);
                if WANT && want[j] {
                    left -= 1;
                }
            }
        }
    }
    for v in dist.iter_mut() {
        if *v == OFF {
            *v = -1;
        }
    }
    dist
}

/// Where a walker starts from or stops at these buildings: the tiles of their footprints a
/// walker may step out of (a keep's floor) and the tiles touching them that it may.
fn around(l: &Layout, ids: &[i64]) -> Vec<(i32, i32)> {
    if ids.is_empty() {
        return Vec::new();
    }
    let at = |id: i64| {
        let rec = l.buildings + id as u32 * l.building_stride;
        (r16(rec + l.building.x) as i32, r16(rec + l.building.y) as i32)
    };
    // The records' origins, widened by the largest footprint (a keep is up to 15x15).
    let (mut x0, mut y0, mut x1, mut y1) = (SIZE, SIZE, 0, 0);
    for &id in ids {
        let (x, y) = at(id);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let set: std::collections::HashSet<i64> = ids.iter().copied().collect();
    let foot = |x: i32, y: i32| on_map(x, y) && set.contains(&r16(BUILDING + 2 * index(x, y)));
    let mut out = Vec::new();
    for y in y0 - 2..y1 + 18 {
        for x in x0 - 2..x1 + 18 {
            if on_map(x, y) && walk(x, y) != 0 && (foot(x, y) || DIRS.iter().any(|(dx, dy)| foot(x + dx, y + dy))) {
                out.push((x, y));
            }
        }
    }
    out
}

/// The tiles within `reach` tiles (on both axes) of the footprints of all of player `player`'s
/// keeps, campfires, stockpile piles and granaries (the buildings `map`'s `players` rows name). A
/// footprint is the tiles whose building is the record, looked for within 20 tiles of the record's
/// tile on both axes. Measured on Aw-Lub: the Sultan's keep floor (381..387, 194..200) is a walking
/// region of its own, and the east plateau's tiles stop at x 379, one unwalkable column (380) away:
/// touching alone does not reach the plateau, 2 tiles do.
pub fn base_tiles(l: &Layout, player: i64, reach: i32) -> Vec<(i32, i32)> {
    let mut foot = std::collections::BTreeSet::new();
    for id in [KEEP, CAMPFIRE, PILE, GRANARY].iter().flat_map(|&k| all_of(l, player, k)) {
        let rec = l.buildings + id as u32 * l.building_stride;
        let (bx, by) = (r16(rec + l.building.x) as i32, r16(rec + l.building.y) as i32);
        for y in by - 20..=by + 20 {
            for x in bx - 20..=bx + 20 {
                if on_map(x, y) && r16(BUILDING + 2 * index(x, y)) == id {
                    foot.insert((x, y));
                }
            }
        }
    }
    let mut out = std::collections::BTreeSet::new();
    for &(x, y) in &foot {
        for v in y - reach..=y + reach {
            for u in x - reach..=x + reach {
                if on_map(u, v) {
                    out.insert((u, v));
                }
            }
        }
    }
    out.into_iter().collect()
}

/// Steps from a player's keep to every tile (as `from_home`'s first).
pub fn from_keep(l: &Layout, player: i64) -> Vec<i32> {
    bfs(&around(l, &all_of(l, player, KEEP)))
}

/// `from_keep`, from the piles (`from_home`'s second) and `from_granaries` at once, over one read
/// of the walk bits.
#[allow(dead_code)]
pub fn from_all(l: &Layout, player: i64, w: &Walks) -> [Vec<i32>; 3] {
    [KEEP, PILE, GRANARY].map(|k| bfs_on(w, &around(l, &all_of(l, player, k))))
}

/// What the policy's view and layout both search, once a reading and kept while the buildings
/// and the walk bits (`key`) are the same: a player's keep, piles and granaries (`sources_of`)
/// with the walk from the keep, those from the piles and granaries (`stores`, when asked), every
/// building's tiles on the map, the stone ground's tiles (`stone`, when asked).
pub struct Searched {
    key: (u64, u64),
    /// The sources of `from_all`'s three walks (keep, piles, granaries).
    pub src: [Vec<(i32, i32)>; 3],
    pub keep: Vec<i32>,
    /// From the piles, from the granaries (`from_all`'s second and third).
    pub stores: Option<[Vec<i32>; 2]>,
    /// By record id: its tiles on the map (y, then x, rising).
    pub foot: Vec<Vec<(i32, i32)>>,
    /// The tiles on the map with `F_STONE` (y, then x, rising).
    pub stone: Option<Vec<(i32, i32)>>,
}

impl Searched {
    /// Bring `c` up to this reading: made again when `key` (the buildings' signature, the walk
    /// bits' key) changed or a part now asked for is missing.
    pub fn refresh(c: &mut Option<Searched>, l: &Layout, player: i64, key: (u64, u64), w: &Walks, stores: bool, stone: bool) {
        if c.as_ref().is_some_and(|s| s.key == key && (s.stores.is_some() || !stores) && (s.stone.is_some() || !stone)) {
            return;
        }
        let src = [KEEP, PILE, GRANARY].map(|k| around(l, &all_of(l, player, k)));
        let keep = bfs_on(w, &src[0]);
        let stores = stores.then(|| [bfs_on(w, &src[1]), bfs_on(w, &src[2])]);
        let mut foot: Vec<Vec<(i32, i32)>> = Vec::new();
        let mut rock = stone.then(Vec::new);
        for y in 0..SIZE {
            for x in 0..SIZE {
                if !on_map(x, y) {
                    continue;
                }
                let id = building_at(x, y);
                if id > 0 {
                    let id = id as usize;
                    if foot.len() <= id {
                        foot.resize_with(id + 1, Vec::new);
                    }
                    foot[id].push((x, y));
                }
                if let Some(r) = rock.as_mut() {
                    if flags(x, y) as u32 & F_STONE != 0 {
                        r.push((x, y));
                    }
                }
            }
        }
        *c = Some(Searched { key, src, keep, stores, foot, stone: rock });
    }

    /// A record's tiles on the map.
    pub fn foot_of(&self, id: i64) -> &[(i32, i32)] {
        usize::try_from(id).ok().and_then(|i| self.foot.get(i)).map_or(&[], |v| &v[..])
    }
}

/// Steps from a player's granaries (all of them) to every tile.
#[allow(dead_code)]
pub fn from_granaries(l: &Layout, player: i64) -> Vec<i32> {
    bfs(&around(l, &all_of(l, player, GRANARY)))
}

/// Steps from a player's keep and from its stockpiles (all piles) to every tile.
pub fn from_home(l: &Layout, player: i64) -> (Vec<i32>, Vec<i32>) {
    (bfs(&around(l, &all_of(l, player, KEEP))), bfs(&around(l, &all_of(l, player, PILE))))
}

/// Steps from `dist`'s sources to a resource tile: to the tile itself if walkable, else to the
/// nearest walkable tile touching it (where a worker stands to work it). -1: not reachable.
pub fn to(dist: &[i32], x: i32, y: i32) -> i64 {
    let at = |x: i32, y: i32| if on_map(x, y) { dist[(y * SIZE + x) as usize] } else { -1 };
    let mut best = at(x, y);
    for (dx, dy) in DIRS {
        let d = at(x + dx, y + dy);
        if d >= 0 && (best < 0 || d < best) {
            best = d;
        }
    }
    best as i64
}

/// A player's buildings that matter to the map: (kind, id, x, y), first record of each kind.
fn landmarks(l: &Layout, player: i64) -> [(i64, i64, i64); 4] {
    let mut out = [(0, 0, 0); 4];
    let last = (r32(l.buildings) as u32).min(10_000);
    for id in 1..=last {
        let rec = l.buildings + id * l.building_stride;
        if r16(rec + l.building.owner) != player {
            continue;
        }
        let slot = match r16(rec + l.building.kind) {
            KEEP => 0,
            CAMPFIRE => 1,
            PILE => 2,
            GRANARY => 3,
            _ => continue,
        };
        if out[slot].0 == 0 {
            out[slot] = (id as i64, r16(rec + l.building.x), r16(rec + l.building.y));
        }
    }
    out
}

/// The ids of all of a player's buildings of one kind (a stockpile is four piles).
fn all_of(l: &Layout, player: i64, kind: i64) -> Vec<i64> {
    let last = (r32(l.buildings) as u32).min(10_000);
    (1..=last)
        .filter(|&id| {
            let rec = l.buildings + id * l.building_stride;
            r16(rec + l.building.owner) == player && r16(rec + l.building.kind) == kind
        })
        .map(|id| id as i64)
        .collect()
}

/// Each live object (tree): (id, record address).
pub fn objects(mut each: impl FnMut(u32, u32)) {
    let last = (r32(OBJECTS + 0x10) as u32).min(OBJECT_MAX + 1);
    for id in 1..last {
        let rec = OBJECTS + id * OBJECT_STRIDE;
        if r16(rec + OBJ_STATE) != 0 {
            each(id, rec);
        }
    }
}

pub const COLUMNS: &str = "layers: rows [x0, v, n, v, n, ...] per y (n tiles of value v from x0); \
objects (trees: stage 3 standing, 5 felled; other kinds, e.g. 16..19 with state 4 and stage 4, are not trees seen cut): \
[id, x, y, kind, state, stage, cuts_left, cuts_full, cut, steps_keep, steps_stockpile]; \
stone, iron, pitch: [x, y, steps_keep, steps_stockpile] (core tiles); \
players: [player, keep_x, keep_y, campfire_x, campfire_y, stockpile_x, stockpile_y, granary_x, granary_y] (0 0: none)";

/// The whole map. Game thread.
pub fn json(l: &Layout, player: u32) -> String {
    let p = player as i64;
    let (from_keep, from_pile) = from_home(l, p);

    let mut trees = Vec::new();
    objects(|id, rec| {
        let (x, y) = (r16(rec + OBJ_X) as i32, r16(rec + OBJ_Y) as i32);
        trees.push(format!(
            "[{id},{x},{y},{},{},{},{},{},{},{},{}]",
            r16(rec + OBJ_KIND),
            r16(rec + OBJ_STATE),
            r16(rec + OBJ_STAGE),
            r16(rec + OBJ_LEFT),
            r16(rec + OBJ_FULL),
            r16(rec + OBJ_CUT),
            to(&from_keep, x, y),
            to(&from_pile, x, y)
        ));
    });
    let (mut stone, mut iron, mut pitch) = (Vec::new(), Vec::new(), Vec::new());
    for y in 0..SIZE {
        for x in 0..SIZE {
            if !on_map(x, y) {
                continue;
            }
            let f = flags(x, y) as u32;
            let row = || format!("[{x},{y},{},{}]", to(&from_keep, x, y), to(&from_pile, x, y));
            if f & F_STONE != 0 {
                stone.push(row());
            }
            if f & F_IRON != 0 {
                iron.push(row());
            }
            if f & F_PITCH != 0 {
                pitch.push(row());
            }
        }
    }
    let players: Vec<String> = (1..=l.max_player as i64)
        .map(|q| (q, landmarks(l, q)))
        .filter(|(_, m)| m.iter().any(|b| b.0 > 0))
        .map(|(q, m)| format!("[{q},{},{},{},{},{},{},{},{}]", m[0].1, m[0].2, m[1].1, m[1].2, m[2].1, m[2].2, m[3].1, m[3].2))
        .collect();
    let tiles = (0..SIZE).map(|y| (0..SIZE).filter(|&x| on_map(x, y)).count()).sum::<usize>();
    let reach_keep = |x: i32, y: i32| (from_keep[(y * SIZE + x) as usize] >= 0) as i64;
    Obj::new()
        .bool("ok", true)
        .int("size", SIZE as i64)
        .int("tiles", tiles as i64)
        .int("player", p)
        .str("columns", COLUMNS)
        .raw("height", &rle(|x, y| r8(HEIGHT + index(x, y))))
        .raw("ground", &rle(|x, y| r8(GROUND + index(x, y))))
        .raw("flags", &rle(flags))
        .raw("walk", &rle(walk))
        .raw("region", &rle(region))
        .raw("building", &rle(building_at))
        .raw("reach", &rle(reach_keep))
        .raw("objects", &array(trees))
        .raw("stone", &array(stone))
        .raw("iron", &array(iron))
        .raw("pitch", &array(pitch))
        .raw("players", &array(players))
        .finish()
}

/// Steps from your keep and from your stockpile to tile (x, y) (as in `map`'s resource rows), and
/// its region. Game thread.
pub fn dist_json(l: &Layout, player: u32, x: i32, y: i32) -> Result<String, String> {
    if !on_map(x, y) {
        return Err(format!("tile {x} {y} is not on the map"));
    }
    let (from_keep, from_pile) = from_home(l, player as i64);
    let (k, s) = (to(&from_keep, x, y), to(&from_pile, x, y));
    Ok(Obj::new()
        .bool("ok", true)
        .int("x", x as i64)
        .int("y", y as i64)
        .int("steps_keep", k)
        .int("steps_stockpile", s)
        .int("region", region(x, y))
        .int("walk", walk(x, y))
        .int("height", r8(HEIGHT + index(x, y)))
        .int("ground", r8(GROUND + index(x, y)))
        .int("flags", flags(x, y))
        .finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_key_changes_with_any_tile_s_bits_and_only_then() {
        let mut v = vec![0u8; (SIZE * SIZE) as usize];
        v[5] = 0xFF;
        let on = vec![true; v.len()];
        let a = Walks::new(v.clone(), on.clone());
        assert_eq!(a.key(), Walks::new(v.clone(), on.clone()).key());
        for i in [0usize, 5, 7, 8, 80_001, (SIZE * SIZE) as usize - 1] {
            let mut w = v.clone();
            w[i] ^= 0x10;
            assert_ne!(a.key(), Walks::new(w, on.clone()).key(), "tile {i}");
        }
    }

    /// The walk as it was written before (every direction, every tile's edge checked), with the
    /// sources' on-the-map test given: the reference the faster walk must equal value for value.
    fn walk_before(w: &Walks, sources: &[(i32, i32)], wanted: Option<&[usize]>) -> Vec<i32> {
        let mut dist = vec![-1i32; (SIZE * SIZE) as usize];
        let mut want = vec![false; dist.len()];
        let mut left = usize::MAX;
        if let Some(wanted) = wanted {
            left = 0;
            for &i in wanted {
                if i < want.len() && !want[i] {
                    want[i] = true;
                    left += 1;
                }
            }
        }
        let mut q: Vec<u32> = Vec::new();
        for &(x, y) in sources {
            let i = (y * SIZE + x) as usize;
            if w.1[i] && dist[i] < 0 {
                dist[i] = 0;
                q.push(i as u32);
                if want[i] {
                    left -= 1;
                }
            }
        }
        let mut head = 0;
        while head < q.len() && left > 0 {
            let i = q[head] as usize;
            head += 1;
            let (x, y) = (i as i32 % SIZE, i as i32 / SIZE);
            let m = w.0[i];
            let d = dist[i] + 1;
            for (k, (dx, dy)) in DIRS.iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if m >> k & 1 == 1 && (0..SIZE).contains(&nx) && (0..SIZE).contains(&ny) {
                    let j = (ny * SIZE + nx) as usize;
                    if dist[j] < 0 && w.1[j] {
                        dist[j] = d;
                        q.push(j as u32);
                        if want[j] {
                            left -= 1;
                        }
                    }
                }
            }
        }
        dist
    }

    #[test]
    fn the_faster_walk_gives_every_tile_the_same_value_as_the_walk_before_whole_or_stopped() {
        // Random walk bits, edges included (bits pointing off the map and onto tiles off it).
        let mut seed = 0x2545F4914F6CDD1Du64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..6 {
            let n = (SIZE * SIZE) as usize;
            let open = round % 3;
            let bits: Vec<u8> = (0..n).map(|_| if open == 0 { 0xFF } else { (rnd() as u8) | (rnd() as u8) }).collect();
            let on: Vec<bool> = (0..n).map(|i| open == 0 || rnd() % 50 != 0 || i % 400 == 0).collect();
            let w = Walks::new(bits, on);
            let sources: Vec<(i32, i32)> = (0..1 + round * 3).map(|_| ((rnd() % 400) as i32, (rnd() % 400) as i32)).chain([(0, 0), (399, 399)]).collect();
            let wanted: Vec<usize> = (0..round * 20).map(|_| (rnd() % n as u64) as usize).collect();
            let (dist, mut q) = seeded(&w, &sources, |x, y| w.1[(y * SIZE + x) as usize]);
            assert_eq!(spread(&w, dist, &mut q, None), walk_before(&w, &sources, None), "whole, round {round}");
            let mut want = vec![false; n];
            let mut left = 0;
            for &i in &wanted {
                if !want[i] {
                    want[i] = true;
                    left += 1;
                }
            }
            let (dist, mut q) = seeded(&w, &sources, |x, y| w.1[(y * SIZE + x) as usize]);
            left -= q.iter().filter(|&&i| want[i as usize]).count();
            assert_eq!(spread(&w, dist, &mut q, Some((&want, left))), walk_before(&w, &sources, Some(&wanted)), "stopped, round {round}");
        }
    }

    /// (`cargo test walk_timing -- --ignored --nocapture`: a whole walk over a 400-tile diamond.)
    #[test]
    #[ignore]
    fn walk_timing() {
        let n = (SIZE * SIZE) as usize;
        let w = Walks::new(vec![0xFF; n], (0..n).map(|i| { let (x, y) = ((i % 400) as i32, (i / 400) as i32); (x - 200).abs() + (y - 200).abs() < 198 }).collect());
        let t = std::time::Instant::now();
        for _ in 0..20 { std::hint::black_box(walk_before(&w, &[(200, 200)], None)); }
        let a = t.elapsed() / 20;
        let t = std::time::Instant::now();
        for _ in 0..20 { let (d, mut q) = seeded(&w, &[(200, 200)], |x, y| w.1[(y * SIZE + x) as usize]); std::hint::black_box(spread(&w, d, &mut q, None)); }
        println!("before {:?} now {:?}", a, t.elapsed() / 20);
    }
}
