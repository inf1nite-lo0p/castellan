# Fairness audit: can the bots do and see what the human did?

Date: 2026-12-09. Compared: the owner's recorded game (`runs/bot/human-play-2-13017g.json`,
13,017 gold / 304 people) and the econ2 champion (`runs/train/econ2/best.json`, 6,923 / 154), plus
the whole econ2 log (59,587 games). Games were replayed in window 26968 only. Scripts and raw data
are in the session scratchpad (`/tmp/claude-1000/s/882669978045/scratchpad/audit/`), not in the project.
The human recording was not copied into `runs/train` or `shctrain/`.

Each gap is labelled:
- **TOOL/INFO**: something the bots lack (an action, a place, a number, a way to express or reach a plan).
  Closing it keeps the "mechanics and information only" rule.
- **STRATEGY**: closing it would mean telling the bots how to play. Not allowed.

Earlier findings (box, type 342, wood at 0, good things instead of ale, 873 vs 370 actions) are not
repeated except where new evidence was added. `reviews/code-review.md` (noise, operators, hints)
is not repeated.

**Replay noise.** The same stamp-free human plan (see 1.2) played twice gave 12,840/305 and
13,050/308. So differences under about 250 gold or 4 people below are within noise.

---

## 0. Gaps, ranked

| # | Gap | Measured effect / evidence | Kind |
|---|---|---|---|
| 1 | Type 342 (kind 70, 60 gold, 3 workers, no inputs) is not in the bots' list | Human plan without its nine 342s: **12,585 / 278** against 13,050 / 308 (about −30 people) | TOOL |
| 2 | A plan cannot repeat or keep reacting. A wait gives up after 4,000 ticks and the lane goes on anyway. A plan can have at most 400 steps | The human game needs at least **451** steps even with market runs merged. **1,305** logged plans sit at the 400 cap | TOOL |
| 3 | Sites: the map box, the step-3 grid (it misses every gap between tree rows), and no tight packing | Human plan moved to the nearest free bot site: **12,274 / 294** (−6% gold, −14 people). 36 of 49 hovels and the market lie outside the box | TOOL/INFO |
| 4 | The search almost never reached a large town | Housing **never ≥ 200** in 59,587 games (max 194; the human had 322 at tick 10,800). At most 33 hovels in any plan (human 49), never 8+ inns (human 10), at most 9 fletchers (human 24), crossbow choice in 0.16% of plans | search reach (TOOL) |
| 5 | Readouts: screen-number waits were added late and almost never tried. Work speed is dropped from the recorded checks. No wait can read single popularity factors, stockpile room or housing total | Each screen readout appears in ≤ 26 of 59,587 games; `granary_room` in 0 | INFO |
| 6 | Timed (`at`) builds do not wait for their cost | 12 of the champion's 28 refused steps were timed builds it could not afford at that tick | TOOL (minor) |

Everything else the human did can be written as bot steps (section 1).

---

## 1. Action-space audit

### 1.1 What each command in the recording is

The source is `addresses.rs` (`cmd_build` 0x1C = 28, `cmd_market` 38, `cmd_delete` 29, `cmd_sleep` 43), the
shc-bridge README (34 = tax), and replays with commands removed. A raw command carries six parameters.
Parameters left over from the previous command stay in the buffer, so trailing values are often stale.

| id | n | parameters (real ones) | meaning | bot step | can the bots express it? |
|---|---|---|---|---|---|
| 28 | 329 | x, y, type, size, … | place a building | `build` | yes, except **type 342** and positions not in the site list (section 2) |
| (agent `build`) | 2 | type x y | two granaries at ticks 130/147 | `build` | yes |
| 38 | 315 | side (0 buy, 1 sell), good id | trade one lot at the market | `market` (1-50 lots) | yes: all 20 goods, any side. Per-step amounts are drawn from 1,1,2,3,5,10,20,50 and tweaked ×0.5/×2/×3 |
| 15 | 127 | 0, then the stale buffer | a UI action with no economic effect | none needed | removing all 127 gives the **identical** game (13,017 / 304) |
| 16 | 1 | 1249 | unknown. It uses up one building stamp (every later stamp is +1); nothing else changed through tick 13,800 (buildings, units, goods, people compared every 200 ticks) | none needed | dropping it only breaks the recording's later stamp-addressed 33/29 commands (12,573 / 303): an artifact, not an effect |
| 29 | 44 | record id, 50, stamp | delete a building (half the cost back) | `delete KIND X Y` | yes. All 44 deletions were of the human's own buildings: 23 mills, 10 inns, 9 type-342, 2 woodcutters |
| 33 | 24 | record id, choice, stamp | workshop product | `choose` | yes. All 24 were choice 18 (crossbows) on fletchers; `choices` has 12:[17,18] |
| 34 | 22 | level | tax | `tax` | yes. 22 clicks, about 9 real changes, levels 3-11 |
| 35 | 5 | level | rations | `rations` | yes (4, 2, 2, 1, 0) |
| 43 | 2 | kind | sleep: inns (kind 22) at 21,333, woodcutters (kind 3) at 22,626 | `sleep` | yes. Removing both gives 13,019 / 303 (no effect) |

