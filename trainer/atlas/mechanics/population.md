# Population: people, housing, popularity, taxes, religion

Stronghold Crusader 1.1, Aw-Lub 3k deathmatch lab (`mech/lab.py`), player 1. 800 ticks = 1 month.
The data version is `population.json`. Scripts are `mech/population_*.py`; the shared helpers are in
`population_lib.py`.

## 1. Popularity: where it is and how it moves (exact)

- **Where it is:** the real popularity is the i32 at **player block + 0x990**, in 1/100 of a point
  (10000 = 100). The player block is `0xD60000 + player * 0x39F4`, so player 1's value is at
  `0xD64384`. Block + 0xCE4 holds the value from before the last step, so it runs 200 ticks
  behind. `state.popularity` (block + 0xD74) is only a display copy, and it stays 0 because the lab
  never draws the panel. I found the value by diffing the player block over time
  (`population_schedule.py`).
- **Rule:** on every tick where `t % 200 == 0`, and only while people > 0,
  `P = clamp(P + 25 * total, 0, 10000)`. Here `total` is the sum of the scribe's factors (points
  per month) as they stand on that tick. So popularity moves total/4 points every 200 ticks, which
  is `total` points per month. It starts at 100. The limits are 0 and 100: a +5 total held it at
  10000 (`population_clamp.py`), and falls stopped at 0.
- A factor shows up at once in `popularity`, but popularity itself only moves at the next multiple
  of 200. I checked the step tick per tick at 2000.

## 2. The popularity budget (exact unless noted)

| factor | values |
|---|---|
| rations 0..4 | -8, -4, 0, +4, +8. No granary or an empty granary: -8 |
| food variety | 2/3/4 kinds in the granary: +1/+2/+3, but only at rations >= normal |
| tax 0..11 | +1*, +5, +3, +1, -2, -4, -6, -8, -12, -16, -20, -24 |
| crowding | pct = 100·people/housing: ≤100: 0; 101-120: -2; 121-140: -4; 141-160: -6; 161-180: -8; >180: -10 (the ratio rule; "−2 per 8 extra people" is refuted: community_checks.md) |
| religion | coverage ≥25%: +2, ≥50%: +4, ≥75%: +6, ≥95%: +8 (95 measured: +8 at 95% coverage, community_checks.md); church +1, cathedral +2 flat |
| ale | coverage = min(100, 3000·inns/people)%; 100%: +8 and 96%: +6 were measured (thresholds 25/50/75/100) |

*Tax 0 (a "generous bribe") gives +1 and costs nothing in lab games, the same as the untouched
start. The game's code gives +7 "when there is gold"; it probably tests the shown gold, which is 0
in the lab. Use levels 1-2 for bribes. Scripts: `population_rations.py`, `population_tax_sweep.py`,
`population_crowding.py`.

## 3. Arrivals and departures: one counter (exact; 164/164 events predicted)

Each player has a counter C. Every tick, C changes by `RATE[floor(P/5)]` (P in points):

| popularity | 0-4 | 5-9 | 10-14 | 15-19 | 20-29 | 30-39 | 40-49 | 50-54 | 55-59 | 60-64 | 65-69 | 70-74 | 75-79 | 80-84 | 85-89 | 90-94 | 95-100 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C per tick | -4 | -3 | -2.5 | -2 | -1.5 | -1 | -0.5 | +5 | +6 | +7 | +8 | +10 | +12 | +14 | +16 | +18 | +20 |
| ticks per person | 250 | 334 | 400 | 500 | 667 | 1000 | 2000 | 200 | 167 | 143 | 125 | 100 | 84 | 72 | 63 | 56 | 50 |

- **When C ≥ 1000** and there is room, one peasant spawns that tick at the keep door (200,331) and
  C goes back to 0. The peasant counts in `people` one tick later. If there is no room, C stays at
  1000, and the next peasant comes on the first tick there is room.
- **Room** means people < min(housing, jobs + 24). The campfire holds at most **24 idle**
  peasants: 0 jobs stopped at 24 people, 4 jobs at 28, 10 jobs at 34.
- **When C ≤ -1000** and people > 4, the oldest peasant leaves and C goes back to 0. The unit
  vanishes, and `people` drops **33 ticks** after C reached -1000. **People never drop below 4**
  by leaving. Nobody arrives below popularity 50, and nobody leaves at 50 or above. Overcrowding
  makes nobody leave by itself.
- **A new peasant** stands at the keep door for about 200 ticks and reaches the campfire about
  225 ticks after spawning. Idle peasants are sent to empty jobs on ticks with `t % 200 == 130`
  (seen at 330, 530 and 730). A building placed 50 ticks earlier was served; one placed 10 ticks
  earlier waited for the next such tick.
- **How it was found:** popularity was driven to a target with taxes and then held; the steady
  intervals give the rates (`population_arrivals3.py`, `population_departures.py`,
  `population_departures2.py`).
- **Validation:** `population_model.py` simulates per tick from the factor snapshots. It ran on 5
  games, 2 of them held out (one falls slowly through bands 8-9), with the AI both off and on: 121
  of 121 people changes landed within 1 tick. `population_cashin.py` adds 43 of 43.

## 4. Housing (exact)

