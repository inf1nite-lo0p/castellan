# Map: Aw-Lub ground, placement rules, footprints, walking

Measured in window 28012 (Stronghold Crusader 1.1, benchmark preset, seed 1181). Data:
`map.json` (rules + type table + distances), `map_awlub.json` (ground masks as run-length rows,
anchor lists, resources), `map_awlub.png` (2 px per tile). Scripts: `mech/map_*.py`; raw results
in `mech/data/`.

Two sources were used and checked against each other:
- **the game's own placement check** (`check TYPE X Y`) at every anchor of x 20..380, y 200..399
  (72,200 anchors per type) for a size-1 type (58), hovel, woodcutter, orchard, quarry, iron mine and
  pitch rig, plus smaller boxes for wheat, hops, dairy, stockpile and granary (`map_scan.py`);
- **the per-tile arrays in memory** (`map_mem.py`): flags (u32, map 0xFBB5E8 + 0x165160), ground
  (u8, +0x1B3FE0), building id (i16, +0x2029B0); tile index = row table (0xB32340)[y].start + x.
  Found from the operands of the placement check (0x4F7D70, 0x4F9590). The memory rule for
  "placeable" agrees with the game's size-1 check on all 71,983 tiles compared (0 disagree).

Picture legend: tan = free ground, green = oasis farm plots, dark green dots = trees, grey = walls,
cliff lines, rock, blue = buildings at the start, grey/orange specks = stone / iron cores,
magenta = "too close to the enemy", black = off the map.

## Coordinates and footprints (exact)

- `build`/`check` X,Y is the footprint's **minimum corner**: size S covers x X..X+S-1, y Y..Y+S-1.
  Read from the building-id tiles after building each type (`map_build.py`); the scans agree
  (hovel and woodcutter anchors predicted exactly from the size-1 scan).
- The playable map is a diamond inside 400x400 (78,804 valid tiles). Player 1's keep covers
  197..203 x 323..329; the start stockpile 204..208 x 325..329; the campground 197..203 x 331..337.
- `types` size is **not** always the footprint (table below and `map.json` `types`):
  - Apple orchard: checked as 11x11, but the farm occupies 10x10 (hut 3x3 at the anchor + 91
    field tiles without a building id that still block placement). Wheat and hops 9x9, dairy 10x10.
  - Quarry: 6x6 + a separate 2x2 stone pile (kind 21) at offset (7,2): bbox 9x6, 40 tiles.
  - Stockpile: 5x5 = four 2x2 piles (kind 10 each) and a 1-tile cross lane between them; the lane has
    no building id, blocks placement, and is walked on (workers deliver there).
  - Mercenary post 10x10 (post + 3 parade grounds), engineer's/tunneler's guild 5x10, keeps 11x11 /
    15x15 with extra blocked tiles in front of the door.
- Every other built type is a solid square of its `types` size.

## Type table (economy types; all types are in `map.json` `types`)

