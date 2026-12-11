# Map and nature data the agent gives (`map`, `nature`, `traffic`)

Measured 2026-12-09 in window 21828 (Stronghold Crusader 1.1), mostly on Aw-Lub (benchmark preset,
seed 1181, player 1), with Marshy Mayhem, The Forest Oasis, Green Haven and Oasis by the Sea for
what Aw-Lub lacks. Agent code: shc-bridge branch `map-data`, `bridge/shc-agent/src/land.rs` (once
per map) and `nature.rs` (through a game). Scripts: `mech/map_dump.py` (raw dumps),
`map_woodcut.py`, `map_walkcheck.py`, `map_timing.py`, `map_animals.py`, `map_hunt.py`,
`map_other.py`. Raw dumps and results went to the session scratchpad (`mapdata/`); rerun the
scripts to get them again. Everything is a fact read from memory; nothing ranks or judges.

## Commands and snapshot options

| ask | gives | size |
|---|---|---|
| `map` / `snapshot map` | the layers, objects, ores, players' landmarks (below) | Aw-Lub 124 KB JSON; wooded maps 340-510 KB |
| `map X Y` | one tile: `steps_keep`, `steps_stockpile`, `region`, `walk`, `height`, `ground`, `flags` | tiny |
| `nature` / `snapshot nature` | trees now and per hut, units of no player, a series every 200 ticks | ~3 KB |
| `traffic` / `snapshot traffic` | sparse table of where your units walked | 15-40 KB at tick 24,000 |
| waits and rules: `trees`, `trees_near`, `animals` | standing trees on the map; standing within 20 tiles of your woodcutter's huts; units of no player and no building | |

**Layers** are run-length rows: for each y (0..399) `[x0, v, n, v, n, ...]`: starting at the
first on-map tile x0 of that row, n tiles of value v, then the next run (`[]`: no tile on the map).
The map is a diamond in the 400x400 grid (78,804 tiles on Aw-Lub). Decode:

```python
def unrle(rows):                     # {(x, y): v}
    g = {}
    for y, row in enumerate(rows):
        if row:
            x = row[0]
            for v, n in zip(row[1::2], row[2::2]):
                for k in range(n): g[(x + k, y)] = v
                x += n
    return g
```

| layer | what | where in memory (map object 0xFBB5E8 + offset, index = ROWS[y].start + x, ROWS 0xB32340, 12 bytes a row) |
|---|---|---|
| `height` | u8 height. Aw-Lub: 8 low ground, 80 the two side plateaus, 72 their cliff rims; buildings add to it (stockpile 18) | +0x29FA30 (the placement check reads min/max of it over a footprint, 0x4F9590) |
| `ground` | u8 ground type: 16 oasis, 128 grass (both take farms: the game tests 0x90; wheat farms were accepted on samples of both on Marshy Mayhem), 2 earth, 0 sand, 1 / 64 other grounds (Marshy Mayhem), 4 / 8 written by the game for height 80 / 130 (0x510FD0) | +0x1B3FE0 |
| `flags` | u32 tile flags, bits seen: 0x8000 plain ground; 0x1000 tree trunk (and other map objects); 0x2000 grove floor; 0x80 rock; 0x100000 cliff/wall line; 0x20000 stone; 0x80000 iron; **0x80000000 pitch**; 0x20000000 marsh (walkable, nothing built: hovels refused 40/40); 0x10000000 keep floor (walkable); 0x100, 0x400, 0x2, 0x1 building parts | +0x165160 |
| `walk` | u8: bit k set = a walker may step from this tile to its neighbour (dx, dy) = DIRS[k], DIRS = (0,-1),(1,-1),(1,0),(1,1),(0,1),(-1,1),(-1,0),(-1,-1) (the game's table at 0x6777EC). 0 = no step out (trunks, rock, buildings, cliffs) | +0x38B2F0, computed by the game (0x491B90) from flags, buildings and height: a step may not climb or drop more than 16 |
| `region` | i16: the game's walking regions. Same id = a walker can get from one to the other; 0 = not walkable | +0x363ED0; the game compares two units' regions before sending one to the other (0x403730 → 0x49E5D0, the region graph at 0x1CD4598) |
| `reach` | 1 = reachable on foot from your keep (BFS over `walk`), else 0 | computed |

Other per-tile arrays found (not exposed): building id +0x2029B0 (i16), unit id on tile +0x23D7E0,
object id +0x1DB590 (i16, an index into the object table), crop +0x3290A0 (building.rs).

**Objects** (`objects` in `map`): the game's map-object table at 0x161BEE0, records of 0x9C bytes at
`0x161BEE0 + id*0x9C`, ids 1..(i32 at table+0x10)-1, up to 2000. Row
`[id, x, y, kind, state, stage, cuts_left, cuts_full, cut, steps_keep, steps_stockpile]`:
state +0x60 (0 free), kind +0x62, x +0x7E, y +0x80, stage +0x9C, cuts_left +0x94, cuts_full +0x96,
cut +0x92. Trees: kind 2 on Aw-Lub (120 trees, 4 groves of 30), kinds 1..4 on Marshy Mayhem; state 2,
**stage 3 standing**, `cut` 0 → 2 and `cuts_left` 9 → 8 → 6 ... while a woodcutter works it, **stage 5
felled**, then the record is freed (seen in `map_woodcut.py` at ticks 2600..24000). Kinds 16..19
(state 4, stage 4) and kind 10 (stage 4) are other objects (Marshy Mayhem); they were never seen cut.
Growth/regrowth of trees was not seen in 24,000 ticks (no new records).

**Ores**: `stone`, `iron`, `pitch`: one row per flagged tile `[x, y, steps_keep, steps_stockpile]`.
Pitch: a pitch rig (type 91) was accepted on 40 of 40 sampled 0x80000000 tiles on Marshy Mayhem, on
5 of 40 marsh tiles without it, and 0 of 80 grass/oasis tiles. Aw-Lub has no pitch.

**Players**: `[p, keep_x, keep_y, campfire_x, campfire_y, stockpile_x, stockpile_y, granary_x,
granary_y]` from the building table: keep kind 41, campfire kind 55, the first stockpile pile
(kind 10), the first granary (kind 19); 0 0 when there is none. Aw-Lub: player 1 keep (197,323),
campfire (197,331), stockpile (204,325), no granary at the start; player 2 (381,194).

## Reachability and walking distances (verified)

`steps_keep` / `steps_stockpile`: breadth-first steps over the `walk` bits, from every walkable
tile of / touching the keep's footprint (resp. all your stockpile piles), to a resource tile itself
if walkable, else to the nearest walkable tile touching it (where a worker stands). -1: not
reachable. Every step costs the same (diagonals too), as map.md measured.

- **Regions = the walk bits.** A BFS over `walk` from (200,320), (50,200) and (350,200) reached
  exactly the tiles of regions 1 (59,701 tiles), 2 (8,584, the west plateau) and 3 (8,345, the east
  plateau). Regions 4..7 are the inside of the keeps and small pockets.
- **Unreachable means no worker.** A woodcutter's hut on the west plateau (50,200; region 2,
  `steps_keep` -1) was placed (the game allows it) but never got a worker in 24,000 ticks, while 3
  other huts were staffed and peasants without a job stood at the campfire (`map_woodcut.py`, hut P).
