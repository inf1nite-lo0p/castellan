# Fear factor: good things, bad things, and what the level does

Stronghold Crusader 1.1, Aw-Lub 3k deathmatch lab (`mech/lab.py`), player 1, seed 1181 unless noted,
Sultan AI on. 800 ticks = 1 month. Data: `fear.json` (written by `mech/fear_write.py`). Scripts:
`mech/fear_*.py`, raw results in `mech/data/fear_*.json`. Memory: player block = `0xD60000 + player*0x39F4`.

## 1. Which buildings count (exact)

Each good thing adds 1 to the good counter (block +0x2A60) and each bad thing adds 1 to the bad counter
(block +0x2A5C). Size and price do not matter: a 2x2 garden counts the same as a 4x4 one. The counters
change on the tick the building is placed. Script: `fear_types.py`. Exact costs, with no gold arriving
during the build: `fear_types2.py`.

| | build types | kind | gold |
|---|---|---|---|
| **good:** garden (sizes 2/3/4) | 160-165 / 166-168 / 169-171 | 66 | 30 |
| maypole | 175 | 65 | 25 |
| statue | 313-317 | 100 | 30 |
| shrine | 318-322 | 101 | 30 |
| dancing bear | 324 | 103 | 20 |
| **bad:** gallows | 176 | 62 | 50 |
| stocks | 177 | 63 | 45 |
| cesspit | 301-304 | 91 | 40 |
| burning stake | 305 | 92 | 45 |
| gibbet | 306 | 93 | 50 |
| dungeon | 307 | 94 | 40 |
| stretching rack | 308 | 95 | 45 |
| chopping block | 310 | 97 | 45 |
| dunking stool | 311 | 98 | 40 |

These count as **neither** good nor bad:

- **Pond** (types 325-328, kind 104): free to place, and still 0 in both counters 1,500+ ticks later.
- **Dog cage** (312, kind 99, 100 gold).
- **Well** (330, kind 27).
- **Kind 70** (342, 60 gold).
- **Kinds 80-84** (types 190-194). Their costs (150 ×4 and 5) match the siege-engine tents.
- **Kinds 86/87** (types 210/211, 50 gold each).
- **Kind 39** (types 248-260).
- Types 270-286, 332-338, 350-357 and 360-370, which make kind-0 records.

**Not placeable:**

- Type 309: by its slot this would be the flogging rack (kind 96), but the agent says it "cannot be
  placed". Types 323 and 329 give the same answer.
- Type 180 (size 4): refused as "cannot afford" even with 20,000 gold and wood. Its cost is unknown.

## 2. The fear level (exact)

`fear = clamp(trunc((good − bad) / (people // 16 + 1)), −5, +5)`, rounded toward zero.

- So 1 thing per level below 16 people, 2 per level at 16-31, 3 at 32-47, 4 at 48-63.
- **Where it is:** the level is block +0x2A64 (player 1: `0xD66458`) and the `popularity` field `fear`.
  `things_per_fear_level` in that reply is the divisor.
- **People:** the count used is the scribe's (block +0x2AB0), which equals `state.people`.
- **When it is computed:** on ticks with `t % 200 == 0`, using that tick's people count, and also at
  once when a good or bad thing is placed. If people cross 16, the level changes only at the next
  multiple of 200 (`fear_timing.py`).
- **Fit:** 12 games (`fear_map.py`) with net counts +3, +6, +12, +24, −3, −6, −12, −24 and the mixes 8/3,
  3/8, 5/5, 10/1, as people grew from 4 to 58. All 3,660 snapshots matched, including the lag.
- **Held out** (`fear_holdout.py`): two games with other decoration types and other net counts:
  - +9: gardens of 3 sizes, a maypole, shrines, dancing bears and 3 statues, against a cesspit, a
    dungeon, stocks and a burning stake;
  - −7: 2 maypoles against 9 bad things of 6 types, with one dungeon deleted part-way.

  **All 1,540 snapshots matched.**
- **Not tested:** 64 or more people (divisor 5 and up).

## 3. Effect on popularity (exact)

The level is added to the monthly popularity total at face value (−5..+5 points per month). Popularity
then moves 25·total (in 1/100 points) every 200 ticks, as in population.md.

`fear_popularity.py` ran 7 games at F = −5, −3, −1, 0, +1, +3, +5. Each had a base of −10/month (no
granary, tax 4). The real popularity (+0x990) at tick 2050 was 6250, 6750, 7250, 7500, 7750, 8250
and 8750. **All 7 equal the prediction.**

## 4. Effect on work

The work-speed field (+0x2A4C) is `100 − 10·fear` percent and changes only on ticks with
`t % 200 == 0`.

**Test towns** (`fear_work.py`). Each was run at every level from −5 to +5. Only the number of
statues or gibbets changed between runs; they were placed far west, away from every path. People
stay at 10 or fewer, so one thing is one level.

- **WQ:** a woodcutter at (266,266) plus a quarry at (171,331) with 1 ox.
- **P:** a poleturner at (216,322) with an armory at (212,316).

### Negative fear (bad things): more goods per delivery (exact)

- **Rule:** cumulative goods after k deliveries = `floor(k · base · (1 + |F|/15))`. The base is 18 wood
  per woodcutter trip, 12 stone per ox load and 1.5 spears per poleturner cycle. At −5 that is ×4/3:
  24 wood, 16 stone, 2 spears per cycle.
- **What does not change:** cycle length, work time and walking. The delivery ticks are the same as at
  F=0, within the 20-tick snapshot step.
