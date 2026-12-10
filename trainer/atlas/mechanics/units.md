# Units: who carries what, for whom, and counting deliveries per building

Goal: count what each building delivered to the stores (e.g. "woodcutter's hut 31 brought 36 wood"),
from game memory alone. The building record keeps no such counter, so the count follows each
building's workers.

Measured 2026-12-09 in windows 21828, 7056 and 18868. Scripts: `mech/units_*.py`.

## How it was measured

- **Discovery.** A long-running town in window 21828, with about 40 woodcutters, farms, mills, a
  brewery and workshops, was recorded for 300 s at speed 20. Unit records were correlated with
  stock changes.
- **Verification.** Four controlled lab games (Aw-Lub, 3k deathmatch, player 1) were played at
  speed 20 by `mech/units_game.py`. `mech/units_record.py` read the whole unit table and the
  building records live, every 2.7 ticks on average (at most 13).
  - Starting goods were zeroed, except wood and the 200 bread that keeps people in town.
  - The recording started after all builds were paid and all pending goods had arrived, so every
    store change came from a worker or from eating.

| game | window | seed | ticks recorded | buildings |
|---|---|---|---|---|
| producers | 18868 | 1181 | 2010-12000 | 3 woodcutters, quarry + ox tether, iron mine, dairy, orchard, wheat farm, hops farm |
| chain | 7056 | 1181 | 2007-12002 | producers + mill, bakery, brewery |
| chain (held out) | 7056 | 7 | 2005-16002 | the same, other seed, longer |
| arms | 18868 | 1181 | 3011-14000 | 3 woodcutters, armoury, fletcher, poleturner, blacksmith, armorer, brewery; iron and hops given through `pending` |

## The unit record

Record `i` is at `0x177F5A8 + i*0x490`. All offsets below are from that address.

**A record extends past 0x490.** One unit's bytes run from about +0x274 to +0x703, so fields above
+0x490 lie in the next stride. The evidence:
- A free slot has +0x274..+0x48F all zero, while +0x000..+0x270 of the same stride still change.
  Those lower bytes belong to the unit before it.
- When a unit died, its +0x5F6..+0x700 went to zero in the same tick as its +0x34C.

| offset | type | meaning | evidence |
|---|---|---|---|
| +0x34C, +0x340, +0x34E, +0x358, +0x384/+0x386 | i16, i16, i16, i32, i16 | state, owner, kind, stamp, x/y | already known |
| **+0x658** | i16 | **workplace building id**; 0 for peasants, the lord, women and children | equal to the building whose +0x1B2 names the unit, for 62 of 62 worker buildings in the 21828 town and in every lab game |
| +0x5F8 | i16 | home building: the workplace for workers, 5 (the campfire, kind 55) for peasants, 1 (the keep) for kinds 55 and 57 | equal to +0x658 for every worker sample (about 10,000) |
| **+0x648** | i16 | **goods in hand** | see "What +0x648 holds" below |
| **+0x5F6** | i16 | **target building id**: where the unit is heading or working; a stockpile pile, granary or armoury while delivering | seen switching to the store before the walk and back after the drop |
| +0x580 | i16 | task step; +0x584 holds the previous step | numbered per unit kind (see below) |
| +0x640 | i16 | sub-state | woodcutter 3/4; miller 100/106/107; peasants 100-111. Not used |

**What +0x648 holds:**
- Producers: the goods carried, e.g. 18 wood, 2 wheat, 3 hops, 4-5 apples or cheese, 8 bread,
  1-2 iron.
- Workshop workers: the input on the way in (1 wood or iron, 1 hops), then the weapons on the way
  out (1-2 spears...).
- It falls by 1 per unit stored: a woodcutter's drops by 1 about every 5 ticks while the stock
  rises by 1.
- Exceptions:
  - the ox, where it is a 1/0 load flag;
  - the miller's flour, which does not show in it;
  - wheat and hops farmers, who count harvest work in it before converting it into the load
    (for hops, 6 becomes 3).

**Good type.** No field holding the carried good's number (wood 2, stone 4...) was found in
+0x274..+0x703, searched as bytes, i16 and i32. The good follows from the **unit kind**:

| unit kind | worker | good |
|---|---|---|
| 3 | woodcutter | wood |
| 8 | ox | stone, 12 per load |
| 32 | iron-mine carrier (kind 31 stays inside) | iron |
| 11 | wheat farmer | wheat |
| 12 | hops farmer | hops |
| 13 | orchard farmer | apples |
| 14 | dairy farmer | cheese |
| 15 | miller | flour; takes wheat |
| 16 | baker | bread |
| 17 | brewer | ale (to the stockpile); takes hops |
| 4 | fletcher | bows; takes wood |
| 18 | poleturner | spears; takes wood |
| 19 | blacksmith | swords; takes iron |
| 20 | armorer | metal armour; takes iron |
| 7 | stonemason | stays at the quarry |

Workshops can also make crossbows, pikes or maces. The unit record does not say which, so the
weapon type would have to come from the workshop's setting. That setting was not looked for.

**Task step +0x580.** The numbering depends on the unit kind:
- Woodcutter: 7 then 8 on the way to the stockpile, 8 while unloading.
- Ox: 101/1/2 while checking the quarry pile, 3 walking to the stockpile, 4 after the drop.
- Miller: 3 to the stockpile, 4 carrying wheat back, 5/6 waiting, 7 ground, 8 carrying flour,
  then 2 (or 3/4) after the drop.

