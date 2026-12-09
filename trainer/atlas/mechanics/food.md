# Food and drink mechanics (Stronghold Crusader 1.1, Aw-Lub 3k deathmatch, player 1)

Data: `atlas/mechanics/food.json`. Scripts: `mech/food_*.py`. Raw runs were written to the session
scratchpad; rerun the scripts to get them again (each script's docstring says what it writes).

Units: ticks (800 = 1 month). Distances are tiles, measured as Chebyshev `max(|dx|,|dy|)`.
**D** is the distance a worker walks between the building and its store. "Exact" means the rule
predicts held-out runs to within a few ticks.

How the games were set up (`food_common.py`): the starting goods other than wood and gold were
zeroed (`clean_start`). Two hovels and two more stockpile builds were added (`base`). Each game
tested one building. Seeds 1181, 7 and 99 gave identical results in every case tried (dairy,
orchard, wheat, hops), so these mechanics show no randomness.

## Walking
- A worker walks 1 tile per **16 ticks**, and a diagonal step costs the same (Chebyshev).
  Measured on a farmer's tile-by-tile track (`food_track.py`). **Exact**.
- So a round trip adds about **32 ticks per tile** of distance to a cycle. The dairy and brewery
  cycles slope at exactly 32/tile. First deliveries slope at 16/tile.

## Buildings, kinds and workers (exact: read off `buildings` and `units`)
| building | type | kind | size | cost | workers (unit kind) |
|---|---|---|---|---|---|
| wheat farm | 70 | 30 | 9 | 15 wood | 1 (11) |
| hops farm | 71 | 31 | 9 | 15 wood | 1 (12) |
| apple orchard | 72 | 32 | 11 | 5 wood | 1 (13) |
| dairy farm | 73 | 33 | 10 | 10 wood | 1 (14) |
| hunter's post | 78 | 7 | 3 | 5 wood | 1 (6) |
| mill | 74 | 34 | 3 | 20 wood | 3 (15) |
| bakery | 75 | 17 | 4 | 10 wood | 1 (16) |
| brewery | 76 | 18 | 4 | 10 wood | 1 (17) |
| inn | 92 | 22 | 5 | 20 wood + 100 gold | kind 36 always; one kind 35 appears once the inn has ale |
| granary | 80 | 19 | 4 | 5 wood | - |

Type 57 builds kind 50 and is not a food building. Added to `TYPE_OF`/`KIND_OF_TYPE` in `lab.py`.

## Farm placement (`food_sites.py`; exact)
- Farms (types 70-73) need oasis. Elsewhere `check` gives reason 22, "Farms must be placed on an
  oasis".
- Near player 1 the oasis is **12 separate 11x11 patches**, one tile apart. Their top-left
  corners are (163..223 step 12, 351), (175..211 step 12, 363), (187, 375) and (199, 375).
  Each patch holds exactly **one farm of any type**, so this start allows at most 12 farms.
- The anchor (the build x,y, which is also the building record's x,y) is the patch corner plus
  0..(11-size) in x and y:
  - orchard: the corner only;
  - dairy: 2x2 anchors;
  - wheat and hops: 3x3 anchors.
- A step-8 scan of the whole map found no other oasis tile. Only the box x 150-260, y 335-390
  was scanned at step 1.

## Farms
In every rule below, D runs from the farm's centre to the store. Dairy and orchard use
anchor+(5,5) to granary anchor+(1,1). Wheat and hops use anchor+(4,4) to the stockpile tile
the farmer used, (209,327).

**Dairy farm: exact** (`food_farms.py`, cases `73_w*`)
- Each trip delivers 4 and 5 cheese in turn (mean 4.5).
- Cycle = **1382 + 32·D** ticks. The fit used D = 9, 29 and 49. Seven held-out distances from 8 to
  69 were predicted to within 1 tick.
- First delivery after placing = **4690 + 16·D** ticks (within 4 ticks).
- Rate = 4500 / (1382 + 32·D) cheese per 1000 ticks: 2.7 at D=10 and 1.4 at D=60.
- If buildings are in the way, D is the length of the path actually walked. With the path bent
  round the stockpile, the cycle was 2663 instead of 2630.

**Apple orchard: measured** (deterministic, but no formula for the fruit clock)
- Each trip delivers 4 and 5 apples in turn (mean 4.5).
- First delivery = **1460 + 16·D** (within 2 ticks on 9 held-out distances).
- The farmer waits at the hut (anchor+(1,3)) until the trees carry fruit. He then picks 4 trees
  (about 90 ticks each), walks to the granary and comes back. Because fruit follows a clock,
  output is a **step function of D**:

  | D | apples per 1000 ticks | deliveries |
  |---|---|---|
  | 9-14 | 4.4 | 2 per ~2100 ticks (gaps alternate ~550 and ~1550) |
  | 17 | ~2.5 | transition |
  | 19-59 | 2.15 | 1 per ~2100 |
  | 69-79 | 1.5 | 1 per ~2900 (gaps alternate 2520 and 3780) |

- Anomaly: a granary touching the patch's north edge, at (166,347) with D=8, gave **no apples**
  in 15,000 ticks. It probably blocks the hut's door.

**Wheat farm: measured within ~3%**
- Each trip delivers 2 wheat. Cycle ≈ **403 + 27.8·D** ticks, so the rate is
  2000/(403+27.8·D): 1.69 per 1000 ticks at D=28.
- A fit on the row-351 sites predicted the row-375 sites (D=52) to within 56 ticks (3%).
- Single trips vary by ±130 ticks, because each trip harvests 1-4 field tiles at about 70 ticks each.
- The farmer plants for about 5,000 ticks after placing. First delivery came at about 6000 ticks
  (D=28), 6544 (D=42) and 6814 (D=52).

**Hops farm: measured within ~5%**
- Each trip delivers 3 hops. Cycle ≈ **930 + 29.6·D** ticks (rate 3000/(930+29.6·D): 1.70 per
  1000 ticks at D=28).
- The held-out row-375 sites came out 111 ticks longer than predicted (4.5%).
- Successive gaps grow slowly (1690, 1740, 1810), apparently because the worked part of the field
  moves.
- First delivery came at about 7224 ticks (D=28), 7634 (D=42) and 8424 (D=52).

**Hunter's post: not measurable here**
- No meat came in 14,000 ticks, and the hunter stood idle.
- The unit list shows no animals near player 1.

**Seasons:** none seen. The dairy, wheat and hops cycles stay constant over 15,000 ticks
(18 months). The orchard's limit is its fruit clock.

**Full stores stop farms:**
- Wheat and hops farmers stop while the stockpile has no room.
- An orchard farmer delivering to a full granary delivered nothing in 12,000 ticks, and nothing
  shows as pending.

## Processing (`food_process.py`)
For these buildings, D runs from the building's anchor to the nearest stockpile tile (about
x=213 on the y=322 line used).

**Mill: measured**
- 3 millers. Each one carries 1 wheat in and 1 flour out, so 1 wheat makes 1 flour.
- The mill itself grinds at most **1 flour per ~311 ticks** (3.2 per 1000). That limit is
  reached when the stockpile is ~5 tiles away.
- Further out, each miller's cycle is about 558 + 35.3·D ticks, so flour per 1000 ticks =
  3000 / max(933, 558+35.3·D). The held-out D=29 was 3% off.
- First flour came 1124, 2034, 2604 and 3334 ticks after placing, at D = 5, 17, 29 and 41.

**Bakery: exact for stockpile distance**
- 1 baker. **1 flour → 8 bread** (unloaded 2,2,2,2 within 40 ticks).
- With the granary touching the bakery, the cycle is **2418 + 47.9·D** ticks. Two held-out
  distances were predicted to within 4 ticks.
- Rate = 8000/(2418+47.9·D) bread per 1000 ticks: 3.0 at D=5.
- First bread came about 3430 ticks after placing.
- Granary distance also matters (only 3 points):
  - granary touching the bakery: cycle 2657;
  - granary 13 tiles away: cycle 2945;
  - granary at (242,340): cycle 3640.

**Brewery: cycle exact**
- 1 brewer. **1 hops → 1 or 2 ale in turn (mean 1.5)**, seen over 4 cycles.
- Cycle = **2980 + 32·D** ticks. The held-out D=17 was predicted to within 7 ticks.
- Rate = 1500/(2980+32·D) ale per 1000 ticks: 0.48 at D=5.

**Inn: measured, ±20%**
- Each inn uses about **1 ale per 2,700 ticks** (0.3 per month) with 25-27 people, plus 1-2 ale
  when it opens.
- The rate per inn was the same with 1, 2 or 3 inns.
- `popularity` reported `ale` +8 and `ale_coverage` 100 for 1, 2 and 3 inns serving 25-27 people.
  Without ale, or without an inn, `ale` is 0.

**Chain ratios** (from the rates above)
- A mill near the stockpile (3.2 flour per 1000) feeds **about 8.5 bakeries**, each using 0.376
  flour per 1000.
- A mill needs **about 1.9 wheat farms** (1.69 wheat per 1000 each at D=28).
- One wheat farm at D=28 → 13.5 bread per 1000 ticks. That needs 4.5 bakeries and feeds about
  68 people on normal rations.
- Held-out check: a wheat farm, mill, bakery and granary in one game.
  - Wheat arrived at 6610 and 7820, the same as the farm alone.
  - The bakery took its first flour at 8600. The rule predicts bread at +2240 = 10840; it arrived
    at 10820-10860.
  - The game stalled at 11770, so later cycles are unseen.

## Granary (`food_granary.py`; exact)
- Each granary holds **250 food**, all types together. One granary held bread, apples and cheese
  as 84 + 83 + 83.
- Granaries add up: 2 hold 500 and 3 hold 750.
- Every granary after the first must **touch an existing granary** (reason 7). One placed
  1 tick after the first was refused; 100 ticks later it was accepted.
- When the granaries are full, `pending` goods wait, and farmers do not deliver.
- The start's 200 bread arrive at 1 per 4 ticks into each existing granary.

## Consumption (`food_eat.py`; exact to 0.4%)
- One food unit is taken every **5000 / (f·P)** ticks. P is the number of people, and f is 0,
  0.5, 1, 1.5 or 2 for rations 0 to 4.
- Per person per month: none 0, half 0.08, **normal 0.16**, extra 0.24, double 0.32.
- Measured P × ticks per food: 5011-5020 for normal, 10007-10011 for half, 3336-3341 for extra
  and 2510-2520 for double, with 10 and 24 people. The 5000 constant is therefore 0.2-0.4% low.
- Eating is **continuous**: one unit at a time at that interval, not once a month.
- **Order:** round robin over the types in store (cheese, meat, apples, bread, cheese, ...), so
  all types run down equally.
- With rations 0, or with an empty granary, the factor total was -7. The 24 people stayed until
  tick 8370, then left at shrinking gaps (670, 550, 450, ... ticks). On half rations (total -3)
  nobody left by tick 12,000.

## Food popularity (`food_eat.py`; exact, read from `popularity`)
- `food` = R + (number of food types in the granary − 1).
- R is −8 for none, −4 half, 0 normal, +4 extra and +8 double. An empty granary gives −8 at any
  ration level.
- Seen: normal with 1/2/3/4 types gave 0/1/2/3; double with 4 types gave 11.
- `tax` read +1 throughout, and `total` is the sum of the factors.

## Not this area, but it decides the flow
- The start's 4 stockpile tiles are full once the starting goods arrive. Stone, iron, pitch, hops
  and wheat then stay pending, and wheat and hops farmers stop.
- Each `build 52` next to the stockpile adds 4 tiles; (209,325) and (204,330) both work.
- With 12 tiles and ~100 wood, one good stopped arriving at 128, and millers and brewers stopped
  when there was no room for their output.

## Unknown or uncertain
- **Orchard fruit clock:** what sets it (per tree? per orchard?), and where exactly between D=15
  and 17 and between D=59 and 69 the output steps down.
- **Inn ale coverage with more people:** these games never got above 26-27 people, even with
  housing 146. So coverage below 100% and the ale used per person could not be measured. The cap
  is not housing.
- **Hunter's post:** no animals near player 1.
- **Exact walked path length** when buildings are in the way: the rules use Chebyshev distance.
- **Wheat and hops first delivery:** only 3 distances, no formula.
- **Bakery-to-granary distance:** only 3 points.
- **Lab stalls:** this window's game stalled, with ticks no longer advancing, in many games
  between ticks 9,000 and 24,000. It happened with or without snapshots, with any seed, norush,
  families or speed setting, and with well-fed towns. `food_common.play` detects a stall and keeps
  the partial run. Games were kept at or below 15,000 ticks, and a few runs were cut short
  (flagged `finished: false`).