| type | kind | name | footprint | area | cost (wood/stone/iron/pitch/gold) |
|---|---|---|---|---|---|
| 54 | 1 | Hovel | 4x4 | 16 | 6/0/0/0/0 |
| 51 | 3 | Woodcutter's Hut | 3x3 | 9 | 3/0/0/0/0 |
| 52 | 10 x4 | Stock Pile | 5x5 (4 piles + lane) | 25 | 0 |
| 55 | 4 | Ox Tether | 2x2 | 4 | 5/0/0/0/0 |
| 56 | 20 + 21 | Quarry + stone pile | 6x6 + 2x2 at (7,2) | 40 | 20/0/0/0/0 |
| 90 | 5 | Iron Mine | 4x4 | 16 | 20/0/0/0/0 |
| 91 | 6 | Pitch rig | 4x4 (by `types`; never placeable here) | - | 20 wood (cost table) |
| 70 | 30 | Wheat Farm | 9x9 (hut + field) | 81 | 15/0/0/0/0 |
| 71 | 31 | Hops Farm | 9x9 | 81 | 15/0/0/0/0 |
| 72 | 32 | Apple Orchard | 10x10 (needs an 11x11 plot) | 100 | 5/0/0/0/0 |
| 73 | 33 | Dairy Farm | 10x10 | 100 | 10/0/0/0/0 |
| 74 | 34 | Mill | 3x3 | 9 | 20/0/0/0/0 |
| 75 | 17 | Bakery | 4x4 | 16 | 10/0/0/0/0 |
| 76 | 18 | Brewery | 4x4 | 16 | 10/0/0/0/0 |
| 77 | 26 | Marketplace | 5x5 | 25 | 5/0/0/0/0 |
| 78 | 7 | Hunter's Post | 3x3 | 9 | 5/0/0/0/0 |
| 80 | 19 | Granary | 4x4 | 16 | 5/0/0/0/0 |
| 81 | 11 | Armory | 4x4 | 16 | 5/0/0/0/0 |
| 50 | 12 | Fletcher's Workshop | 4x4 | 16 | 20/0/0/0/100 |
| 82 | 14 | Poleturner's Workshop | 4x4 | 16 | 10/0/0/0/100 |
| 83 | 13 | Blacksmith's Workshop | 4x4 | 16 | 20/0/0/0/200 |
| 84 | 15 | Armorer's Workshop | 4x4 | 16 | 20/0/0/0/100 |
| 85 | 16 | Tanner's Workshop | 4x4 | 16 | 10/0/0/0/100 |
| 92 | 22 | Inn | 5x5 | 25 | 20/0/0/0/100 |
| 93 | 23 | Apothecary | 6x6 | 36 | 20/0/0/0/150 |
| 65 | 35 | Stable | 6x6 | 36 | 20/0/0/0/400 |
| 95 | 36 | Chapel | 6x6 | 36 | 0/0/0/0/250 |
| 96 | 37 | Church | 9x9 | 81 | 0/0/0/0/500 |
| 97 | 38 | Cathedral | 13x13 | 169 | 0/0/0/0/1000 |

Costs are measured (goods owned, store + pending, before minus after the build, against a control
game: `map_cost.py`); they equal the game's `costs` table for every type measured. Gardens
(160..171, kind 66) are 2x2/3x3/4x4, maypole 3x3, gallows 2x2, stocks 3x3; kinds 80..84 (types
190..194) 3x3; their costs are taken from the `costs` table, not measured.

## Placement rules

- **Generic rule (exact):** a building fits iff every footprint tile passes the size-1 check and the
  type's ground/adjacency rule holds. Not placeable: off the diamond, building tiles, tree trunks
  (flag 0x1000), the long wall/cliff lines (0x100000), rock (0x80), the keep/stockpile reserved
  tiles. The game gives no message for these (reason 0).
- **Units block placement (measured):** the tile of a walking woodcutter refused a size-1 building
  and a hovel covering it, 20 times in a row, though the ground there is free (`map_units.py`).
  A planner should treat a refusal at a normally free spot as possibly temporary.
- **Spacing (exact):** none. A hovel next to a hovel is accepted at every non-overlapping anchor,
  edge to edge and corner to corner (`map_rules.py touch`). Buildings block no tiles outside their
  footprint (except the multi-part types above).
- **Territory:** no limit from the keep on Aw-Lub; hovels/woodcutters are accepted on every free tile
  of the whole map. Only "Too close to enemy to build" (reason 17) near the Sultan's keep (x 365..380,
  y 200..219 in the scanned half). That zone is not a simple distance from his keep or buildings
  (uncertain what defines it; irrelevant to player 1's side).
- **Adjacency (exact):** a new stockpile must share an edge with an existing stockpile (corner contact
  refused, reason 3). The first granary goes anywhere; later granaries must share an edge with a
  granary (reason 7). Armory: same (reason 4). Around a 4x4 granary the 28 accepted anchors are
  the 4 sides with any overlap of at least one tile.
- **Farms (exact):** the whole checked square must be oasis. The oasis is a grid of 11x11 plots with
  1-tile lanes. Player 1 has **12 complete plots** (orchard anchors (163,351), (175,351), (187,351),
  (199,351), (211,351), (223,351), (175,363), (187,363), (199,363), (211,363), (187,375),
  (199,375)), so 12 farms at most of any kind; wheat/hops fit 9 ways and dairy 4 ways inside a plot.
  Partial plots along the diamond edge cannot take a farm.
- **Quarry (exact):** the 6x6 must contain a whole stone core (2x4, flag 0x20000). 2 deposits (cores
  x 173..174, y 332..335 and 340..343), 15 anchors each, so **2 quarries at most**.
- **Iron mine (exact):** the 4x4 must contain a whole iron core (2x2, flag 0x80000). 2 cores
  ((173..174,324..325), (179..180,324..325)), 9 anchors each, so **2 mines at most**.
- **Pitch rig:** never placeable on player 1's half (37,450 anchors refused, reason 6) nor on a
  4-step grid of the whole map. There is no pitch.
- **Woodcutter:** no ground rule (no trees needed nearby to place it).

## Trees

Found in memory as flag 0x1000. Checked against the game: inside the groves the size-1 check refuses
exactly those tiles. There are only **4 groves**, one per corner of the central walled arena. Player
1's two groves are 30 trunks each, on a 3-tile grid: west x 104..131, y 263..271 and east x 269..296,
y 263..271. Lists are in `map_awlub.json` `resources.trees`. The human's woodcutters (93..133,
258..295) were at the west grove. Flag 0x2000 marks the grove floor (placeable, walkable).