Because the numbering varies, the counting rule avoids the step, except for the miller.

## Store records (building records)

These fields were confirmed on 8 piles at once:
- kind +0xE6, x +0x102, y +0x104;
- what a stockpile pile holds: **good at +0x1A0** (i16), amount at +0x198, capacity at +0x19C.
  The capacity depends on the good: wood/stone/iron 48, wheat/flour 32, hops 16.

The pile amounts added up to the stockpile stock exactly.

## The counting rule

Read each unit every N ticks (A = the earlier reading, B = the next). Take every unit that:
- is alive in both readings with the same stamp (+0x358);
- belongs to player P;
- has a workplace W (+0x658 > 0).

**At a store.** In A or in B, the unit's target (+0x5F6) is a stockpile pile (kind 10), a granary
(19) or an armoury (11), and the unit stands at most 4 tiles (Chebyshev) from that building's x,y.

**Delivered.** If the unit is at a store and its goods in hand (+0x648) fell by d, then W delivered
d of GOOD[kind].
- Ox: each load is 12 stone.
- Miller: +0x648 does not apply. Count 1 flour each time his step (+0x580) leaves 8 while he is at
  a store.
- Lost goods: if the target is a stockpile pile that already holds another good (+0x1A0, with
  amount > 0) or is full, the drop is lost. The count is capped by the pile's room in A. Seen
  twice: a miller unloaded flour onto a wood pile and onto a pile holding 1 wheat, and the flour
  vanished.

**Taken out.** If the unit is at a store and +0x648 rose by d, W's worker took d of the
building's input. This covers miller wheat, brewer hops, and workshop wood and iron.

`mech/units_count.py REC.pkl` applies the rule to a recording and checks it against the stores.

## How exactly it matched the stores

The rule was checked against the real stores over each whole recording:
- For stockpile and armoury goods, which nobody else touches: stock change = delivered − taken.
- For granary food: delivered = the sum of the granary's rises. People eat 1 at a time, so falls
  are eating, and the per-reading changes keep the two apart.

| game | goods counted (delivered / stock rises) | result |
|---|---|---|
| producers | wood 54, stone 48, iron 7, wheat 10, hops 6, apples 27, cheese 13 | all exact; stock change = count for every material |
| chain | wood 72, stone 48, iron 7, wheat 12 (11 taken by millers, net +1), hops 6 (1 taken, net +5), flour 8, bread 8, apples 27, cheese 13 | all exact, except that the 2 flour the baker took were not seen (flour net +6 = 8 − 2) |
| chain, seed 7 (held out) | wood 90, stone 72, iron 10, wheat 18 (18 taken, net 0), hops 12 (3 taken, net +9), flour 14, bread 16, ale 3, apples 40, cheese 22 | all exact; again the baker's 3 flour taken were not seen |
| arms | wood 90 (11 taken, net +79), bows 4, spears 9, swords 4, metal armour 6, ale 4, iron taken 7, hops taken 3 | all exact, both directions |

Per building, each count matches what that building's worker carried. For example, woodcutter's
huts at different distances gave 36 / 36 / 18 wood: 2, 2 and 1 trips of 18.

## How often to read

`mech/units_sampling.py` replays the recordings using only every k-th reading.

| largest gap between readings | result |
|---|---|
| up to 22 ticks | exact in all four games |
| 33 ticks | one game off by 1 wood |
| 44-59 ticks | farm deliveries go missing (cheese −9, apples −4) |

The reason is the length of the shortest stay "at a store" (`mech/units_dwell.py`):

| worker | shortest stay |
|---|---|
| dairy and orchard farmers at the granary | 27-30 ticks |
| wheat farmer | 39 ticks |
| armorer | 57 ticks |
| everyone else | 88 ticks or more |

The count is exact when at least one reading falls inside every stay.

**Rule of thumb: read every 16 ticks** (every 8 for a safe margin). Every tick is not needed.

## Not verified / open

- **The baker's flour pickup is not seen.** His +0x648 jumps from 0 to 8 (bread) at the bakery,
  and the flour taken from the stockpile does not show. Only the baker's input is missed; his
  bread is counted.
- **The ox's 12 stone** is the game's load size (the byte at +0x645 reads 12 on the ox). All 14
  observed loads (4, 4 and 6 in the three games with an ox) were 12. A short load (quarry pile below 12) was not seen.
- **Stone timing.** Stone reaches the stock about 120-140 ticks after the ox's flag drops, at
  +1 a tick, so a window cut mid-delivery can disagree by up to 12 for that moment.
- **Full piles.** Seen once (community_checks.md): 3 woodcutters and one stockpile, the two wood
  piles full at 96. The agent's `dropped:wood` rose by about 112 while the stock stayed at 96, the
  woodcutters having stored 45 before: 157 in all, about 9 loads of 18, so each lost load was
  counted once. The woodcutters then stood waiting.
- **Granary and armoury.** No overflow cap. Granary loss happens only when it is full: 250, at
  +0x19C.
- **Other workers not covered:** hunters (no game near player 1), pitch diggers, tanners,
  crossbow/pike/mace settings, and inn and market traders.
- **Torn readings.** The live recorder reads units and buildings in separate requests. About half
  of the readings saw the tick advance in the middle. The rule tolerated this. An in-agent reader
  would read in one tick.
- **People leaving.** When a worker leaves the town his record is zeroed and his load vanishes.
  This was seen in the 21828 town (wc 12 left carrying 16 wood). The rule simply stops counting
  him (stamp check).
