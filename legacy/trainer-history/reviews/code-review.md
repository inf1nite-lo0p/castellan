# Review of shctrain (run econ2): code, search design, recommendations

Date: 2026-12-09. A read-only review. I did not run the trainer or touch the game. The data was read
at about game 16,470 of econ2, while the run was going (`games.jsonl`, `train-econ2.csv`,
`runs/train/econ2.log`, `bad.json`, `verified.json`, `milestones.jsonl`). The analysis scripts
ran at nice 19 and are in the session scratchpad, not in the project.

## 0. The short version

1. **The search is now mostly chasing noise.** The same plan can give a slightly different result.
   The median size of that difference, measured from 43 re-plays that did not repeat, is
   **0.21 score points**. The median gain when a child beats its parent in the same cell, over the
   last 5,000 games, is **0.11 points**, and **96% of those gains are under 0.5 points**. So most
   "better" archive entries, most new champions and most operator "successes" in the late run
   cannot be told apart from noise. The re-plays show a clear bias: the logged result is usually the
   higher one (mean +0.13 points). This is the winner's curse: the archive keeps the lucky draws.
   The check that catches this (`verify`) only runs when the program starts.
2. **The operator statistics do not adapt in any useful way.** Every operator succeeds 4-8% of the
   time, and the rates move together over time. Credit goes to every op in a child, counts
   duplicates, counts noise wins, and resets to the prior on every resume. Only the 12 `M.OPS` use
   the statistics at all. `cross` (0.5% success) and `random` (0.6%) are nearly dead but keep fixed
   shares.
3. **The directed hints give no measurable lift.** Children with an `aim_*` change succeed 6.5% of
   the time and children without one 6.4% (games 11,000 and later). The hint weights are dominated
   by states that are always true: `tax` alone is 42% of all hint weight, and "lever not in use"
   adds 0.5 at every checkpoint. There is also an index bug: the parent's readout is applied to a
   genome that `cross` and `clean` have already changed.
4. **Progress has stalled.** The archive success rate fell from 14.5% (first 1,000 games) to 5.2%
   (last 1,500). New cells are down to 0-3 per 1,000 games. Peak people grows by about one person
   per 500-1,000 games (90 at game 11,077, 98 at game 15,315). The best score moved from 40.58 to
   41.36 over the last 3,400 games, which is about four noise widths. Every top elite sits in one
   coarse people step (80-99 people).
5. **Evaluations are wasted.** 7-12% of children give exactly their parent's result (19% early on).
   Genomes have grown from 34 to 141 steps on average, with about 5 refused steps a game and about 2
   steps stuck behind a step that never ran.

Recommended order: (A) handle the noise (confirm before accepting, plus an improvement margin);
(B) replace the operator credit with a proper sliding-window bandit and drop the dead operators;
(C) skip children that cannot differ from their parent, and stop the genome bloat; (D) rework the
hint weights and fix the index bug; (E) improve the descriptor and parent selection. All of these
change only the search machinery, not what the bot is told about how to play, so they keep the
"mechanics only, no strategy" rule.

---

## 1. Data evidence

### 1.1 Noise against improvement size

Every "does not repeat" line in `econ2.log` (43 of them), converted to score points with `value()`:

- Differences (logged minus re-played), sorted: -3.65, -0.32, -0.05 ... 0.27 (x5) ... 0.4, 0.43,
  0.6, 0.6, 1.39. **Median absolute difference 0.21; mean signed difference +0.13** (the logged
  result is higher).
- Examples: game 15582 (the champion at the time) was logged at 6877/97 and re-played at 6875/95.
  Game 15708 was logged at 4909/18 and re-played at 5249/26.
- The noise does not look random. Games 15783, 15801 and 15940 were all logged at (5222, 40) and all
  re-played at (5172, 39). Game 15410 went 6225 to 6110, and 14328 and 15706 both went to 4913/39.
  The results look **bimodal and depend on some hidden state**, not like random jitter. Bad games
  are spread over 13 different window pids, so it is not one broken window.
- At the last start, 16 of the 86 unverified archive plans (about 19%) failed to repeat.

Improvement sizes (`games.jsonl`, ids 11,000 and later, child in the same cell as its parent and
scoring higher): n = 493, **median +0.11 points, 25th percentile +0.06, 96% under 0.5 points**.

The current champion, game 16186 at 41.36, beat the verified 41.14 by 0.22 points, which is one
median noise width. It has not been verified.

### 1.2 Stagnation (`train-econ2.csv`)

