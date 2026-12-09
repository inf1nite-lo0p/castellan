# What farms, food buildings and workshops are doing (memory fields)

Stronghold Crusader 1.1, Aw-Lub 3k deathmatch, player 1, seed 1181. This note covers the wheat farm, hops
farm, apple orchard, dairy farm, mill, bakery, brewery, inn, tanner, fletcher, poleturner, blacksmith and
armorer. It gives the memory fields a bot can read to answer two questions per building: **is it waiting
for input right now?** and **how far along is it?** The hunter's post was not studied, because there are no
animals near player 1 (see food.md).

Scripts: `mech/work_lib.py` (live reader), `work_food.py`, `work_shops.py`, `work_farmmap.py`,
`work_analyse.py`, `work_farm_analyse.py`. Raw runs were saved to the session scratchpad as `work_*.pkl.gz`
and `work_farmmap_*`. Rerun the scripts to get them again.

## Method

A lab game is played flat out to a set tick. The script then slows it to speed 50 (90 for the long farm
runs) and reads the raw records about 10 times a second. Each read gets the building record
(`0x1A49AD8 + id*0x32C`, 812 bytes) and each worker's unit record (`0x177F5A8 + id*0x490`), together with
the tick. Inputs were given at known ticks with planned `pending` commands, sleep was switched with
`sleep KIND on|off`, and every changing field was lined up against those events.

Runs:
- **food1 and food2** (window 15016): the whole food town, 3,000-14,500 ticks.
  - In food2, inputs were given at known ticks: wheat 4 at 2700, flour 2 at 3000, hops 2 at 3001, ale 5
    at 3500.
  - The bakery slept from 6000 to 7500, the inn from 8000 to 9000, and the mill from 9500 to 10500.
- **inn1** (window 15016): the same town with only 1 ale, so the inn ran dry. The wheat farm slept from
  7000 to 8000, the dairy from 9000 to 10000 and the tanner from 11000 to 12000.
- **shops3** (window 9264): the four weapon workshops.
  - Iron 4 at 3500. All wood was sold at 6000 and wood arrivals were stopped.
  - 20 wood was bought at 8000 (4 lots of 5).
  - The fletcher slept from 9500 to 11000. Iron 6 more at 11500.
- **farm track** (window 23844): the whole map object was dumped and diffed. Then the field tiles were
  read about 14 times a second to tick 54,000.

**Timing caveat.** On window 9264, and sometimes on 23844, the game ran far faster than its speed setting
for stretches. In shops3 this happened from tick ~10,650 on, and shops1 and shops2 were thrown away
because of it. Every value below comes from normal-speed stretches unless a coarse resolution is stated.
The cause is unknown.

Types: u8, u16 or i32 little-endian. "Building +X" means an offset in the building record, "unit +X" an
offset in the worker's unit record.

## 1. Fields common to all these buildings (building record)

| offset | type | meaning | evidence |
|---|---|---|---|
| +0x0B2 | u16 | **1 while the building is producing** (the worker is inside, working); 0 otherwise. +0x0E2 is a copy. | It rose and fell exactly with every work spell of the mill, bakery, brewery, tanner, poleturner, blacksmith and armorer: 50+ cycles, table in §3. It is 0 the whole time a building has no input. |
| +0x028 | u32 | **Ticks worked, in total.** It grows by 1 per tick only while +0x0B2 = 1 and is never reset. | Each work spell added its length to within 4-8 ticks. For example, the bakery's 1638-tick spell added 1632; mill spells of 280 added 272-280. |
| +0x134 + 4·g | i32 | **Goods of type g held in the building.** g is the market good id (2 wood, 3 hops, 5 hides/cow, 6 iron, 9 wheat, 14 ale, 16 flour, 23 leather armor, 24 metal armor, ...). Inputs wait here until work starts, and outputs wait here until the worker carries them off. | See the table below. |
| +0x198 / +0x19C / +0x1A0 | i16 | One summary slot: an amount, a capacity and a good type. The meaning differs by building, so prefer +0x134+4·g. | Brewery: 1 / 16 / 3 (hops), then 1 / 16 / 14 (ale). Tanner: hides 3→2→1→0 / 48 / 5. Fletcher: 2→1→2 / 48 / 2, which counts wood still needed, not wood held. |
| +0x2AA | u8 | **Asleep: 1.** While asleep, +0x1AE (workers present) and +0x1B2 (worker id) are 0. On wake, +0x1B0 (workers missing) is 1 until the worker is back. | Seen for the bakery (asleep 6001-7504), inn, mill, fletcher, wheat farm, dairy and tanner. Each time it went 1 the tick after `sleep KIND on` and 0 the tick after `off`. For the dairy read only the byte: +0x2AB is a different counter. The worker turns into a peasant (unit kind 1) and walks to the campfire. On wake it walks back as its old kind. |

