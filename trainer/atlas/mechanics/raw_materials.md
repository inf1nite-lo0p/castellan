# Raw materials: wood, stone, iron, pitch, walking, stockpile

Measured in window 28204 with `mech/lab.py`: Aw-Lub, 3k deathmatch, seed 1181, player 1. Unless a
script says otherwise, the starting goods other than wood, gold and bread were set to 0 so they stay out
of the store. The data is in `raw_materials.json`. Scripts are `mech/raw_materials_*.py`, and the shared
helpers are in `raw_materials_common.py`.

## Walking (exact)
- **Trip time = speed × Chebyshev distance.** A diagonal step costs the same as a straight one.
- **The speed depends on the unit kind.** Woodcutter (kind 3): **24 ticks/tile**. Peasant (1),
  stonemason (7), ox (8) and iron-mine carrier (32): **16 ticks/tile**.
- **The terrain does not change the speed.** A woodcutter sent along the masons' route still walked at
  24 (`raw_materials_walk_kind.py`).
- **Carrying a load does not change the speed.** Per-tick tracks of 63 tiles each way, loaded and
  unloaded, both gave 24 ticks/tile (`raw_materials_walk.py`).
- **On open ground the path length equals the Chebyshev distance.** The 63-tile walk took 1522 ticks
  against 1512 predicted. Steps slowed to 27–48 ticks happen next to buildings and other units.

## Worker arrival (exact)
- **Vacant jobs are filled only at ticks where `tick % 200 == 96`** (296, 496, 696, ...): the
  building's worker count rises on the next tick. The peasant's unit turns into the worker at
  `tick % 200 == 130`, which is the tick older notes took for the check. The same under eight starts
  (other seeds, families on, no-rush off, stockpile early or late: `staff_moment.py`).
- **A peasant is ready from 202 ticks after it appears**, when it leaves the keep door for the
  campfire (unit task step +0x580: 109, 4, then 5 at the door; 7 walking to the fire, 8 at it). A
  check takes peasants at step 7 or 8 and no others. Peasants appear at about (200,331), one every
  50 ticks early in the game.
- **A building placed 3 or more ticks before a check takes part in it**; 2 ticks or less: the next
  one (`staff_late.py`).
- **Of two buildings of one kind, the one placed first gets the peasant**, nearer or farther
  (`staff_pairs.py same`).
- **Some open jobs are never filled though peasants stand ready**: seen for workplaces no peasant
  can walk to. On 20 replayed games (2,156 checks with open jobs, `staff_check.py`) a check filled
  min(ready peasants, open jobs) exactly in 97.4% and within one in 99.1%, once a job that a check
  left open with peasants still free is no longer counted as open (84% and 90% when it is). The
  rest: peasants that hold a job from an earlier check, are still peasants, and are taken again.
- **After assignment:** the first step comes 47 ticks later, then the worker walks at its kind's speed
  from the campfire (about 198,334) to the door. A woodcutter waits 87 ticks at the door the first time.
  - Example: hut placed at tick 150 → worker assigned at 330 → at the door at 737.
- **With no free peasant the job stays empty.** It is filled at the next check after a peasant becomes
  free. With housing 10, 12 huts got 10 workers (1, 4, 4 and 1 at the successive checks) and 2 huts
  stayed empty (`raw_materials_assign.py`).

## Which empty job gets the next peasant (measured, tiers only)
One workplace of each of 20 kinds, all asleep, woken together with fewer waiting peasants than
jobs; 8 games, three placement orders (`assign_order.py`, results in the data folder's
`runs/research/assign-order/`).
- **The order a building was placed in does not matter**, nor (as far as these games show) where it
  stands: the same jobs were filled in all three orders.
- **With 10 peasants for 25 jobs**, filled: apple orchard, wheat farm, dairy farm, hunter, bakery,
  the mill (all 3 of its jobs), woodcutter, and 1 of the quarry's 3.
- **With 18**, also: the quarry's other 2, the iron mine (2), ox tether, fletcher, poleturner,
  blacksmith. Still empty: armourer, tanner, brewery, hops farm, inn, apothecary, chapel.
- **With 24** (one short): everything but the chapel or the apothecary (one each, in different games).
- **The exact order, one job at a time** (`assign_rank.py`: all peasants but N are first given
  work elsewhere, N from 1 to 24; 46 games): apple orchard, hunter, dairy farm, wheat farm, bakery,
  mill (3 jobs), woodcutter, quarry (3), ox tether, iron mine (2), fletcher, blacksmith, poleturner,
  armourer, tanner, water pot (3), well, hops farm, brewery, inn, then the apothecary and the
  chapel (either first, in different games). A kind's every open job is filled before the next
  kind gets one. The apothecary, chapel, church and cathedral come after the inn and are
  one group: of two of them the one placed first is filled first (`staff_pairs.py kinds`, 21 pairs,
  each placed in both orders). The cesspit and the dancing bear have no job.
- The agent's `policy jobs` inputs (`ahead:T`, `unfilled:T`) are this order (`JOB_ORDER`).
- A check fills as many jobs as there are ready peasants, all at the same tick (`tick % 200 == 96`).

## Stockpile (exact)
- **One stockpile (type 52) is 4 piles** (records of kind 10, 3 tiles apart). A new stockpile must be
  placed next to an existing one.