| games | new cells | better | success rate | best so far | cells |
|---|---|---|---|---|---|
| 0-999 | 40 | 105 | 0.145 | 18.88 | 40 |
| 4000-4999 | 10 | 102 | 0.112 | 30.35 | 73 |
| 8000-8999 | 5 | 78 | 0.083 | 36.77 | 108 |
| 12000-12999 | 2 | 66 | 0.068 | 40.34 | 121 |
| 14000-14999 | 3 | 49 | 0.052 | 40.98 | 125 |
| 16000-16503 | 0 | 27 | 0.052 | 41.36 | 126 |

Peak people over the run (milestones): 74 at game 7058, 83 at 9734, 90 at 11077, 94 at 12208,
96 at 13035, 98 at 15315. The archive has never reached people step 11 (100 people or more).

### 1.3 Operators (success = archive "new" or "better", counted once per child)

| op | tries < 8000 | rate | tries >= 11000 | rate |
|---|---|---|---|---|
| clean | 2814 | .104 | 2035 | .037 |
| add_same_near | 1642 | .111 | 1288 | .071 |
| tweak | 1357 | .115 | 1073 | .076 |
| resite | 1457 | .113 | 1202 | .072 |
| remove / remove_run | ~1700 | .12-.13 | ~1120 | .06 |
| add_build | 1534 | .113 | 920 | .043 |
| swap | 1734 | .114 | 882 | .048 |
| **cross** | 916 | .069 | 643 | **.005** |
| **random** | 228 | .053 | 154 | **.006** |
| aim_blocked | 136 | .206 | 551 | .078 |
| aim_surplus | 286 | .203 | 179 | .078 |
| aim_food | 669 | .108 | 314 | .025 |
| aim_religion | 238 | .105 | 146 | .021 |

- The mutation operators sit in a narrow 4-8% band, which is what you would expect if success is
  mostly noise plus a shared base rate. The weights `0.02 + s/t` (search.py:176) are therefore close
  to uniform.
- Number of ops in a child against success rate (ids 11,000 and later): 1 op .080, 2 ops .077,
  3 ops .073, 6 ops .032, 8 ops .040. The `[1,1,1,2,2,3,5,8]` draw (search.py:177) spends about 25%
  of children on 5 or 8 ops, which do about half as well.
- Directed against undirected: .065 against .064. No lift.
- The status line prints the priors of untried ops (`aim_crowding:0.50 aim_stone:0.50 ...`) as the
  "top ops", because an untried op keeps its [1, 2] = 0.5 prior while real rates are about 0.06
  (search.py:111-112, 282).

### 1.4 Hint weight (a sample of every 50th game, average total weight per game)

tax 56.1, food 19.1, housing 14.7, wood 12.1, spend 6.2, surplus 5.4, ale 4.9, jobs 4.9,
religion 4.5, far 3.7, fear 2.9, gold 1.3, idle 1.2, storage 0.5, crowding 0.1. That is about 132
in total, and **tax alone is 42%**. The tax popularity factor is negative whenever the town is
taxed, so this "hint" is a constant, not a sign of a problem.

### 1.5 Wasted games and bloat

| ids | identical result to parent | mean genome steps | refused steps | steps behind a never-run step |
|---|---|---|---|---|
| 0-1999 | 19.5% | 33.9 | 2.4 | 0.1 |
| 8000-9999 | 9.5% | 106.7 | 3.8 | 0.7 |
| 16000- | 6.6% | 140.9 | 5.4 | 2.2 |

Overall, 1,885 of 16,004 children (11.8%) reproduced their parent's exact gold and people.

### 1.6 Archive shape (rebuilt from the log without the bad games: 126 cells, matching the run)

- The frontier pick (search.py:92-93) ranks by `2*people_step + goods`. Its top quarter has
  31 entries, and **about 20 of them are high-goods, low-score cells** (goods 13-18, scores 20-31).
  For example (10,17) scores 28.25 and (7,18) scores 21.07. The best four cells, (10, 9..12) at
  40.7-41.4, do get in, but they share the 55% frontier probability with those weaker cells.
- The high-goods cells end with weapons and armour in store (bows, spears, metal_armor,
  leather_armor), from armourer builds and market buys. The goods axis rewards storing anything,
  including things with no link to gold or people.
- Every elite above 36 points is in people steps 9-10 (60-99 people). The descriptor has its finest
  steps (5 people) at the low end, where nothing is happening now. The region where all the progress
  is happening (80-99 people) is a single step, so the archive cannot keep stepping stones there.