Held goods seen in +0x134+4·g:

| building | slot | seen |
|---|---|---|
| fletcher | wood +0x13C | 0→1 (8730)→2 (9441), then 0 when work starts |
| poleturner | wood +0x13C | 1, then 0 at work start (6056, 9131) |
| blacksmith | iron +0x14C | 1 at 7482, 0 at 7510 |
| armorer | iron +0x14C | 1 at 7422, 0 at 7469 |
| armorer | metal armor +0x194 | 1 for 7978-8008, until carried to the armory |
| brewery | hops +0x140 | 1 for 3685-3732 |
| brewery | ale +0x16C | 1 for 6404-6434 |
| tanner | good 5 (hides) +0x148 | 3 from one cow, used 1 per leather armor |
| granary | food | +0x15C bread, +0x160 cheese, +0x168 apples |
| armory | weapons | +0x190 leather armor |

The bakery and the mill never showed their input there. The baker and the miller bring 1 flour or 1 wheat
and start working in the same tick.

"Output ready" flag: building +0x03C (u16) = 1 from the moment the product is made until the worker takes
it. Seen for the brewery (6404-6434), blacksmith (8553-8560) and armorer (7978-8008). The bakery shows
+0x12C = 1 instead (for about 60 ticks), and the mill shows +0x130 = 3 (§3).

## 2. The worker (unit record)

- **Unit +0x318 (u8) = 1: the worker is standing at its workplace with nothing to do.** It is 0 while the
  worker walks, carries or works.
  - Verified, idle while the input was missing: the baker (1337-3121, no flour), the millers, the brewer
    (until 8088, no hops), the poleturner (6985-8152, wood sold) and the armorer (9131-11822, no iron).
  - Also 1 for farmers waiting on their crop: the wheat farmer in phase 2, the hops farmer (4546-6703),
    the orchard farmer (waiting for fruit, ~900-1,200 ticks a cycle) and the dairy farmer (between cheese
    trips).
  - **Not reliable for every worker.** The fletcher's worker (6050-8025, no wood) and the blacksmith
    (9394-11822, no iron) stood idle at their door with +0x318 = 0.
  - It also flickers to 1 for ~30 ticks at the end of some cycles.
- Unit +0x3B6 (u8): 2 while walking, 0 while standing or inside. This holds for every worker.
- Unit +0x388/+0x38A (u16): where the unit is walking to, as x, y. Unit +0x34E: the kind, which becomes 1
  while the building sleeps.
- Unit +0x2C8 changes with what the worker carries (1 = nothing; for example 129 when the baker carries
  bread and 326 when he carries flour). It was not decoded: that is the carrying study's area.

## 3. Processing buildings and workshops

**Is it waiting for input?** Read building +0x0B2 and +0x134+4·g.
- +0x0B2 = 1: working.
- +0x0B2 = 0 and the input slot is short of what one job needs: waiting, or fetching.
- To tell waiting from fetching, read the worker's +0x3B6 (0 = standing) or, where it works, +0x318.
- For the bakery and the mill there is no input slot. Waiting is +0x0B2 = 0 with the worker standing
  (+0x3B6 = 0, +0x318 = 1).

**How far along?** progress = (+0x028 now − +0x028 when +0x0B2 rose) / D, with D from the table. A bot
can avoid keeping that start value: when work was never interrupted, (+0x028 mod D)/D is the same thing.
After a sleep it is not: the mill's job cut off by sleep (61 ticks) was started again from 0. Where the
building has its own counter, that counter gives progress from one read.