## Walking (measured)

- **Buildings are obstacles.** In a replay of the human's game (ticks 16,000..17,000, all units every
  4 ticks) no unit ever stood on a building tile of any economy building. The only exceptions were
  the campground and keep floors. Units do walk the stockpile's cross lane (45 of 63 lane tiles,
  heavily) and orchard fields (only apple farmers and wanderers were seen there).
- **Step rule:** 8 directions, and a diagonal step takes as long as a straight one. An empty
  woodcutter takes 24 ticks per step (62 diagonal steps in 1,488 ticks, 8 straight in 192). Corner
  cutting past a building corner was seen.
- **Detour rule:** walking length is the BFS step count over free tiles (8 neighbours, uniform cost).
  This was checked twice, on a woodcutter going from the campfire to its hut (`map_detour.py`):
  - open ground: 76 steps walked, 76 predicted;
  - with a 48x4 row of 12 touching hovels across the path: 95 walked, 94 predicted. The row cost +19
    steps (+456 ticks).
- **Door:** a worker stops on the free tile in front of its building: for the woodcutter that is
  offset (1,3), the middle of the +y side. If that tile is built over, the worker uses another free
  tile next to the building.
- **Enclosed buildings get no worker:** a woodcutter's hut with buildings on all 8 sides got no
  worker, even when it was built before its neighbours. All 8 peasants went to the 8 outer huts,
  each reached from an outside tile (`map_enclosed2.py`). Keep one free tile next to every building.

## Distances (from `map_awlub.json` `distances`)

Walk = BFS steps from the free tiles touching the source to the free tiles touching the target.
Straight = Chebyshev distance between the same end points.

| from | oasis plot | nearest tree | quarry site | iron-mine site |
|---|---|---|---|---|
| stockpile (204..208, 325..329) | walk 20 / straight 20 | 59 / 59 (east grove) | 26 / 24 | 22 / 20 |
| granary (194,346) | adjacent (0) | 73 / 73 (west grove) | 14 / 14 | 17 / 17 |
| granary (198,346) | adjacent (0) | 73 / 73 | 18 / 18 | 17 / 17 |

The only detours on player 1's side come from the keep (+2 steps to the quarry/iron sites from the
stockpile). The open ground makes walk distance about equal to Chebyshev distance unless
buildings are placed in the way.

## Uncertain / not measured

- Kind-0 types (44, 45, 58, 106, 107, 120..123, 129, 148): they make a record of kind 0 and cost
  nothing. What they are was not identified. Type 66 found no anchor near the keep (reason 0
  everywhere tried). Military types 87, 99, 102, 110..114 and 180 were refused as unaffordable, even
  with goods given, so their kinds, footprints and costs are not measured. The agent cannot build
  101 and 140..147.
- Whether apple trees on the orchard field slow other walkers: only farmers and wanderers were seen
  on fields. Whether the pathfinder avoids fields was not tested.
- The enemy-zone (reason 17) rule.
- The enclosed-hut result rests on one layout. The 8 peasants available all went to the outer huts
  while the centre one had been built first, which is strong but indirect evidence.
- The ground masks are for game start (tick ~280); units move and block placement temporarily.