---

## 2. Correctness bugs and fragile spots

Ordered by impact.

**B1. Directed changes use the wrong indices after `cross`/`clean` (search.py:163-174, diagnose.py:396-408, 382-388).**
`child()` runs `cross` and `clean` first, then `D.directed(..., parent["diag"])`. The `blocked`
entries `[lane, index]` and `diag["ticks"]` refer to the parent's genome. `clean` deletes refused
steps that ran *earlier* in the same lane, so the blocked index now points at a later step, and
`aim_blocked` deletes, moves or shortens the wrong one. After `cross`, the lanes belong partly to
the other parent. Up to three directed calls in a row also shift the indices for each other.
Fix: apply directed changes to the uncrossed parent copy first (then cross or clean), or remap the
indices after each deletion, or skip directed changes when `cross` was used.

**B2. Accepting a result on a single noisy game (search.py:200-214; Archive.offer 75-84).**
A child enters or replaces a cell, becomes champion and earns operator credit on one game, with no
margin. See 1.1. This is the main algorithmic problem, covered in section 3.

**B3. `verify()` only runs at start, checks once, and treats errors as success (search.py:294-339, 380).**
- A 9-hour run keeps unverified elites for its whole length, and about 15-20% of them are wrong.
- One equal re-play marks a plan verified for good (`verified.json`). With bimodal noise, a lucky
  plan can match once by chance. Verification is also not tied to how the game was played (turbo
  had to be handled by hand with `verified.before-turbo.json`, and the saved-start games
  15622-15973 have no tag in the log).
- `except Exception: ok.add(...)` (line 319): a plan whose check crashed counts as verified.
- When a plan does not repeat, the new result is thrown away, although it is just as real as the
  logged one. Keep both, and use the lower one or the mean.
- After the archive is rebuilt (lines 331-335), `self.far` is not recomputed (it only is on the
  resume path), `picked` counts are lost, and milestone rows for dropped games stay in
  `milestones.jsonl`.

**B4. Operator credit (search.py:209-212, 176).**
- Every op name in `ops` gets full credit. `ops` can name the same op several times (for example
  `add_same_near` twice), so a child counts as several tries and successes.
- A success is any archive change. That includes a noise-sized "better" and a new cell at
  people step 2, both weighted the same as a new champion.
- The statistics are cumulative over the whole run (not windowed), so they cannot follow how
  operator usefulness changes as the search matures.
- They are not rebuilt on `--resume` (only `note()` replays the log), so they reset to [1, 2] at
  each of the run's 8 or more restarts.
- Only `M.OPS` use them. The probabilities for `cross` (0.12), `clean` (0.5), directed (0.5),
  `random` (0.03) and the number of ops are fixed.

**B5. Pool size and window bookkeeping (evaluator.py:195, 211-230; search.py:387).**
- `Pool.replace()` appends the new window but never removes the dead one. `run()` fills up to
  `len(self.pool.windows)`, so after 10 replacements (this run) it keeps about 21 futures in flight
  on 11 workers. The extra children wait in the executor queue, built from an archive that is 10 or
  more games out of date. Use the count of live windows instead.
- `self.free.get()` has no timeout. If every window dies or cannot be replaced, the worker threads
  block for ever and the run hangs instead of ending.
- `replace()` runs in a worker thread and calls `man.set_role`, which reads, changes and writes
  `roles.json` without a lock. Two windows dying together can lose a role, and the main thread also
  writes this file. An exception inside `replace()` (in a `finally`) replaces the game's own error.
- Only `WindowError` and `ManagerDown` are retried (evaluator.py:201). Anything else (a `KeyError`
  from a malformed reply, for example) goes straight to `run()`, which logs "a game failed". The
  child's key is already in `seen` (search.py:187-188), so that plan is never tried again.

**B6. Resume details (search.py:107, 120, 122-139).**
- The progress csv is opened with `"w"` (line 120) *before* the check that exits when the log
  already exists (line 139). Starting a run name that already exists without `--resume` empties the
  wall's csv and then exits.
- The rng gets the same `--seed 42` at every resume, so each session starts the same random
  sequence again. It is not fatal, because the archive differs, but it hurts diversity. Seed with
  `seed + n` or with saved rng state.
- `picked` counts (used in parent selection) and operator statistics are lost on resume.

