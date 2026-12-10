# Walking: how workers move and reach buildings (Aw-Lub, player 1)

Each fact is marked **seen** (measured in a game) or **code** (read from the agent's code or the
game's code, not measured). The measurements of 2026-12-10 are from econ5's champion network
(`net-paused-champion.pt`) playing the plain econ5 settings, seeds 777 and 778, at `policy gap`
0, 1 and 2. The final map at tick 24,000 was read with `map` (the `building` layer is the record
id on every tile). Scripts: `runs/train/zz-high-test/champ.py`, `layout_facts.py`, `handnet.py`.

## 1. What a walker takes up and how it moves

- **Units can share a tile.** In one late-game snapshot, up to 34 of the player's units stood on
  one tile at the same moment. 28 to 80 of about 173 units were on shared tiles at each 50-tick
  look (`army-c2` snapshots, troops and workers mixed). **seen**
- **Units still block placement.** A walking woodcutter's tile refuses a building (map.md). **seen**
- **8 directions, and a diagonal step costs the same as a straight one.** **seen** (map.md,
  raw_materials.md)
- **Path length = breadth-first steps over the game's walk bits.** (`land::bfs`; map_data.md
  checked it on two walks.) **seen**
- **The walk bits.** `walk` is one byte per tile, one bit per direction: a 1 means a step that way
  is allowed. The game makes them at 0x491B90 from the tile flags, the buildings and the height. A
  step may not climb or drop more than 16 height units. **code** (read, not fully decoded)
- **What blocks walking:**
  - Building tiles block. **seen**
  - Some tiles inside a building's record are not blocked: the keep floor, the campground floor, the
    stockpile's cross lane and the orchard fields. These hold no building id. **seen**
  - Walls and cliff lines (flag 0x100000) block. Rock (0x80) blocks in the walk bits of the map read
    here. **seen in the `walk` layer**; which flag the game tests was not read.
  - Trees: the grove floor (0x2000) is walkable. A woodcutter works a trunk from a free tile next to
    it (`land::to`). **seen**
  - Height steps: see the walk-bits point above. **code**
- **Squeezing between two buildings that touch at a corner is allowed.** A diagonal step between two
  diagonal free tiles, where both tiles beside the step hold buildings, was allowed in the walk bits:
  - 158 of 160 such steps at gap 0 on seed 777, 152 of 152 on seed 778, and 2 of 2 and 8 of 8 at
    gaps 1 and 2.
  - With only one side built, 626 of 626 such steps were allowed.

  **seen**. Why the other 2 were refused was not found. The likely cause is a height step there, but
  it was not checked.

## 2. What "reaching a building" means

- **The door.** A worker stops on the free tile in front of the building. For the woodcutter that is
  offset (1,3), the middle of the +y side. If that tile is built over, he uses another free tile
  next to the building. (map.md) **seen**
- **The rule that predicts who gets a worker** (`core::reached_beside`): a building is reachable
  when some tile next to its footprint is free and reached from the keep by the walk bits. "Next to"
  means the 8-neighbour ring, so a corner tile counts.

  At tick 24,000 on seed 777 (gap 0, 175 workplaces), the rule against who had a worker:

  | rule | reachable, staffed | reachable, none | unreachable, staffed | unreachable, none |
  |---|---|---|---|---|
  | edge tiles only | 159 | 3 | 9 | 4 |
  | edge or corner (8) | 165 | 3 | 3 | 4 |

  - Counting only edge tiles miscalls 6 staffed buildings, which were reached only through a corner.
    So **corners count**.
  - The 3 buildings that are unreachable but staffed are shut in by buildings with their worker
    inside. A woodcutter (221,312) and two bakeries (209,339), (216,343) have free tiles beside them
    that are walkable but cut off from the keep. Most likely the worker came before the ring was
    closed. Not checked over time.
  - The 3 buildings that are reachable but have no worker are: two ox tethers, which have no ox until
    their quarry works, and one woodcutter at (157,284). They stand in open ground; nobody was free to
    take the job.
  - At gaps 1 and 2, all 171 and 160 workplaces were reachable by this rule. The only unstaffed ones
    were 3 reachable ones at each gap.
  - Seed 778 at gap 0 (184 workplaces): the 8-neighbour rule gives 178, 3, 1 and 2 in the same
    columns; the edge-only rule gives 176, 3, 3 and 2. At gaps 1 and 2, none was unreachable.

  **seen**
- **The same rule for every type?** It held for every kind in these towns: woodcutters, ox
  tethers, bakeries, farms and workshops. It was not tested type by type. The game function that
  assigns workers was not read. The test the game makes is therefore not known as code, only that
  this rule predicts it. **seen**, not **code**.