- **Steps = the walk.** A woodcutter from his hut door (199,387) to the tree at (132,272): BFS 115
  steps; he walked from tick 1704 to 4464 = 2760 ticks = 115 × 24 ticks/step (woodcutter speed,
  raw_materials.md) (`map_walkcheck.py`).

## Trees through time and how far woodcutters walk

- **A woodcutter goes to the nearest standing tree, however far.** Huts 7, 68 and 114 tiles
  (Chebyshev) from the nearest tree all sent their worker to that tree (`map_woodcut.py`: huts A
  (112,275), C (200,250), B (200,385)). So there is no "range" N; `nature` gives per hut the nearest
  standing tree's distance and counts within 10, 20 and 40 tiles of the hut's centre (x+1, y+1),
  and `trees_near` counts standing trees within 20 of any of your huts.
- `nature.series`: every 200 ticks `[tick, standing, being_cut, felled, animals]`. Aw-Lub with 3
  huts: 120 standing at the start, 105 at tick 24,000 (6 felled records still there).

## Units of no player ("animals")

`nature.animal_list`: every live unit of owner 0, `[id, kind, x, y, kind of the building it
belongs to]` (unit +0x5F8, its home). Seen:
- kind 51 with home a dairy farm (kind 33): the dairy's cows (one more every ~800 ticks);
- kind 52 with home the hunter's post (kind 7): one per post;
- kind 9 with home an ox tether (kind 4): oxen.
- Units with no home building (counted as `animals`, by kind in `animal_kinds`): none on Aw-Lub.
  Kinds 44, 46, 47 on Marshy Mayhem / Oasis by the Sea stood in tight groups of 5 and did not move
  in 3,000 ticks, and a hunter's post beside one group brought no meat; **whether they are the
  game's wild animals (deer, lions, rabbits, camels) is not confirmed**, and their herd membership
  was not found in the unit record.

## Traffic

Every 8 ticks (the looks works.rs takes) each of your units whose +0x3B6 is 2 (walking) adds 1 to
its tile. `traffic.rows` = `[x, y, n]` for tiles with n > 0, `looks` = looks taken (3000 in a
24,000-tick game). A random 25-step plan gave 2,437 tiles (36 KB); the busiest tiles are the
campfire's ((200,332): 90 looks). No per-building "blocked/slow" value was found in the building
or unit records (not searched beyond them).

## Cost

Per tick: one pass over the 2,500 unit records every 8th tick (traffic) and over the object table
every 200th. Measured with whole benchmark games (24,000 ticks) of one fixed 25-step random plan,
alternating builds in window 21828, first game after each load left out:
- `mech/map_timing2.py` (the evaluator's `Window.play`, its snapshots): main (a197533) 3.46, 3.65,
  3.57, 3.42, 3.83, 3.78, 3.69, 3.83, 3.89, 3.79, 3.77 s (mean 3.70); map-data 3.66, 3.62, 3.74,
  3.76, 3.52, 3.66, 3.67, 3.57, 3.86, 3.68, 3.89 s (mean 3.69).
- `mech/map_timing.py` (lighter snapshots): main 2.66..2.93 (mean 2.76), map-data 2.62..2.82
  (mean 2.72), 2.69..2.85 with `nature traffic` in every snapshot.

No measurable difference. `map` takes ~0.1 s (two BFS over the map): ask it once per game (and
again after walls change the regions).

## Not found / open

- Water you cannot walk: no such tile was seen (Marshy Mayhem's water is marsh, walkable). Which flag
  a sea or river uses was not identified.
- Wild animals: see above. Their kinds and herds are unconfirmed.
- Tree regrowth and saplings (kind 10 stage 4 might be one) were not observed.
- Region ids can change when walls or buildings split an area; `map` reads them when asked, so ask
  again after building walls. The region graph's gates (0x1CD4598 + 0x12A0, 0x204 a gate) were not
  decoded.
- A per-building "blocked" readout.