| building (kind) | D = work ticks per job (n) | its own counter | notes |
|---|---|---|---|
| mill (34) | **280** ±3 per sack (29) | +0x2AE u16: set to 300 at the start and falls 1 per 2 ticks; the job ends near 158. Progress = (300−v)/142. +0x130: 1 grinding, 3 flour ready (~35 ticks), 0 idle. +0x1D4 = id of the miller at work. | 3 millers share one stone. +0x2AE keeps falling to 0 after the job, so read it only while +0x130 = 1. |
| bakery (17) | **1,633-1,639** (5) | +0x034 u16 counts 0 → ~395, +1 per 4 ticks. +0x12C = 1 when the bread is ready (~60 ticks). | 1 flour → 8 bread (food.md). |
| brewery (18) | **2,733-2,739** (4) | +0x034 runs 0 → ~400 in the first ~1,600 ticks. +0x12C runs 1..7, +1 per ~128 ticks, over the last ~1,000 ticks. Then the ale sits in +0x16C. | Hops in +0x140 only for the ~45 ticks before work. |
| tanner (16) | **1,371-1,378** (6) | +0x12C runs 0..10, +1 per ~135 ticks, and is reset at the end. | Hides in +0x148: 3 per cow, 1 per job. One job = leather armor (the armory's +0x190 rose 1 per job). |
| poleturner (14), spears | **329-336** (2) | +0x12C = 1 near the end | wood +0x13C |
| blacksmith (13), swords | **1,081** (1) | +0x12C runs 1..7 over the last ~700 ticks | iron +0x14C |
| armorer (15) | **610** (1) | +0x12C = 1 near the end | iron +0x14C, then output +0x194 |
| fletcher (12), bows | not measured: the only job seen was cut off by sleep. trade.md gives ~640. | - | Needs 2 wood (+0x13C reaches 2) before work starts. |

## 4. Inn (kind 22)

| field | type | meaning | evidence |
|---|---|---|---|
| building +0x2C4 | u16 | **Drink left.** Each ale carried in adds 160. It falls 1 per ~36 ticks while people drink. | food2: 160 at 3864, +160 at 4308 and at 5075 while ale was in stock. inn1 (1 ale): 153 at 3486, falling 8 per ~287 ticks to 1 at 8961, then flat at 1 (dry) until new ale came at 14332. |
| building +0x0B2 | u16 | 1 from the first ale on. It **stayed 1 after the ale ran out** (inn1), so it does not mean "serving". | |
| building +0x2AA | u8 | asleep: 1. +0x2C4 does not fall while asleep (530 from 7824 to 9132 in food2). | |

**Serving** = +0x2C4 > 1 (by inference). **Ale held** ≈ +0x2C4 / 160.

Two things are uncertain:
- At ~26 people, 160 per ale at 1 per 36 ticks means about 5,800 ticks per ale. food.md measured about
  2,700 ticks per ale from the stockpile. How drinking scales with people was not measured.
- Whether the popularity ale factor switches off at exactly 1 was not checked.

## 5. Farms

### Wheat and hops: the crop is in a per-tile map array

**Crop byte** = u8 at `0xFBB5E8 + 0x3290A0 + ROWS[y].start + x`. ROWS is at 0xB32340, 12 bytes per row,
and its first i32 is start (see mech/map_mem.py). It was found by diffing the whole map object (8 dumps):
this was the only array whose bytes changed on the wheat and hops fields.

**Field tiles**, relative to the farm's anchor:
- wheat: dx 3..8 and dy 1, 2, 4, 5, 7, 8, so 36 tiles. In memory a row of 6 tiles is contiguous, so a
  whole wheat field is 6 reads.
- hops: dx 3..8 and dy 2, 4, 6, 8, so 24 tiles, 4 reads.

Wheat tile values, measured over 3 full field cycles to tick 54,000:

| value | meaning |
|---|---|
| 0 | not sown |
| 1 | sown. The farmer sows one tile about every 60 ticks. |
| 2, 3, 4, ... | **growing**. All tiles step +1 together every **151 ticks** (median of ~3,500 steps). Harvesting starts when the tiles are at 8-12. Tiles not yet harvested keep growing, up to about 68. |
| 121 | just cut; the sheaf lies on the field |
| 120 | stubble (picked up). It stays 120 until the whole field is sown again. |

Hops tile values:

| value | meaning |
|---|---|
| 0 | bare |
| 2, 3, ... | **growing**, +1 every **400 ticks** (median of ~1,700 steps). Harvesting starts at 15-16. |
| 80..85 | harvested. It rises +1 per 400 ticks and then becomes 0, about 2,400 ticks after the harvest. |

**Farm phase** = building +0x26C (u16). The tile counts in the table are from the farm track.

Wheat farm phases:

| phase | meaning | length |
|---|---|---|
| 3 | sowing. First cycle: tiles 0→1. Later cycles: from the end of the harvest through re-sowing. | 2,450 ticks first; ~3,600 later |
| 5 | field fully sown; the growth clock starts | ~900 |
| 2 | growing; the farmer waits | ~750 |
| 6 | harvesting in the field | ~900-1,100 each time |
| 8 | carrying 2 wheat to the stockpile | ~150 each time |

Phases 6 and 8 alternate about 10 times. Then all 36 tiles are 120 and the farm goes back to 3.

**A whole wheat cycle is ~17,200-18,000 ticks.** It delivers about 20 wheat (10 trips) in ~10,000 ticks, then
**nothing for ~9,000 ticks** (for example 15,099 → 24,461) while the field is sown and grows again. The
food.md rule (a delivery every 403+27.8·D ticks) holds only inside the harvest phase.

Hops farm phases: 3 = planting (~3,600-4,400 ticks), then 2 = growing (~2,000), then 5 = harvesting
(~5,600), then back to 3. The cycle is ~12,000 ticks.

**Ripeness and progress**:
- wheat: progress = (max crop byte − 1)/11 until the harvest starts; the harvested share = count(≥120)/36.
- hops: ripe at 15; the harvested share = count(≥80)/24.

### Apple orchard (kind 32)

No change was found in the orchard's building record, or in any map array over its plot. The fruit state
must be kept elsewhere: per tree, not found. Usable proxy: the orchard farmer's **unit +0x318 = 1** while
he waits at the hut for fruit, and 0 while he picks and carries. Over 9 cycles in food1/food2 it was 1 for
~790-1,190 ticks and 0 for ~920-1,040 ticks.

### Dairy farm (kind 33)

| field | type | meaning |
|---|---|---|
| building +0x1B4, +0x1B6, +0x1B8 | u16 | **The cows**: unit ids of up to 3 cows, 0 for none. The herd = the number that are non-zero. When the tanner takes a cow, its slot goes to 0 (food2: +0x1B4 41→0 at 3078). |
| building +0x2AC | u8 | **Stage.** See the stages below. |
| building +0x2AD | u8 | Counts cheese batches 1, 2, 3, 1, ... (meaning uncertain) |
| building +0x054 | u16 | 48..54 while the cheese is made (the ~250 ticks before stage 6) |

The stages of +0x2AC:
- **Breeding** (while the herd is below 3): 0 → 1 → 2 (+35 ticks) → 0 (+~415): about 850 ticks per cow. A new cow appears when it
  returns to 0. Herd 0→3 at 1957, 2810 and 3663.
- **Cheese** (with 3 cows): 3 → 4 (+30 ticks) → 5 (+~830) → 6 (+~215, cheese done) → 0 when the farmer
  leaves with it. Cheese came every ~2,340 ticks, as food.md says.

Progress in the cheese stage ≈ the step's position (3: 0%, 4: 3%, 5: 80%, 6: 100%). Waiting for cows =
the herd is below 3 and +0x2AC is 0-2.

## 6. The two reads a bot needs, per building

| building | 1. waiting for input? | 2. how far along? |
|---|---|---|
| mill | +0x130 = 0, and the millers' unit +0x318 = 1 | +0x2AE: (300−v)/142 while +0x130 = 1 |
| bakery | +0x0B2 = 0 and the baker's unit +0x318 = 1 | +0x034/395 while +0x0B2 = 1 |
| brewery | +0x0B2 = 0, hops +0x140 = 0, and the brewer's +0x318 = 1 | +0x028 since the start / 2,736; +0x12C/7 in the last third |
| tanner | +0x0B2 = 0 and hides +0x148 = 0 | +0x12C/10 |
| fletcher | +0x0B2 = 0 and wood +0x13C < 2 | +0x028 since the start / ~640 (D from trade.md) |
| poleturner | +0x0B2 = 0 and wood +0x13C = 0 | +0x028 since the start / 332 |
| blacksmith | +0x0B2 = 0 and iron +0x14C = 0 | +0x028 since the start / 1,081 (+0x12C/7 near the end) |
| armorer | +0x0B2 = 0 and iron +0x14C = 0 | +0x028 since the start / 610 |
| inn | +0x2C4 ≤ 1 (dry) | ale left = +0x2C4/160 |
| wheat farm | +0x26C phase (2 = growing, 6/8 = harvesting) | crop bytes (6 reads) or phase |
| hops farm | +0x26C (2 = growing, 5 = harvesting) | crop bytes (4 reads) |
| orchard | farmer unit +0x318 = 1: waiting for fruit | not found |
| dairy | herd = non-zero +0x1B4/+0x1B6/+0x1B8; below 3 means breeding | +0x2AC stage |
| any of them | asleep: +0x2AA (u8) = 1 | - |

## Uncertain or not done

- **Hunter's post**: not studied (there are no animals near player 1).
- **Orchard fruit clock**: not found in memory.
- **Fletcher**: its work time (only one job, cut off by sleep). Unit +0x318 did not mark the idle fletcher or
  blacksmith. Crossbows, pikes, maces and leather armor at the armorer were not run.
- The meanings of **dairy +0x2AD** and **brewery +0x034** after the first ~1,600 ticks are not known.
- **The inn's drinking rate against population**, and whether +0x2C4 = 1 is exactly "dry", are not known.
- **Seeds:** each observation comes from one seed (1181). Work times repeated within ±3-8 ticks over all
  the cycles seen.
- **Wheat ripeness:** no single "ripe" threshold. The farmer starts harvesting when the tiles are 8-12 and
  works tile by tile; later tiles grow on until they are cut.