Trades in detail: buy wood 154 lots (770 wood), buy ale 5; sell stone 61, apples 31, metal armour 17,
crossbows 17, wood 11, pitch 10, wheat 5, hops 4.

### 1.2 Restricted, not missing

- **Plan size.** `mutate.MAX_STEPS = 400`. The human game as bot steps: 329 builds + 68 delete/choose
  + 36 market steps (runs of the same trade within 300 ticks merged into one batched step) + 9 tax
  + 5 rations + 2 sleep + 2 build = **451**, before any wait. Not expressible. Log: median plan 201
  steps, p99 = 400, **1,305 plans at the cap**, 7,508 at 350 or more.
- **No repetition.** The human's 154 wood buys and 61 stone sales are spread over the whole game,
  each one placed when stock or gold allowed it. A bot plan has only one-shot steps (lanes plus timed
  steps; the agent's `queue` has no loop), so each repeat costs a separate step and a separate lucky
  mutation. The champion has 15 lane and 24 timed market steps. Its wood buys add up to about 24
  lots, against the human's 154.
- **Waits give up.** A `wait WHAT` step is dropped after 4,000 ticks (`schedule.rs` PATIENCE), and
  the lane then **runs the next step anyway**. So "do X once Y holds" becomes "do X once Y holds, or
  after 4,000 ticks". In the champion, **11 of its 17 waits gave up**. In the last 5,000 logged games,
  18,709 of 58,215 "at least N" waits on goods ask for more than 1,000 units, so they act as 4,000-tick
  timers.
- **Lanes.** `mutate._lane` makes at most 4 lanes (the agent has 8). 53,571 of 59,587 plans have
  exactly 4.
- **Timed builds don't wait.** An `at` build fails if its cost is not in store on that exact tick.
  In the champion, 12 timed builds were refused with "cannot afford", and the search only learns this
  through `clean`.
- **Delete / choose** are only generated for buildings the plan itself places (`add_on_building`).
  That covers every human case.
- **The raw recording is fragile.** Its 29 and 33 commands address buildings by record id and stamp,
  so any shift in stamps makes them miss. One replay with extra read-only snapshots came out
  10,214 / 311. For the ablations I used a stamp-free version: 29 and 33 rewritten as
  `commandat KIND X Y …`, 15 and 16 dropped. It plays 12,840-13,050 / 305-308.

---

## 2. Placement audit

Gap = tiles (larger of |dx|, |dy|) from each human placement to the nearest listed site of the same type
(`space_awlub.json`: box x 40-330, y 200-399, step 3, plus fine lists for rare types and lattices for
stockpile 5 / granary 4).

| type | n | 0 | 1 | 2 | 3-5 | 6-10 | 11-20 | >20 | no site | outside box |
|---|---|---|---|---|---|---|---|---|---|---|
| 50 Fletcher | 24 | 1 | 23 | | | | | | | |
| 51 Woodcutter | 175 | 14 | 138 | 4 | 15 | 4 | | | | |
| 52 Stockpile | 6 | 1 | | | 1 | 1 | 2 | 1 | | |
| 54 Hovel | 49 | 2 | 13 | 1 | 1 | 8 | 15 | 9 | | **36** |
| 55 Ox tether | 4 | | 4 | | | | | | | |
| 56 Quarry | 2 | 2 | | | | | | | | |
| 72 Orchard | 12 | 12 | | | | | | | | |
| 74 Mill | 23 | 3 | 20 | | | | | | | |
| 77 Marketplace | 1 | | | | | 1 | | | | 1 |
| 80 Granary | 2 | | 2 | | | | | | | |
| 81 Armory | 4 | | 4 | | | | | | | |
| 84 Armorer | 8 | | 8 | | | | | | | |
| 90 Iron mine | 2 | 2 | | | | | | | | |
| 92 Inn | 10 | | 10 | | | | | | | |
| 342 (kind 70) | 9 | | | | | | | | **9** | |

**67 of 331 placements have no site within 2 tiles.** Every one of them stood in the human's game, and
the game's own `check` at the start of a fresh game says all 67 can be placed there, except the five
stockpiles, which need a neighbouring pile.

- **Hovels (33 far):** 36 of 49 are outside the box: west of x = 40 or north of y = 200 (around
  x 20-75, y 160-220), plus three at x 335-343. Up to 40 tiles from any site.
- **Woodcutters (19 far, all inside the box):** rows y = 264 and 268 between tree rows in the two
  starting forests. The trees stand at y = 263, 267, 271 (a 4-tile period) and the site grid uses
  y ≡ 2 (mod 3), so every grid point puts a 3×3 hut on a tree row. A full one-tile scan of both forest
  areas (1,976 tiles) found **228 placeable woodcutter tiles touching a tree; the site list has 23**.
- **Stockpiles:** the chain at y = 325, x 214-234, is 5-25 tiles from a listed site, but it can be
  reached through the 5-tile lattice from listed site (209,325). Not a real gap.
- **Marketplace** at (30,200): outside the box.
- **Orchard, quarry, iron mine:** every human site is exactly a listed site. The human used all 12
  orchard sites.
- **Packing:** the human packs 4×4 buildings at a 4-tile pitch (armorers and fletchers around
  (207-236, 314-345)). On a 3-tile grid the closest two 4×4 buildings can stand is 6 tiles apart.
- **Measured cost:** every human build moved to the nearest listed site that does not overlap an
  earlier moved build (median move 1 tile, 90 moved more than 2, 61 more than 5), everything else the
  same: **12,274 / 294 against 13,050 / 308**.

Kind: TOOL/INFO (where the game allows a building is a mechanic). Moving the box or the grid gives the
bots no advice.

---

## 3. Timeline: where the games part (200-tick readouts of both games)

Numbers are (gold, people, housing).

| tick | human | bot |
|---|---|---|
| 1,200 | 3000, 23, 74. 8 hovels, 27 woodcutters, stockpile chain | 2546, 23, 50. 5 hovels, **10 shrines + 5 maypoles: fear +5, work speed 50%**, tax 8 |
| 2,400 | 140, 47, 74. **8 inns** placed, wood bought from tick 1,333 on | 2555, 45, 58. Wood 6 |
| 3,600 | 140, 71, **138** | 2812, 51, 58. Popularity 68 (tax 11) |
| 4,800 | 1885, 95, 138. **Ale +8, coverage 100%** from the 10 starting ale, no brewery | 3951, 53, 58. Wood 0 |
| 7,200 | 826, 140, 186 | 3868, 53, 58 |
| 10,800 | 589, 195, 322 | 4166, 74, 74 |
| 12,000 | 193, 217, 322. Nine type-342 placed at 11,714 (27 jobs for 540 gold) | 4344, 74, 74 |
| 16,800 | 2642, 296, 402. 16 mills (no wheat) | 4566, 126, 146 |
| 19,200 | 4391, 323, 402. Tax 11 from 18,002, rations 0 from 18,078 | 4884, 128, 154 |
| 24,000 | 13017, 304, 402. 42 deletions (19,436-21,416) and 75 sell lots (19,197-23,397) | 6923, 154, 162 |

What the readouts show, and what the bot's plan could not see or do at each point:

- **Housing-bound and jobs-bound.** The atlas rule is people < min(housing, jobs + 24). The bot had
  people ≥ housing in 25 of 120 readouts, and people ≥ jobs + 22 in 58 of 120. The human: 3 and 25.
  The bot had both limits in force for most of the game.
- **Idle gold, no wood (ticks 2,400-12,000).** The bot held 3,704 gold on average with wood under 10 in
  39 of 49 readouts. Its four lanes had woodcutter builds at their heads waiting 2,949-3,937 ticks for
  3 wood. Four of its waits gave up at 4,000 ticks. The plan had no step that turns gold into wood when
  wood stays at 0: one-shot buys only, and they sit far down the lanes. The readouts that would show
  this (`wood` below, `beds` below, `idle`) exist in the wait vocabulary but are nearly unused (section 4).
- **Work speed.** The bot ran at 50-90% work speed (mean 73%) from good things. The human ran at 100%.
  The evaluator's recorded checks keep fear, but not `work_speed` or `good_things` (both are in the
  snapshot), so neither the archive nor the hints ever record what fear +4 costs.