- **The boxed-in hut** (map.md, `map_enclosed2.py`) had buildings on all 8 sides, so no free tile
  next to it was reached. This rule says no, and so did the game. **seen**

## 3. The distances that govern the work cycle

- **Woodcutter:** `cycle = 2128 + 24·(2·d_stock + 6·d_tree)` ticks. `d_stock` is the distance from
  the door to the stockpile, `d_tree` from the door to the tree being cut. See raw_materials.md. On
  open ground the path equals the Chebyshev distance. Around buildings it is the BFS length:
  map_data.md measured +19 steps (+456 ticks) for one row of hovels in the way. **seen**
- **Food buildings:** D is the walk between the building and its store, the granary. A round trip
  adds about 32 ticks per tile at 16 ticks per step (food.md). **seen**
- **Quarry:** the ox walks from the quarry's pile to the stockpile at 16 ticks per tile. Output does
  not depend on distance while the ox keeps up (raw_materials.md: inferred). **seen** / inferred
- **Every other workshop** carries to its store: the stockpile, or the armoury for weapons. By
  analogy it follows the same "speed × path steps" rule. Not measured type by type.

## 4. The smallest gap rule that keeps every building reachable

- **Gap 1 is enough among buildings.** Gap 1 means no other building within 1 tile of the
  footprint, corners included. Why:
  - Two buildings that both keep gap 1 never touch, not even at a corner.
  - Each footprint is a solid rectangle. If no two of them touch, they cannot form a closed ring.
  - An enclosed pocket needs such a ring of blocked tiles, joined edge to edge or corner to corner,
    because walkers move in 8 directions. So no pocket can form, and the free tiles stay connected.

  **code** (reasoning)

  Seen: gaps 1 and 2 left 0 unreachable workplaces out of 171, 160, 166 and 162 (seeds 777 and
  778). Gap 0 left 7 out of 175 and 3 out of 184.
- **What gap 1 does not cover:**
  - Buildings placed without the gap: stockpiles, granaries and armouries must sit beside their own
    kind, the starting buildings, and plan or teacher builds.
  - Ground that blocks walking: cliffs, water, rock and height steps. A building can still close a
    narrow pass between such ground, or sit at the end of a passage it closes itself.

  So gap 1 avoids boxing buildings in, but does not prove they stay reachable.
- **Does `map` have what an exact test needs?** Yes, except for one thing. It has:
  - `walk` (the step bits), `region`, `reach` and `steps_keep`;
  - since this change, `building` (the record on each tile).

  "Is this building reachable now" is exact from these: the rule in section 2. "Would placing here
  cut something off" needs the walk bits as they will be after the placement, which the game
  computes (0x491B90). An approximation removes every step into or out of the footprint's tiles. It
  is exact except for floors and lanes, which are walkable (keep, campground, stockpile lane,
  orchard fields).
- **Is the exact test cheap?** One BFS from the keep with the footprint blocked, compared with the
  reach without it, costs one full-map BFS (the cost is in section 5) per site tested. That is cheap
  for the one site a build has chosen, and too dear for every ring candidate.

  A cheaper local test checks the ring of free tiles around the footprint. If the ring's free tiles
  are 8-connected to each other around the footprint, the placement cannot split the free space
  around it. It may still close a dead end. Not implemented: the owner chose "no fixed gap" (see
  `policy layout`).

## 5. Walking distance from a site to the stockpile, granary and keep

- **What exists in the agent:**
  - `land::from_keep`, `land::from_home` (keep and all stockpile piles) and, new,
    `land::from_granaries` each give a full-map BFS: steps from those buildings to every tile.
  - `land::to(dist, x, y)` reads the steps to a tile, or to the nearest walkable tile beside it.
  - `map X Y` and `dist_json` give `steps_keep` and `steps_stockpile` for one tile.

  **code**
- **Cost:** `policy layout on` makes three BFS (keep, stockpiles, granaries) plus one scan of the
  map's building layer. It does this again only when some building record changes; otherwise it
  keeps the result. In the champion's game (seed 777, 239 decisions, 220 builds, so a change at
  nearly every decision) this took 1.04 s in all: **4.3 ms per decision, 4.7 ms per new search**.
  The decision went from about 2.0 to 6.0 ms. Once the BFS arrays exist, the distance from any site
  is one array read. **seen**
- **The `walk:ANCHOR:stockpile` and `walk:ANCHOR:granary` inputs** read these arrays at each
  anchor's point: keep, stockpile, granary, trees, stone, iron, last, then high. The value is
  steps / 200, at most 1, and 1 when there is no store or no way. **code**; read back in a live game
  (`handnet.py`).