The keep gives 10 places and a hovel (type 54) gives 8. The housing count rises the moment the
hovel is placed. I found no other placeable housing.

## 5. Taxes (exact; 116/116 payments)

- **Rate:** gold per person per month is 0.6, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8, 2.0 for levels 4..11.
  The bribes cost 0.8 (level 1) and 0.6 (level 2).
- **When it is paid:** on ticks with `t % 800 == 0`, the first day of each month.
- **Amount:** `pay = floor( Σ_{k=0..3} floor(people(m-600+200k) · r10 / 4) / 10 )`, where r10 is
  the rate in tenths of gold and m is the pay tick. The people count is sampled on the month's 4
  quarter ticks, including the pay tick itself. Each quarter is truncated to tenths, and the
  fraction left at the end of the month is dropped, not carried.
- It is **not** based on the count at payment time or on a per-tick average.
- Scripts: `population_tax_people.py`, `population_tax_accrual.py`, `population_tax_check.py`
  (held out).
- **Untested:** a tax change in the middle of a month; I assume each sample uses the level at that
  tick.

## 6. Religion (measured; partly uncertain)

- **Buildings:** chapel is type 95 (kind 36, 250 gold), church type 96 (kind 37, 500 gold),
  cathedral type 97 (kind 38, 1000 gold). Each has 1 priest (unit kind 33), which takes one job.
- **Coverage fields:** block + 0x2B70 is the coverage in percent and block + 0x2B6C is the number
  of people not blessed. Coverage = blessed / 24 in a town of 24 peasants plus the priest.
- **One chapel at (217,347):** 8% at 2000, 29% at 4000 (+2), 45% at 6000, 50% at 7000 (+4), 66%
  from about 9000, and still 66% at 17,500. That is about 2.5 blessings per 1000 ticks, with a
  ceiling of 16 of 24 for one priest.
- **Church:** +1 at once, then slower growth on the same site: 33% at 6000, giving +3.
- **Cathedral:** +2 at once, but coverage stayed at 0 for 10,000 ticks at two sites, even though
  its priest walks to the keep and back. I cannot explain this.
- **Three chapels** (24 peasants and 3 priests): coverage reached 87, 91, 95 and then 100. It counts
  the peasants only (21, 22, 23 of 24 blessed; the field +0x2B6C, not blessed, read 3, 2, 1, 0).
  **At 95% the game gave +8** (community_checks.md).
- **Not measured:** how coverage scales with more people.

## 7. Inn (type 92) and ale

I placed one inn at tick 400 with 20 ale bought at a marketplace. It gave +8 from tick 1400 with 25
people, and +6 with 31 people (96% coverage). The stockpile lost only about 3 ale in 3,500 ticks,
which is a rough figure.

`pending 1 ale N` does not deliver ale in the lab start: the stockpile is full, and stone 150 also
stays pending. Buy ale at a marketplace instead.

## 8. Families

With families on, 4 hovels made 4 women (kind 63, 1 per hovel) and 8 children (kind 64, 2 per
hovel). They changed nothing: people count, housing, bread used, food factor and tax were all
identical to the families-off game over 6000 ticks (`population_families.py`).

Lab caveat: `lab.game(families=True)` only skips sending `families off`. A window where families
were switched off earlier keeps them off, so plan `families on` at tick 1.

## 9. End-game cash-in (exact via section 3)

Starting from popularity 100 with a full town, tax 11 + rations 0 gives a total of -32/month, so
popularity falls 8 points every 200 ticks. Measured from the switch at 2401:

- People stayed at 24 until 4983, then one left every 250 ticks (0.4 per 100 ticks at P 0-4),
  down to the floor of 4.
- Tax paid per month: 48, 48, 48, 44, 38, 31, 25, 19, 12, with people at 24, 24, 24, 21, 18, 15,
  11, 8, 5.

People leaving per 100 ticks by popularity band:

| popularity | 0-4 | 5-9 | 10-14 | 15-19 | 20-29 | 30-39 | 40-49 |
|---|---|---|---|---|---|---|---|
| people per 100 ticks | 0.4 | 0.3 | 0.25 | 0.2 | 0.15 | 0.1 | 0.05 |

When the counter starts at +1000 (a full town), the first departure needs a further 2000 units of
counter.

## 10. Other build types (popularity: none)

| type | kind | name | gold |
|---|---|---|---|
| 57 | 50 | Tunnel Entrance | |
| 59 | 52 | Signpost | |
| 190-193 | 80-83 | unnamed in the text table | 150 each |
| 194 | 84 | unnamed in the text table | 5 |
| 210, 211 | 86, 87 | unnamed in the text table | 50 each |

None of them changed any factor (`population_types.py`).

## Unknown or uncertain

- Why the cathedral does not bless.
- How religion coverage scales with more people.
- Ale thresholds below 96% (taken from the game's code, not measured).
- Fear factor: not measured.
- Tax level 0 behaviour outside the lab.
- Tax changes in the middle of a month.
- The counter value carried over from before an experiment: the rule shows it is capped at
  ±1000, but the value just after a game starts was only inferred (0).

Lab note: games with the Sultan's AI off end by themselves (now fixed: lab.py defaults to
`ai=True`). `population_lib.rgame` restarts a game that freezes.