**B7. `clean` (mutate.py:202-218).** It returns True whenever the parent had refused steps, even if
nothing matched (so "clean" gets credit for nothing). It also deletes the *first* step with the same
command text, which can be an earlier successful copy of the same command rather than the refused one.

**B8. `far` hint picks sites that are not nearer (diagnose.py:427).**
`(sp.walk(...) or 0) < (now or 0)`: a site whose walk is `None` counts as 0 and therefore as
"nearer". It is also O(sites x ground) a call, run on the main thread. Cache it per type and store
layout.

**B9. Small inconsistencies.** `mutate._lane` caps lanes at 4 while `genome.LANES` is 8. `cross`
can make up to 8, `fix` trims to 8, and directed `_place` never adds lanes. `fix()` trims oversized
genomes from the longest lane's end, which drops steps without reason. The `milestone()` 2% rule
uses scores that may be noise.

**B10. Provenance.** Games 15622-15973 were played by `attic/search.snapshot-start.py` from a saved
start, and they are in the same `games.jsonl` with no field that says so. Several archive elites come
from that range (15587, 15610, 15779, 15781, 15931). They passed one re-play, so they are probably
fine, but add an `eval` or `version` field to every game record. Then verification and resume can
tell evaluation conditions apart.

---

## 3. Search-design assessment