- **Ale.** The human got ale +8 for about 5,000 ticks from 8 inns and the 10 starting ale, and +6 later
  from 25 bought ale. The champion has no inn. In the log, 22% of plans have an inn, 0.21% have 4 or
  more, none has 8 or more.
- **Jobs.** The human's people rose with each batch of job buildings (342, mills, fletchers). People
  then fell only 323 → 304 after the job buildings were deleted at the end. The bot's last 6,000 ticks
  sit at 126-154 people, with jobs 102-136.

---

## 4. Search audit (econ2 log, 59,587 games, streamed at nice 19)

### 4.1 Plan contents against the human's game

| | econ2: plans that reach it (of 59,587) | human |
|---|---|---|
| hovels ≥ 20 / ≥ 25 / ≥ 30 | 14,786 / 1,513 / **51**; max 33 | 49 |
| housing seen at a checkpoint ≥ 200 | **0** (max 194) | 322 by 10,800 |
| peak people ≥ 150 / ≥ 200 | 329 / **0** (max 156) | 323 |
| inns ≥ 1 / ≥ 4 / ≥ 8 | 13,109 / 126 / **0**; max 7 | 10 |
| fletchers ≥ 4 / ≥ 8 | 100 / 1; max 9 | 24 |
| fletcher set to crossbows (choose 12→18) | **98 (0.16%)** | 24 of 24 |
| armorers ≥ 4 | 20; max 7 | 8 |
| mills ≥ 15 / ≥ 20 | 440 / 21; max 26 | 23 |
| orchards ≥ 6 / 12 | 103 / 0; max 7 | 12 |
| woodcutters | in 95%, mean 46 when present, max 138 | 175 placed |
| wood bought in total, more than 70 lots | about 290 plans; most plans buy 0, 20 or 70 | 154 lots |

