# econ9 plan

Status: **planned, not started** (written 2026-12-11). Nothing in this page is built yet
unless it says so.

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

Not at launch. A cut game needs a predictor trained on full games of a steady player with
the same inputs, so there is nothing to use until econ9 itself plays steadily. Whether it is
added later depends on the econ8 pilot (2026-12-11) and a repeat with a second seed.

## Left out of econ9

- A network that reads each building separately, or one with memory.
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
| 5 launch | all eight | an hour, then about two days of training |

Steps 2, 3 and 4 do not depend on each other and can be done in any order after step 1.