### 3.1 Noise in a MAP-Elites archive
The literature says plain MAP-Elites does badly under uncertain fitness. An elite is a maximum of
noisy draws, so lucky solutions take cells and block real improvements. See Flageat & Cully,
*Uncertain Quality-Diversity* (IEEE TEVC 2024, https://arxiv.org/abs/2302.00463), which proposes
Archive-sampling, Parallel-Adaptive-sampling and Deep-Grid. See also *Fast and stable MAP-Elites in
noisy domains using deep grids* (https://arxiv.org/pdf/2006.14253) and Extract-QD
(https://arxiv.org/html/2502.06585v1). The econ2 data shows exactly this: a positive bias in the
logged scores and improvements smaller than the noise.

Here the noise is rare (most plans do repeat exactly) and looks bimodal. So the cheapest good fix is
to **confirm on entry**: re-play a child only when it would change the archive. That is about 5-8%
of games now. Accept it only if both games agree, or store both and score it by the lower one. Add
a margin as well, for example "better" only when the score beats the holder by 0.3 points or more,
or when gold, people *and* the re-play all agree. Keep `verify()` for old elites, but also re-check
elites now and then while the run goes (for example the top 10 every 2,000 games, like
Archive-sampling).

### 3.2 Operator selection
This is a textbook non-stationary adaptive-operator-selection problem. The standard methods are a
sliding-window UCB or probability matching with a minimum probability, with credit given as the
size of the improvement rather than a 0/1 (Fialho et al., *Analyzing bandit-based adaptive operator
selection mechanisms*, https://dx.doi.org/10.1007/s10472-010-9213-y; FRRMAB, Li et al. 2014).
Multi-Emitter MAP-Elites uses UCB1 over only the last 50 generations to choose emitters
(https://arxiv.org/pdf/2007.05352). The current scheme (cumulative counts, any archive change
counts, every op credited, reset on resume) cannot tell the operators apart, as table 1.3 shows.

### 3.3 Descriptor
`(peak people step, goods ever stored)`.
- Peak people is close to the objective (people is half the score). The steps are fine where
  nothing happens now (5-40 people) and coarse where everything happens (80-99 is one step, and the
  next is 100-124). Give it even-width steps across the top, or a CVT or adaptive grid.
- "Goods ever stored" is cheap to game (one market buy adds one good) and rewards weapons and armour
  with no link to the score. Half the frontier is such cells. Mechanics-only alternatives: number of
  distinct building *kinds* that worked (`summary.kinds` is already logged), people at mid-game
  (tick 12,000), housing capacity, or the tick when the town first passed N people. These describe
  *what the town became* without saying what is good, and they line up better with stepping stones
  toward a larger town.

### 3.4 Parent selection
The 55/15/30 mix with a 1/sqrt(1+picked) penalty is reasonable. Two problems:
- The frontier ranking counts goods heavily (see above).
- No selection pressure comes from *productivity*. "Curiosity" scores (Cully & Demiris, *Quality and
  Diversity Optimization: A Unifying Modular Framework*, IEEE TEVC 2018) raise the selection weight
  of parents whose children enter the archive. Monte Carlo Elites (Sfikas et al., GECCO 2021) treats
  parent selection itself as a bandit. With 532 distinct parents used since game 11,000, and the top
  10 taking only 12%, selection is very spread out.

### 3.5 Directed hints
They do not help yet (6.5% against 6.4%), for these reasons:
- A hint's weight scales with how many checkpoints a condition lasts, not with how useful acting on
  it is.
- Constant conditions (tax being negative whenever there is tax, "lever not in use" for fear,
  religion and ale) dominate.
- Every waited build adds a hint for *each* cost good, including `gold`, at up to 8.0 weight.
- The index bug B1.

Keeping the "readouts only" principle, I would: weight each hint *class* once per game (for example
by its largest value), drop or down-weight hints that are present in nearly every game (no
information), and let a bandit learn the per-class probability from outcomes. Learning from outcomes
is the search's own experience, not human strategy.

---

## 4. Recommendations, in priority order

| # | Change | Expected benefit | Effort |
|---|---|---|---|
| 1 | **Confirm on entry.** When a child would be "new", "better" or champion, play it again (a different window if possible). Accept it only if it repeats exactly; otherwise store the lower result. Credit only confirmed successes. | Stops the archive and champion from filling with lucky draws (about 15-20% of elites now). Makes every other statistic meaningful. Costs about 6% more games. | Small: about 40 lines in `run()`/`record()` (the future's callback re-submits). |
| 2 | **Improvement margin.** "better" needs at least about 0.3 points (or a configurable epsilon) over the holder; ties go to the shorter genome. | Stops "+1 gold" churn. Gives parsimony pressure for free. | Very small (`Archive.offer`). |
| 3 | **Find the cause of the nondeterminism.** Log per game the window's games since launch, the previous plan's id, and whether a wash came first. Then group the bad games. The repeated (5222,40) to (5172,39) pattern suggests a reproducible hidden state. | If it is found and removed, items 1-2 become cheap insurance and the noise floor goes to 0. | Medium (diagnosis). |
| 4 | **Sliding-window bandit for every choice.** Use it for operators, the number of ops (1/2/3/5/8), cross on or off, directed on or off, and hint class. Credit = confirmed improvement size (or 1 for a new cell), split over the child's distinct ops, window of about 2,000 uses, minimum probability about 2%. Rebuild it from the log on resume. | Moves budget to 1-3-op children (2x the success rate of 6-8) and away from `cross` and `random` (about 0.5%), which together take about 15% of children. | Medium (about 80 lines). |
| 5 | **Skip children that cannot differ from their parent.** Before playing, compare only the steps that can run: drop steps behind a parent's blocked index and steps the parent's game refused. If the child's "effective key" equals the parent's, make another child. Also always run `clean` (with the B7 fix), not 50% of the time. | Saves most of the 7-12% identical-result games and lowers bloat. | Small to medium. |
| 6 | **Fix B1** (directed indices) and **B5** (live-window count, `free.get` timeout, role-file lock). | Correct `aim_blocked`. No stale or over-queued children. No hang on mass window loss. | Small. |
| 7 | **Hint weights.** Weight once per class per game; drop always-on hints; cap the cost-good hints; let item 4's bandit set the class probabilities. | Directed changes stop being mostly random tax changes. | Small. |
| 8 | **Descriptor.** Finer people steps from 60 up (or steps by share of 300), replace "goods ever stored" with building kinds that worked or a mid-game readout; frontier key without the goods weight. | More stepping stones exactly where progress is stuck (80-100 people). Parents spent on likely improvers. | Medium. Start a new run name, because cells change. |
| 9 | **Periodic re-verification** of the top elites during the run, and tag every game with its evaluation mode/version (B10). Make verified status depend on the version. | Long runs stay honest. Resume after a code change is safe. | Small. |
| 10 | **Housekeeping:** B6 (open the csv after the exists check, rng seed per session), B7, B8, B9; status line showing only ops with 30 or more recent tries. | Fewer surprises. | Small. |

All of these are search machinery or measurement. None of them tells the bot what to build, in what
order or how much, so the "mechanics and information only" rule holds. The descriptor ideas in 3.3
describe the resulting town, as the current people and goods axes already do. They are not targets.

## 5. What I could not verify

- The root cause of the non-repeating results. The data shows only that it is not tied to one
  window and that it often gives the same alternative value.
- Whether the saved-start games (15622-15973) that remain in the archive were played under
  conditions equal to today's. They passed one re-play each.
- Exact operator effects with noise removed: every rate above includes noise "successes".
- I did not run any code against the game. Every finding comes from reading the code and the logs.