### 4.2 Never or hardly tried

- **Good things:** gardens (12 types) 0.2-2.4% each, statues 0.6-3.7%. The shrine type 319 is in 71%
  of plans, inherited.
- **Market:** every good was traded somewhere. The rarest: buy iron 0.6%, buy pitch 0.6%, buy bows 0.5%,
  sell metal armour 1.2%.
- **Tax and rations:** every level is used in 45-92% of plans (tax 1 is lowest at 45%; rations 0 at 21%).
- **Waits:** in the whole log, waits on stone (153k steps), pitch (80k), gold (71k), people (71k),
  hops, wheat, tick and wood dominate. The screen readouts appear in only a handful of games each:
  popularity 26, ale_coverage 23, mood 20, idle 20, blessed 15, unstaffed 12, beds 10, piles 9,
  food about 13, **granary_room and armory_room 0**. They first appear at line 56,144 of 59,587 (added
  late), so the search has had about 3,400 games to try them. In practice they are untested.
- **Map regions:** 44.5% of all build steps are at x 200-249, and 0.3% at x < 50. Nothing north of
  y 200 (box). 66 of the 379 10×10 cells that have sites got under 0.01% of builds. The bots' hovels
  are 37.7% in x 250-299 / y 200-249. The human's hovels are all at x < 100 / y 150-249 or x ≥ 300.
- **Plan shape:** 4 lanes in 90% of plans (the cap). Timed steps median 60, max 98. Distinct building
  types per plan median about 22. Plans at the 400-step cap: 1,305.

What blocks reaching the human's scale is not one forbidden action. It is that growing from about 20
to 49 hovels, or to 8+ inns, or 24 crossbow fletchers, takes many single-step mutations, each of which
must pay off on its own in a noisy archive with a 400-step cap. Ways for the search to reach such a
plan are machinery (TOOL): for example operators that repeat a step or a run k times, a larger cap,
and descriptors that reward housing or jobs as *what the town became*. Choosing particular counts or
building types for it would be STRATEGY.

---

## 5. Notes on the two unidentified commands and type 342

- **Type 342 / kind 70:** the game's text has no name for kind 70 ("70"). It costs 60 gold, is size 4 and
  needs 3 workers. Its workers fill within about 800 ticks. It needs no inputs, and its buildings stayed
  until the human deleted them at 19,436-19,593. 60 gold is the price of the water pot in Stronghold
  Crusader, and `build_space.py` says water pots were never identified. Both point that way, but I did
  not confirm it. For the economy it makes jobs for gold alone: 20 gold per job, no wood,
  no walk.
- **Command 16** (parameter 1249) remains unidentified. The only measured effect is one building stamp.
- **Command 15** is a UI action with no economic effect (exact replay without it).

## 6. What I could not determine

- The name and purpose of kind 70 (water pot is a guess), and what command 16 is.
- How much of the 6,100-gold difference each gap explains together. The ablations measure them one at a
  time, on the human's plan, within about ±250 gold of noise. Type 342 and placement together explain
  about 1,200 gold and 40 people. Most of the rest is how much of the reachable space the search covers
  (section 4), which no single tool fixes.
- Whether the human's large-scale pattern (jobs as a people cap, deletions at the end) would be found
  with the gaps closed. I did not run the search.
- Whether the 10,214 / 311 replay (extra snapshots added) was caused by the snapshots or by the known
  run-to-run hidden state. The raw recording's stamp-addressed commands make it very sensitive to either.