- **Each pile holds one good, up to a cap:**

  | Good | Cap per pile |
  |---|---|
  | wood | 48 |
  | stone | 48 |
  | iron | 48 |
  | wheat | 32 |
  | pitch | 16 |
  | hops | 16 |
  | flour | 32 |
  | ale | 16 |

  The total doubles with 8 piles (`raw_materials_stockpile.py`). Flour and ale: bought into 12
  piles, each pile record's cap (+0x19C) read 32 and 16 (`community_pile_caps.py`). These are
  Stronghold 1's figures, so Crusader keeps them.
- **The starting goods fill the starting stockpile.** Their 150 wood takes all 4 piles, so the stone and
  hops stay pending until a second stockpile is built.
- **When the pile is full, the worker drops only what fits and the rest is lost.** He goes straight back
  to work. Example: a woodcutter brought 18 wood, 12 were stored and 6 were lost
  (`raw_materials_full.py`).
- **Unloading speed:**
  - Woodcutter: 13 ticks, then +1 wood every 5 ticks.
  - Ox: the stone is counted +1 per tick, starting about 139 ticks after the ox reaches the pile.

## Woodcutter's hut (phase times exact; rule within about 1%)
- **One worker per hut.**
- **One cycle:**
  1. Door pause of about 80 ticks.
  2. Three times: walk to the tree stand, chop for **222** ticks (the first chop of a new tree takes
     about 520), walk back to the door.
  3. Saw at the hut for **1392** ticks.
  4. Walk to the stockpile and unload **18 wood** (108 ticks), then walk back.
- **Rule: `cycle = 2128 + 24·(2·d_stock + 6·d_tree)` ticks.**
  - `d_stock` and `d_tree` are Chebyshev distances from the hut door to the stockpile pile (about
    204,327) and to the tree stand.
  - Output per 1000 ticks = 18000 / cycle.
  - Fitted on hut (266,266): cycle 5440.
  - Held-out hut (257,279): predicted 6256, measured 6320 (−1%).
- **There are no trees near the keep.** The nearest are about 70 tiles away: east around (268,264), and
  west around (93..133, 258..295). A hut beside the keep sends its worker 70 tiles or more each way.
- **Whether trees run out or regrow is not measured** (see the window problem below).

## Quarry + ox tether (measured, 2 seeds)
- **Where stone can be built:** quarry anchors x 169..173, y 330..332 and y 338..340, about 30 tiles west
  of the stockpile. No other site was found near player 1.
- **Workers:** 3 stonemasons who stay inside. Each tether gives 1 ox.
- **The ox:** carries 12 stone, walks at 16 ticks/tile, and checks the quarry's pile (a kind-21 record)
  about every 250 ticks.
- **Output:** 12 stone every 2140 ticks, about 5.6 per 1000 ticks, at about 26 tiles from the stockpile.
  The same on seed 7.
- **Number of tethers:**
  - 0 tethers: no stone ever arrives.
  - 1 vs 3 tethers: the same 48 stone in 11000 ticks. The quarry is the limit and the single ox is idle
    about half the time.
- **Distance (inferred, not measured):** output does not depend on distance while the ox round trip
  (32·d + ~140 ticks) is shorter than 2140, so up to about 60 tiles.
- **Other site:** the quarry at (171,339) gave 12 stone per 3520 ticks. The cause is unknown.

## Iron mine (uncertain)
- **Where it can be built:** anchors x 171..173 and 177..179, y 322..324.
- **Workers:** 2 units. Kind 31 stays inside. Kind 32 works at the mine for about 680 ticks between trips,
  then carries the iron at 16 ticks/tile.
- **Output:** 1–2 iron per trip, one trip every ~1720 ticks: 4 iron by tick 9000
  (`raw_materials_producer.py 90 172 323 iron`).

## Pitch rig
- **Not measured.** `mech/data/scan_91` (every 4th tile of the map) found no place where it can be built.
  I did not run a finer scan.

## Unknown, and the window problem
- **Window 28204 freezes at random.**
  - What happens: the tick stops while the game keeps using CPU, and speed commands do not help.
  - When: mostly after tick ~12000, sometimes between 2000 and 9000.
  - The same plan freezes at different ticks, so it is not game logic.
  - Workaround: `raw_materials_common.game` restarts the game after 6 s without a tick.
- **Not measured because of the freezes:**
  - tree depletion and regrowth
  - long-run iron output
  - quarry output at larger distances
  - the iron mine's internal cycle

## Workers in the building record (exact)

Each building record (0x32C bytes, records at 0x1A49AD8) holds, as 16-bit values: workers the
building takes at +0x1AC, workers it has at +0x1AE, workers missing at +0x1B0, and the unit id of
its (first) worker at +0x1B2. Measured with 14 woodcutter's huts and housing for 10: all 14 read
need 1 / have 0 at tick 150; at tick 1500 ten read have 1 with the id of a woodcutter unit standing
by that hut, four stayed at 0. A hovel and a stockpile read 0 / 0; a dairy farm lists its cows after
the worker. The agent's `buildings` and `snapshot buildings` give need and have. No count of what a
building has produced was found in its record (the words that change over 2,400 ticks are timers).
