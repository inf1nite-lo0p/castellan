# econ9 plan

Status: **steps 0 to 4b built (2026-12-11); steps 3 to 5 not started.** See
[What is built](#what-is-built) at the end for what was done, how it was checked, and what of
steps 0 and 1 is still open.

econ9 is a fresh training run, from nothing, with the same goal as econ8 and a corrected set
of inputs. This page is the work list. Each step says what to change, where, how to check it,
and what must be true before the next step.

## Why a fresh run

The [input audit](input-audit.md) and an outside review of it found that several of the
inputs econ8 is shown are wrong, and others hold less than their names say. Repairing an
input changes what a number means. A player with 48,000 games behind it has learned around
the old meanings, so the clean way to use corrected inputs is to start again. econ8 reached
a score of 99 in about a day and a half from nothing, so this is affordable.

econ8 is kept as it is. It is the benchmark econ9 has to beat.

## What does not change

- **The score.** People times wealth, read once at tick 24,000:
  `sqrt(wealth / 13,017 × people / 300) × 100`. Wealth is gold plus goods in store at the
  game's selling prices. No cap on people. Decided 2026-12-11; not to be reopened here.
- **The rule about strategy.** Inputs carry mechanics and state only. No input says what is
  profitable, what to build, or when. Tricks he finds himself (heavy late taxes, deleting at
  the end) are discoveries, not problems.
- **Training settings**: PPO as in econ8, 128 games and 13 practice games a round, a decision
  every 50 ticks, half the games with moods at econ8's setting, the exam of 64 fixed seeds
  every fourth round, curiosity weight 0.003, the fall-back safety net, inputs levelled by
  their own history. Network size as econ8.
- **The moves.** The same 768. (If a step below shows a move is missing, it is listed under
  "Open questions", not added silently.)
- **Full games only.** Short games are not part of the launch. See "Short games" below.

## Step 0: a harness that checks inputs against the game

Before changing any input, build the tool that proves an input says what its name says.

- `trainer/mech/input_checks.py` (new): for each check, set up a small situation in a game
  window, read the input through the same path the player uses (`policy obs`), and compare
  with the value read straight from the game.
- Situations to cover: all inns dry, some serving, a sleeping inn with drink; a peasant just
  arrived, one ready, one just assigned; a workshop on each of its two products; a tanner,
  hunter and pitch digger delivering; a pile filling to 48; a tax change in the middle of a
  month; starting goods held back by a full store; more than 300 people.
- A read-only audit script, `trainer/tools/audit_inputs.py` (new), that takes a list of
  record files and reports per input: constant or not, share of decisions non-zero, exact
  copies. It must record the code commit, the input list's hash, the record ids read, and
  how many decisions were left out and why. It reads `g*.rec` only and refuses a record
  whose input list differs.

**Done when:** every check in step 1 has a test here that fails on today's code and passes
after the fix.

## Step 1: a correct baseline

Fixes to inputs that exist today. Code is in `bridge/shc-agent/src/policy/` unless said.

| Input | What is wrong | Change |
|---|---|---|
| `ale_cover`, `ale_to_step` | never filled in (`More.ale` is not set by `read_more`, `mod.rs`) | set from serving inns and people: `min(100, inns × 3000 / people)`; test through the reader, not a hand-built struct |
| `inns_dry` | divided by serving inns, not all inns | replace by three counts: inns in all, inns serving, inns dry |
| `inn_drink` | one total, sleeping inns mixed in | keep the total; add drink in serving inns and the least drink among serving inns (0 when none) |
| `score:now`, `score:people` | still cap people at 300 | make `score:now` equal the real score; drop `score:people` (it would copy `people`) |
| `starved:T` | set while the worker is only fetching; mill and bakery always set; recipe amounts fixed | removed; replaced by the work phases of step 4 |
| `at_sites:GOOD` | adds different units under one name | removed; replaced by the staged amounts of step 4 |
| `pending:GOOD` | name suggests goods on the way | keep for the goods present at the start; rename `initial_pending:GOOD` |
| `to_job_fill` | assumes the wrong moment in the 200-tick cycle | measure the moment under econ9's start (step 2), then use the measured value |
| `idle` | counts peasants already given a job, for one decision after each staffing check | replaced by the three counts of step 2 |
| `rate:T`, `since_delivery:T`, `not_yet:T` | read zero for producers the delivery tracker does not cover | complete the tracker first (below); drop these inputs for buildings that provide a service and deliver nothing (inn, church, well and the like) |
| `walk:T` | zero means both "touching" and "no target found" | add a count of workplaces with no target; rename to say it is a footprint gap |
| path inputs (`walk_input`, `core.rs`) | one value for "no way", "no anchor" and "200 steps or more" | add a separate reachable bit |
| `taxpop:N`, `ratpop:0`, `taxgold:3` | the same number at every decision, by construction | removed |
| `time_left`, `norush_left` | copies of `tick` | removed; keep `tick` and the ten bins (renamed `horizon:0..9`) |
| `animals` | counts any ownerless unit with no home, kind unchecked | log the unit kinds first (no input change until known) |

**Delivery tracker** (`bridge/shc-agent/src/works.rs`, `job()`): add the tanner, the hunter
and the pitch digger. Take the ox load from the game instead of a fixed 12 (it is 16 at the
harshest fear setting). Check the case of a pile going from 47 to 48 while a worker's hand
drops by one; fix the booking if a delivery is lost there. A producer the tracker does not
cover must read as "not covered", never as zero output.

**The reward path** (`trainer/shctrain/rl.py`): today the trainer works out goods wealth
from the input `wealth:goods × 100000`. Record raw gold, goods value and people in each
game record, separately from the inputs, and compute the reward from those. Add a test that
the reward equals `wealth_score` of the raw figures at every decision.

**Kept on purpose:** inputs that were rare in econ8 (fear, weapon making, storage failures,
terrain use). A new player may go where econ8 did not.

**Done when:** all step 0 checks pass; trainer and agent tests pass; a 200-game scratch run
with the new input list shows no input that is constant by construction.

## Step 2: labour

New measurements needed first (game windows; scripts go in `trainer/mech/`):

1. The moment of the staffing check under econ9's exact start. Recorded games place it
   between ticks 50 and 100 of each 200; the notes say 96 and, elsewhere, 130.
2. What makes a new peasant ready for work (the notes show 250 to 280 ticks; the cause is
   not known). Find the state in the peasant's record rather than assuming an age.
3. Within one kind of building: which open job is filled first (oldest, nearest, other).
4. Where church, cathedral, cesspit and dancing bear stand in the order. Until measured they
   are left out of the queue inputs, not placed last.
5. Whether a building placed shortly before a check takes part in it (the notes show 10
   ticks before: no; 50 ticks before: yes).

Inputs:

- Three counts in place of `idle`: peasants ready for a job now; peasants not yet ready;
  peasants given a job whose record still says peasant.
- Per workplace type, in place of today's `ahead:T` and `unfilled:T`
  (`core.rs`: `JOB_ORDER`, `ahead`, `jobs_values`): open jobs in kinds measured as earlier;
  open jobs in the same kind, separately. No derived "unfilled" figure.
- Update `trainer/atlas/mechanics/raw_materials.md` and `population.md` so they agree with
  each other on the staffing moment.

**Done when:** on 20 replayed games, the "ready now" count before each check equals the
number of jobs filled at that check whenever jobs were open (within one).

## Step 3: state the game carries between decisions

Each of these goes in **only if** the reading passes its test. If one does not, econ9
launches without it.

| Input | What it is | Test before it goes in |
|---|---|---|
| Arrival counter | the signed counter that brings a person at +1000 and removes one at −1000 (`population.md` sections 3 and 9) | find the field in the game's memory; predicted arrivals and departures match the observed ones on 20 games. If the field is not found, a rebuilt figure is allowed only with a "valid" bit and the same test |
| Tax in force | the level the game is applying, which can differ from the level set (`fear.md`, `econ.rs`) | matches payments on 20 games, including a start with no gold |
| Tax accrued this month | what has built up toward the next payment | exact on 80 of 80 games with tax changes in the middle of a month (today's rebuild matches 77 of 80). Otherwise left out |

Not allowed here: "ticks of top tax still safe", "best tax to the end" or the like. Those
are answers, not state.

## Step 4: what each workplace is doing

Needs validation runs first: for each processing type, compare the phase read from the
worker's record (task step, target, cargo, workplace; see `units.md`, `work_states.md`)
with what happens next, on recorded games.

Inputs, per processing type (mill, bakery, brewery, fletcher, poleturner, blacksmith,
armourer, tanner):

- counts of buildings whose worker is: fetching input, working, holding finished goods,
  delivering, standing with too little input, none of these.
- the recipe in force decides how much input a job needs (crossbows 3 wood, bows 2).

Goods at each stage, each in its own unit, in place of `at_sites`:

- logs and sawn pieces at huts; wood held by workshops; blocks waiting at quarries; blocks
  loaded at tethers; iron waiting at mines; goods in workers' hands, by good.

Progress through the current job (`Field::Progress`, `building.rs`) is rebuilt from samples
every 8 ticks and can merge two short jobs. It goes in, as a count of active jobs and three
progress bins per type, only for types where it matches the measured job length within 10%.

Not allowed here: time until delivery, or whether a job will finish before the end.

## Step 4b: the worst building of each type, not only the average

Today each building type is described by totals and averages, so one stuck building among
five healthy ones barely shows. This step keeps the flat list of inputs and the same network
(no per-building reader yet; see "Left out"), and adds, per workplace type, figures that let
a single bad building show through.

Per type that delivers goods (after the tracker of step 1 covers it):

| Input | What it is | Replaces or joins |
|---|---|---|
| `oldest_delivery:T` | the longest time since a delivery among the type's staffed, awake buildings (capped at 2,000 ticks; a building that never delivered counts from when it was staffed) | joins `since_delivery:T`, which is the shortest |
| `never_delivered:T` | how many staffed, awake buildings of the type have not delivered yet and were staffed more than 1,600 ticks ago | joins `not_yet:T` |
| `gap_max:T` | the largest footprint gap to its target among the type's buildings | joins `walk:T`, which is the average |
| `no_route:T` | how many of the type's buildings have no walkable way to their target | new (uses the reachable bit of step 1) |
| `unstaffed_oldest:T` | the longest a building of the type has waited without its full staff | joins `unstaffed:T`, which is a count |

Per processing type, the phase counts of step 4 already give the spread; nothing is added
there.

Rules for this step:

- Facts only. "Longest time since a delivery" is a measurement; "this building is stalled"
  is a judgement and is not an input. No thresholds that say what is too long, other than
  the caps that keep a number in range.
- A figure with no building to describe reads 0 and is told apart by the type's count, which
  he already has.
- These cannot say *which* building is the odd one. Only a per-building reader can. If
  econ9 shows he reacts to these (for example by deleting or moving more often when
  `no_route:T` is above zero), that is the case for building the full reader next.

Checks (step 0 harness): a town with five bakeries, one walled off: `no_route:75` is 1,
`oldest_delivery:75` climbs while `since_delivery:75` stays low; freeing it brings both back.

Cost: about 5 inputs for each of roughly 20 types, so near 100 inputs. They come from the
per-building loop that already runs for the totals; measure the time per decision before
and after, and keep it under econ8's.

**Done when:** the checks pass and time per decision has not risen by more than 10%.

## Step 5: launch

1. Build the agent, run all tests, load the build into the eight windows
   (`tools/deploy-agent.sh`).
2. Regenerate `docs/inputs.md` from the new input list.
3. Run the audit script on a 200-game scratch run; fix anything constant by construction.
4. Recalculate nothing: the score is unchanged, so the human game stays at 106.23 and
   econ8's figures stay comparable.
5. Start: `python -m shctrain.rl play econ9` with econ8's settings and a new input list.
   Eight windows.
6. The console: add econ9 to the score chart and the replay list; check the timeline names
   any new step kinds.

## What to watch and report

- Score by round against econ8's curve at the same number of games: average, best, the exam.
- The first appearance of each of econ8's habits (woodcutters by trees, apples, market
  wood, the late tax) and anything new: early sales of unused pitch and stone, inns, weapon
  chains, deleting at the end.
- Share of each round's games that failed, and any fall-back.
- After 5,000 games: run the audit script again on econ9's own records.

**econ9 is a success if** its exam average passes econ8's best exam average (102.7 so far)
within the number of games econ8 took, or passes it at all with a visibly different town.
**It is stopped and reviewed if** after 20,000 games its exam average is more than 5 points
under econ8's at the same point.

One run cannot say which input change helped. That is accepted. If that question matters
later, the comparison is: baseline only (step 1) against baseline plus steps 2 to 4, three
training seeds each.

## Short games

Not used. The econ8 pilot (2026-12-11) tested them: two arms from the same saved state, equal
window time, then the same 256 fresh full games. Short games scored 1.41 points lower (95%
range −2.70 to −0.12) and the weakest tenth fell by 2.11, against a bar of at least +1. The
idea is closed for econ9.

## Left out of econ9

- A network that reads each building separately (a small shared reader over one row of
  facts per building, combined by largest and average), or one with memory. Step 4b is the
  cheap stand-in. The full reader is to be tried afterwards as its own two-arm experiment,
  judged like the short-game pilot.
- Map pictures, and a preview of where every possible building would land.
- Each stockpile pile separately.
- Full details of the last four moves.
- Any change to the levelling of inputs.
- More curiosity or rewards aimed at inns or weapons.
- Any table of gold per minute, payback or recommended buildings.

## Open questions

- **Two community reports to test in our version before they become inputs:** who leaves
  first when people depart (reported: the reverse of the hiring order), and which pile a
  market sale takes from (reported: the first, not the smallest).
- **Moves.** Sleep is per building type, deleting picks among few choices, and placing is
  by landmark. If econ9 sees a state clearly and still cannot act on it, the next change is
  to the moves, not the inputs.
- **Orchard ripeness and tree regrowth** are not measured; no input for them.

## Order of work and rough effort

| Step | Needs game windows | Rough effort |
|---|---|---|
| 0 harness | yes (one) | half a day |
| 1 baseline | one, for the checks | one day |
| 2 labour | yes | one day |
| 3 carried state | yes | one day; may end in "left out" |
| 4 workplaces | yes | one to two days |
| 4b worst building per type | one, for the checks | half a day |
| 5 launch | all eight | an hour, then about two days of training |

Steps 2, 3 and 4 do not depend on each other and can be done in any order after step 1.
Step 4b needs the completed delivery tracker and the reachable bit from step 1.

## What is built

### Steps 0 and 1 (2026-12-11)

**The switch.** `policy econ9 on` (agent, `bridge/shc-agent/src/policy/v9.rs`) and the
trainer's `--econ9 true`. Off, the lists are as before: econ8's weights and records still fit.
On, the list is made from every other switch's list: inputs are left out, renamed or added.

**Left out** (compared with econ8's list):

- `ale_cover`, `ale_to_step`, `inns_dry`, `score:now`, `score:people` as they were (replaced).
- `starved:T`, `at_sites:GOOD`, `to_job_fill`, `time_left`, `norush_left`.
- `taxpop:N`, `ratpop:0`, `taxgold:3`, `ratmonths:0`.
- `canmove:tax`, `canmove:rations`, `canmove:gap`, `canmove:make`, `canmove:side`,
  `canmove:reach` (a move of these kinds is always possible), and `short:T` of a type that
  costs nothing. The scratch run found these; they were not in the audit.
- `walk:T` of a type with nothing to walk to (always 0).
- `rate:T`, `since_delivery:T`, `not_yet:T` of a type that brings nothing to a store (the
  quarry, the inn, the church and the like).

**Renamed:** `phase:K` to `horizon:K`, `pending:GOOD` to `initial_pending:GOOD`, `walk:T` to
`walk_gap:T`.

**Added:** `ale_cover`, `ale_to_step` (the game's own coverage), `inns_all`, `inns_serving`,
`inns_dry` (counts), `inn_drink_serving`, `inn_drink_least`, `score:now` (people not cut
off), `walk_none:T`, `reach:ANCHOR:stockpile` and `reach:ANCHOR:granary`.

**The delivery tracker** now books the tanner (worker kind 21, measured in a lab game: four
leather armour made and none booked before) and the hunter (kind 6). An ox load follows fear
(12 stone, and a fifteenth more per level below 0).

**The reward.** The score at each decision is one function, `rl.scores_at`, with a test that it
equals `wealth_score` of the raw figures and that an input list without `wealth:goods` is an
error. The record format was not changed: gold and people are the game's own figures in the
record, and the goods' value is still read from the input `wealth:goods`, which the record
holds exactly as the agent made it.

**How it was checked.**

| Check | Result |
|---|---|
| Agent unit tests (75), trainer tests (117) | pass |
| `python -m mech.input_checks PID --plan GAME` on econ9's list: ale coverage, inn counts and drink, the tanner's deliveries, `score:now` in a lab town and in a 401-people game, the horizon | all pass |
| The same with `--legacy` (econ8's list) | fails where expected: `ale_cover` reads 0 with full coverage, `ale_to_step` 1, `inns_dry` 0 with every inn dry, `score:now` low above 300 people |
| A scratch run from nothing, 208 games on eight windows, econ8's settings with `--econ9 true` | no failed game; the learning step runs; 948 inputs (econ8: 1,004) |
| `python -m tools.audit_inputs RUN` on the scratch run (99,632 decisions) | 109 inputs constant, none by construction: see below |

**Still constant in the scratch run, kept on purpose.** They are constant for this map and
start or for a beginner, not by construction: the fixed landmarks (`anchor:`, `dist:`, `fit:`
of the keep, stone and iron), `stone_home`, `iron_home`, goods the start does not hold back
(`initial_pending:`), things a beginner has not done (`dropped:`, `made:meat`, the hunter's and
the bakery's deliveries), and ground a type cannot stand on (`under_stone:`, `under_iron:`).

**Open from steps 0 and 1:**

- The hunter's deliveries were not seen (no game near player 1 on Aw-Lub): booked like the
  others, unverified.
- The pile going from 47 to 48 while a hand drops by one: not tested.
- `animals`: the unit kinds it counts are not logged yet.
- `idle` and `to_job_fill` wait for step 2 (`idle` is unchanged; `to_job_fill` is left out).
- The tracker's two fixes also reach a game played with econ9 off: econ8's `rate:85`,
  `since_delivery:85`, `not_yet:85` would now move where they read 0 before.
- Situations of step 0 not covered yet: a peasant just arrived or just assigned, a workshop on
  each product, a tax change inside a month, starting goods held back by a full store. They
  belong to the inputs of steps 2 to 4 and are added with them.

### Step 2, labour (2026-12-11)

**Measured** (scripts in `trainer/mech/`, rules in `atlas/mechanics/raw_materials.md`):

| Question | Answer | Script |
|---|---|---|
| When is the staffing check? | Tick 96 of every 200, under eight different starts. The unit turns into the worker at 130. | `staff_moment.py` |
| When is a new peasant ready? | From 202 ticks old, when it leaves the keep door (task step 7 or 8). | `staff_check.py` |
| Two buildings of one kind | The one placed first, whatever the distance. | `staff_pairs.py same` |
| Church, cathedral, cesspit, dancing bear | Church and cathedral are in one group with the apothecary and chapel, after the inn, oldest first. Cesspit and dancing bear have no job. | `staff_pairs.py kinds` |
| A building placed just before a check | Takes part if placed 3 or more ticks before. | `staff_late.py` |
| Not asked, found | Some open jobs are never filled though peasants are ready (workplaces no peasant can walk to). | `staff_check.py` |

**Inputs** (with `policy econ9 on`): `idle`, and the worker inputs of the cesspit and dancing
bear, are left out. Added: `peasants_ready`, `peasants_coming`, `peasants_taken`,
`to_staffing` (share of 200 ticks to the next check), `jobs_stuck` (open jobs a check left open
with peasants still free), and per type with jobs `jobs_before:T` (open jobs in kinds the game
fills earlier) and `jobs_same:T`. Stuck jobs are not in the last two. The list is 1,261 inputs
in the checker's set-up (1,213 before).

**Done when: met within one, not exactly.** 20 replayed econ8 games, 2,156 checks with open
jobs: the check filled min(ready, open jobs that are not stuck) exactly in 97.4% and within one
in 99.1%. The misses that remain are peasants holding a job from an earlier check that are taken
again. The live checker compares the three counts and `to_staffing` with the game at 58
decisions of a full game on all four ticks of the cycle: all pass.

**Not done in step 2:** `jobs_stuck` has no live check of its own (a unit test and the
replayed-games rule only); the last group (apothecary, chapel, church, cathedral) is counted as
"nothing known between two of them" in `jobs_before`, though the rule is now known (oldest
first); no scratch run or audit on the new list yet.

### An outside review of commit 8f86ff8, checked (2026-12-11)

Each claim was checked against the code and the notes by one reader and then by a second one
told to refute the first. Fixed now:

- **Ox loads.** The tracker booked a rounded load; the game carries the fraction. `works::ox_stone`
  now gives 96, 102, 108, 115, 121, 128 for eight loads at fear 0 to -5, as recorded (unit test).
- **A pile going from 47 to 48** booked nothing delivered and nothing lost: room was judged after
  the deposit. It is now judged by what the pile held at the last look.
- **Goods unloaded onto a pile of another good** vanish in the game and were not counted as lost.
  They are now.
- **The checker passed a check that saw no reading.** It now fails the run.

Confirmed, not fixed yet (work for before step 5):

- **The recorded probability of a move.** When a drawn build has no tile it is removed and the
  agent draws again; the recorded probability is that of the last draw on the reduced list, so
  the same move is recorded with different probabilities by the order of failed draws. The trainer
  recomputes on the same reduced list, so the ratio starts at 1, but the gradient is biased
  (`core.rs` draw, `mod.rs` record, `learn.py` improve). Fix: record the list before the draw and
  each failed draw, and score the whole path. How often it happens in econ8 is not measured.
- **Delete cannot pick a walled-in, staffed building** that is neither the newest nor the oldest
  of its type (`hands.rs` `WHICH`). A fourth choice, "unreached", needs a decision: it is a new move.
- **The workshop-product input is the order the bridge sent**, not read back from the game. It
  can differ for a workshop built after the order (for up to 10 ticks), a refused command, or a
  `choose` step. Needs the building record's product byte found.
- **Step 4b's cut-offs** (2,000-tick cap, 1,600-tick "never delivered") are below healthy cycles
  (a brewery works about 2,736 ticks; wheat pauses about 9,000). Use the log scale of
  `since_delivery` instead.
- **The ale check tests the wiring only**: input and reference use the same formula. A check
  against the popularity change the game applies is still to write.
- Ranked inputs 1 and 3 of the review (migration counter, tax in force and accrued) are step 3
  as planned; 5, 7 and 8 (unfinished batches, field and herd state, food rotation) fit step 4 and
  need the readers the notes name.

### After step 2: the plateau, and a fourth delete (2026-12-11)

- **Ordinary builds keep off ground no peasant can reach.** The two huts that never got a
  worker stood on the west plateau (height 80, no way from the keep): a build beside its own
  kind, or near trees at the plateau's foot, could land on it. With `policy econ9 on` a build
  from any anchor but `high` skips those tiles. In econ8's newest 208 games 116 workplaces were
  built up there (106 woodcutter's huts, in 68 of the games); in a 208-game test run on the new
  build, 1 (an ox tether at the edge, by a 3x3 test that may overcount).
- **`delete TYPE unreached`**: the oldest building of the type that the layout finds cut off
  (takes workers, no free tile beside it that a walker from the keep reaches). With it,
  `cut_off:T` per type with jobs. Asked for by the user after the review's finding that a
  walled-in, staffed building could not be picked. Used 4 times in the test run.
- **Test run on the final build**: 208 games on eight windows, no failed game, 1,014 inputs and
  799 moves (econ8: 1,004 and 768), 109 inputs constant, none by construction.

**Later, the right fix for delete (user, 2026-12-11): let him point.** He picks "delete", then
one of his own buildings from a list, each described to the network by its own facts. It is the
same machinery as the per-building view (step 4b's larger version) and changes the network's
shape; not in econ9's first run.

### The hunter's post on Aw-Lub (2026-12-11)

There are no deer on this map (user), which is why step 1 never saw a hunter's delivery: it
is not a gap in the tracker. In econ8's 200 newest games no meat was ever made, yet he builds
about 11 hunter's posts a game (32,282 in his newest 3,000 games) and 99% are staffed at the
end: at 5 wood each they are his cheapest way to hold people in jobs. Whether to leave the
type out of econ9's list (`--skip`) is the user's decision; it is not left out by default.

### The recorded probability of a move (2026-12-11, built)

Review finding 5. A drawn build with no tile is hidden and the draw made again; only the last
draw was recorded, under a mask the earlier draws had shrunk, so the learner's gradient was
biased. With `policy econ9 on` each dropped draw is now a record of its own before its
decision's (`FLAG_DROPPED`, source 3: the mask it was drawn under, the action, its
log-probability). `rl.game` keeps those out of the decisions and gives them as `drops`;
`learn.batch` adds each as a row with its decision's town, advantage and return. The sum of the
rows' log-probabilities is the path's, so the whole path is learned from. econ8's files are
unchanged (no such rows without the switch).

Checked: unit tests on both sides; a three-round run with practice games on eight windows, no
failed game; in 60 of its games 32 dropped draws, 32 rows, each matching its decision's count,
each allowed under its own mask and hidden in its decision's.

### Steps 3, 4 and 4b, and the small items (2026-12-12, built)

Five helpers each took one game window and measured the readings; a sixth checked the worker
phases on replayed games. Their notes and scripts are `trainer/mech/v3_*`, `v4_*`, `v9_*`.
What went in (reader: `bridge/shc-agent/src/stages.rs`, inputs in `policy/v9.rs`):

| Input | What it is | Measured |
|---|---|---|
| `arrival_counter` | player block +0x99C, stored as 2000 + 2C: a peasant comes at 4000 with room, one leaves at 0 | 1,224 of 1,224 tick-to-tick changes on a trace; 274 of 275 arrivals and 9 of 9 departures predicted to the tick on 9 games (the plan asked for 20) |
| `tax_accrued`, `bribe_accrued` | player block +0x2A88 and +0x2A74, tenths of gold: a quarter's share is added on ticks % 200 == 0, the sum is paid in whole gold and reset on ticks % 800 == 0 | the payment rule exact on 900 of 900 months of 30 replayed games |
| `tax_in_force` | the committed level (+0x950); 3 (no tax) until the first tax order, though the slider reads 0 | with the payments above; the report field +0x2AB8 is not safe (it read 11 and 12 after a plan ended) |
| `logs_at_huts`, `pieces_at_huts`, `blocks_at_quarries`, `blocks_to_tethers`, `blocks_at_tethers`, `iron_at_mines` | goods at each stage, each in its own unit | conservation on 10 replayed games: 3,890 of 3,901 (wood), 489 of 492 (stone), 148 of 148 (iron); the misses are goods a sleep order destroys |
| `in_hands:G` (10 goods) | what carriers hold, read only at the step where the hand is goods | hand falls at a store against goods made: 96 to 100% a good |
| `phase_fetch/work/hold/deliver/idle:T` (8 processing types) | each worker's phase from its unit kind and task step, as a share of the type's workers | on 22 replayed games each phase is followed by what it says in 94 to 100% of episodes; `phase_work` equals the building's own working flag at 97 to 100% of decisions |
| `job_second:T`, `ordered_second:T` (fletcher, poleturner, blacksmith) | share of the type's buildings whose job under way (+0x2A2), and whose next job (+0x2A4), is the second product | 12 of 12 delivered items were the +0x2A2 product |
| `walk_gap_max:T`, `oldest_delivery:T`, `unstaffed_oldest:T` | step 4b: the worst building of a type | live check with a hut on the plateau |

Not built, and why:

- **Idle told apart from waiting for input.** `phase_idle` is standing at the workplace: a rest
  after a trip or a wait for input. At the brewery and poleturner it is nearly always the rest.
  He sees the store's stock of the input beside it; no "waiting" label is given.
- **Pitch and goods lying at farms.** No pitch rig near his keep on this map; farms hold no
  amount in their records (cut wheat lies on the map).
- **Progress through the current job.** Not measured in the time.
- **The ale inputs** needed no change: the game's ale points equalled the report's on 58 of 58
  free steps.

Found on the way, not acted on: a sleep order destroys the goods a building holds (a hut's
logs and pieces, the block an ox carries). The workshop product is set per building; only the
agent's re-sending every 10 ticks makes it look per type. Before the first tax order the old
`tax` input reads 0 (the highest bribe) while the game applies no tax. Workshop output
alternates 1 and 2 an item a job. Recipes: crossbow 3 wood, bow 2, pike 2, spear 1, mace and
sword 1 iron.

Checks: `mech.input_checks` (all pass, 1,426 inputs) and the new `mech.chain_check` on his best
game (all pass: counter 31 of 31 quiet intervals, tax figures change only on quarter ticks and
reset on pay days, tax level 414 of 414).

### The phase table after its check on replays (2026-12-12)

The table in `stages::phase()` is the one the check on 22 replayed games ended with; nothing in
it had to change. Per type, an episode of each phase was followed by what the phase says in:
mill 519 of 526 (work to flour), bakery 196 of 196, brewery 52 of 52, fletcher 39 of 39,
poleturner 102 of 102, blacksmith 64 of 64, armourer 48 of 48, tanner 20 of 20; deliveries
reached the store in 94 to 100%. What the check added, and how each point is handled:

- Step 1 is "at the workplace", not "waiting for input": with the input in the store it is a
  fixed rest (about 450 ticks at the brewery and poleturner). The input is named `phase_idle`
  for that reason, and no waiting label is derived; the store's stock of the input is a
  separate input he already has.
- Millers are counted one by one (three a mill), as the check recommends: the phase inputs are
  shares of a type's workers, not of its buildings.
- Steps the table leaves out count as no phase: leaving the job (110, and 115 at the mill),
  the walk home (2 for miller and baker), short steps between phases (4), and a former worker
  who is a peasant again.
- Not settled: waiting on a real shortage at the workshops rests on 2 to 3 episodes a type
  (his towns rarely run out of wood or iron); 7 mill jobs lost their flour for a reason not
  found; the tanner's input is not a store good, so its idle cannot be split at all.

### The first night (2026-12-12)

Started 00:35, fresh, 8 windows. Paused by the user at round 175 (24,816 games) at 09:00.
Average 79.2, exam 82.1, best 90.7; econ8 at the same round: average 79.3, exam 81.6, best
94.4. Ahead of econ8 for the first 75 rounds (about twice the average at round 50), level from
round 100. He plays differently: both quarries in the first minute, 39 bakeries to 25 mills
(econ8: 10 to 36), 23 trades a game (econ8: 10), under 2 tax changes a game (econ8: 9), and no
high-tax finish yet. 26 games failed on a stale read of the manager's heartbeat and were
replayed; `man.up()` now asks again for 4 seconds. Whether the new inputs raise the level
he stops at is not answered before about round 300.