- **The game's own number:** the work-speed field says 150% at −5, but the measured gain is 133%.
- **Bad things do not attract workers:** no worker walked to them in any negative run.
- **Exactness:**
  - The poleturner at −1, −2 and −3 matched `floor(k·1.5·m)` at every one of 15 deliveries.
  - Ox per-load means at −1, −2, −4 and −5 were 12.75, 13.5, 15.1 and 16, against 12.8, 13.6, 15.2
    and 16 predicted.
  - The woodcutter gave 19-24 per cycle as predicted. Its loads are split in two when unloading pauses,
    so read them as sums.
- **Held out:** the poleturner at −4 and −2 was predicted at 28 and 25 spears. Measured: 28 and 25.
- **Seeds:** −5 on seed 7 was identical to seed 1181, delivery for delivery.

### Positive fear (good things): breaks taken at the good things (measured; partly random)

- **What happens:** after a delivery, a worker (including the quarry's ox) sometimes walks to the good
  things. He stands at one or more of them, about 300-420 ticks per stop, then walks back to work.
  Goods per delivery do not change.
- **The cost depends on where the good things are**, because the break is a real walk
  (`fear_breaks.py`):
  - 3 statues next to the woodcutter's trees: cycle about 6,300 ticks.
  - 3 statues far west: cycle about 7,800 ticks.
  - Quarry with statues next to the woodcutter's trees (far from the quarry): stone every ~3,600 ticks.
  - Quarry with statues 20 tiles from the stockpile: stone every ~3,050 ticks.
- **Break length grows with the level.** Woodcutter, F statues in a row 10 tiles from the stockpile:
  extra ticks for its first cycle against F=0 (`fear_dwell.py`):

  | F | extra ticks |
  |---|---|
  | +1 | 730 |
  | +2 | 1510 |
  | +3 | 1990 |
  | +4 | 2570 |
  | +5 | 3220 |

  That is about 640 per level including the detour. The number of stops grew with F. Here F also
  equals the number of statues, so "more stops because of more statues" cannot be fully separated from
  "because of the level". With 6 statues + 3 gibbets (+3), the break was no longer than with 3 statues
  (+3).
- **How often breaks happen** (breaks per cycle):

  | F | poleturner | ox |
  |---|---|---|
  | +1 | 2/10 | 2/6 |
  | +2 | – | 3/5 |
  | +3 | 4/6 | 4/4 |
  | +4 | – | 4/4 |
  | +5 | 4/4 | 4/4 |

  The woodcutter took a break after its first delivery at every level from +1 to +5. A break added
  about 2,400 ticks to the poleturner's 1,200-tick cycle when the statues were ~35 tiles away.
- **Building type:** 3 gardens gave exactly the same as 3 statues; 3 maypoles were almost the same.
- **Seeds:** +3 on seed 7 differed from seed 1181 by up to ~350 ticks per break, so part of it is random.
- **Output over 20,000 ticks:**

  | F | wood | stone | spears |
  |---|---|---|---|
  | 0 | 94 | 96 | 22 |
  | +1 | 76 | 84 | 16 |
  | +3 | 76 | 60 | 10 |
  | +5 | 76 | 60 | 7 |
  | −5 | 112 | 128 | 30 |

### Other effects

Bribe payments were identical at −5, 0 and +5: 8 gold/month for 10 people at tax 1. Troop morale was
not looked at.

## 5. Tax bribes, levels 0-2 (exact; `fear_tax0.py`)

- **True rule:** while gold > 0:

  | level | popularity | cost per person per month |
  |---|---|---|
  | 0 | +7 | 1.0 gold |
  | 1 | +5 | 0.8 gold |
  | 2 | +3 | 0.6 gold |

  With 0 gold, every bribe level acts as "no taxes": +1 and no cost. This was measured with real
  popularity in the `broke` variant.
- **Why level 0 looked like "no change" before:** it is a lab artifact.
  - A fresh game has the committed tax (+0x950) at 0 while the effective level (+0x2AB8) is 3.
  - So committing 0 as the *first* tax command changes nothing: the effective level stays 3. This
    happens with 20,000 gold too, and a second `tax 0` does not help either.
  - After any other level has been set (4→0, 3→0, 2→0, 5→0, 1→0 were all tested), level 0 gives +7
    and costs 1.0 gold per person per month.
  - **In the lab, send `tax 1` (or any level other than 0) before `tax 0`.**

## 6. Cathedral (`fear_cathedral.py`; partly resolved)

- **The cathedral does bless.**
  - Test: a town with 8 woodcutters and the cathedral at (220,350).
  - Its priest walked to the woodcutters' trees and blessed 3 of 32 people by tick 8000 (9% coverage,
    the same as a chapel there).
  - The +2 cathedral bonus was there from placement.
- **In the idle town nobody was blessed** (24 peasants at the campfire, cathedral at (229,333), as in
  the earlier lab). Its priest walked to the keep door (200,330), stood there about 260 ticks, went
  back, and coverage stayed 0. A chapel's priest at (217,347) walked to the campfire and blessed the
  idlers: 62% by tick 8000.
- **Not settled:** whether the difference is the building or the site.
- **How coverage scales with people (chapel, church and cathedral): not measured.** Both towns tested
  had 25-33 people, and the priest's walk to the people dominated the rate. For example, a chapel
  with workers away at the trees reached only 9% by tick 8000.

## Uncertain / not measured

- Break probability and number of stops at positive fear. They are measured on few cycles and are
  partly random, so treat the tables as estimates. The rule "a break is a walk to the good things" is
  firm.
- Whether nearby vs far bad things matter. Only far ones were tested; workers ignored them.
- Fear with 64+ people.
- Whether farms and food buildings get the same per-delivery bonus. Only a woodcutter, the quarry's ox
  and a poleturner were measured.
- The flogging rack (type 309 refused) and type 180 (its cost is unknown).
- Religion coverage scaling, and the cathedral's idle-town behaviour.
