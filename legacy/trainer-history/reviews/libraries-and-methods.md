# Libraries and methods for the SHC economy learner

Review date: 2026-12-09. Covers `shctrain/` as of run econ2 (16,501 games logged, best score about 41).
Sources were read on the web on this date; where a claim rests only on a search snippet it says so.

## The short answer

1. **No library would make the search much better. The gains are in the method.** The evaluator
   (real game windows, about 2 games a second) and the genome (variable-length lanes of structured
   steps) fit almost none of the mainstream libraries, which assume vector-valued solutions (pyribs,
   CMA-ES, Nevergrad, EvoTorch, pymoo) or fast vectorised simulators (QDax, Sample Factory, RLlib).
   Wrapping the current genome to fit them would cost more than the parts they would replace.
2. **Get more out of each game; don't buy more games.** You already log 16,501 games with plan, checkpoints
   every 2,400 ticks, ops and parent (`runs/train/econ2/games.jsonl`). That log is free training data
   for a cheap outcome predictor (the DSA-ME / SAIL idea). A predictor that screens 10 to 20
   candidate children and sends only the most promising few to a window is the biggest
   gain for the effort.
3. **Handle the noise properly; don't treat the game as deterministic.** `search.py` says "a child is
   played once (the game is deterministic)", but `verify()` has already dropped 33 of the 414 elites it
   re-checked (8%). The 2023 to 2025 uncertain-QD papers say MAP-Elites
   in noisy settings fills up with lucky elites. Their recommended default (Extract-ME) spends a fixed share of each
   batch (25% in the paper) re-evaluating archive elites and keeps a few candidates per cell. That
   is cheap to add.
4. **RL (DreamerV3, MuZero/EfficientZero, PPO) is not realistic now.** The data budgets are fine
   on paper, but the game would have to stop for a decision every few hundred ticks, which loses the
   3 to 5 s game. The action space (type x X x Y) is also huge, and the rewards come late.
   Revisit only if the policy can run inside the agent DLL.
5. **Population is the lagging half. Look at the search before the search space.** The archive keeps one plan
   per cell ranked by the combined score. A plan with more people but less gold loses its cell and its
   lineage. A small (gold, people) Pareto front per cell is a mechanics-neutral fix.

## 1. Library verdicts

Costs assume the current setup: real windows driven from WSL Python, about 130 to 150 games a
minute, a variable-length structured genome, slight noise, and the standard-library-only learner.

| Area | Library | What it gives | Cost to adopt here | Verdict |
|---|---|---|---|---|
| QD | **pyribs** (0.12.2, Nov 2026) | Archives (Grid, CVT, Sliding, Proximity, Density), CMA-ME/MAE emitters, novelty search with local competition, plotting, `result_archive` | Solutions must be numeric arrays (`solution_dim`, `solution_dtype`). Our lane genome needs an index-into-a-side-table workaround and a custom emitter, so only the archive bookkeeping is reused. CMA emitters need continuous genomes. | **No** (copy ideas: CMA-MAE soft threshold, result archive, NSLC) |
| QD | **QDax** (0.5.0, May 2025) | JAX QD and neuroevolution, massively parallel on GPU, includes uncertain-QD methods | Needs a JAX-traceable simulator. Ours is a Windows game, so all its speed is lost. | **No** |
| Black-box | **cmaes** / pycma (CatCMAwM for mixed integer/categorical) | Strong optimiser for fixed-length numeric vectors | Only fits a fixed-length numeric part (e.g. tax/rations schedule at N fixed ticks, or step timing offsets). Not the plan structure. | **Later**, only if a fixed numeric sub-genome appears |
| Black-box | **Nevergrad** | Many optimisers behind ask/tell, discrete one-plus-one, portfolios | No variable-length parametrisation found. Would need to flatten the plan. | **No** |
| Black-box | **Optuna** (4.x) | Ask/tell TPE/GP samplers, constant liar for parallel trials, dashboard | Good for tuning the search's own knobs (op mix, crossover rate, parent-selection split), but each trial is a whole run. | **Later**, for meta-tuning short runs only |
| Black-box | **EvoTorch** | Torch-based GA/ES, Ray-distributed | Torch, vector genomes, Ray. Nothing for our setting. | **No** |
| Black-box | **pymoo** | NSGA-II/III, many operators, custom variable types possible | A Pareto archive per cell is about 30 lines of our own code. The library adds dependencies but little capability. | **No** |
| RL env API | **Gymnasium** (1.3, Apr 2026) | Standard `reset/step` interface | Cheap to write a wrapper. The problem is the env, not the API: each `step` is a WSL to Windows round trip. | **Later** (only with a closed-loop policy) |
| RL env API | **PettingZoo** | Multi-agent API | Single-agent economy | **No** |
| RL algos | **Stable-Baselines3** (2.9, Jun 2026) | Reliable PPO/DQN/SAC, MaskablePPO in sb3-contrib (useful for illegal builds) | Needs closed-loop stepping and an action space design. Wall-clock per step would dominate. | **Later, conditional** |
| RL algos | **CleanRL** | Single-file readable implementations | Same as SB3. Easier to modify. | **Later, conditional** (prefer over SB3 for hacking) |
| RL algos | **RLlib** (Ray) | Scalable RL | Heavy. Ray on Windows is still beta, and a Linux head with Windows workers is unsupported. | **No** |
| RL algos | **Sample Factory** (2.1.1) | 100k FPS asynchronous PPO | Built for fast simulators. Pointless at 2 games a second. | **No** |
| Parallel | **Ray** | Distributed tasks/actors | Windows support beta. The windows are already pooled by `evaluator.Pool` with threads. | **No** |
| Parallel | **Dask** | Task graphs, dataframes | Nothing to gain | **No** |
| Parallel | `concurrent.futures` / multiprocessing | What you already use | None | **Keep** |
| Tracking | **TensorBoard** | Scalars and histograms in a local web UI | `pip install tensorboard` plus a writer. The wall CSV already covers much of it. | **Later** (if you want per-op and per-cell curves across runs) |
| Tracking | **Weights & Biases** | Hosted dashboards, run comparison | Account, network, sends data off-machine | **No** (privacy and effort for a solo hobby run) |
| Tracking | **MLflow** (3.x, Jun 2025) | Run registry, params, artifacts | Now oriented to GenAI. Server or file store. | **No** |
| Tracking | **Aim** | Self-hosted tracker | Development builds through mid-2025. Status beyond that not verified. | **No** |
| Surrogate | **scikit-learn** (HistGradientBoosting, Ridge) or **LightGBM** | Fast tabular regressors and rankers on CPU | One dependency (numpy is already in `requirements.txt`). Training on 16k rows takes seconds and is light on CPU. | **Yes** (when you reach roadmap step 3). Stdlib ridge regression is a fine first cut. |
| RTS | **BOSS** (Churchill and Buro, C++) | StarCraft build-order simulator plus DFBB search | StarCraft-only. The idea (search over a fast abstract economy simulator) is the transferable part. | **No** (idea only, see section 2.5) |

Notes on the table:

* pyribs' GridArchive accepts `solution_dim` as an int or tuple and `solution_dtype` as any NumPy dtype
  ([docs](https://docs.pyribs.org/en/stable/api/ribs.archives.GridArchive.html)). The docs do not say
  object dtypes are supported, and the project describes itself as aimed at fixed-dimensional continuous
  domains ([PyPI](https://pypi.org/project/ribs/)). Not verified either way.
* Optuna's `constant_liar` option in TPESampler is the feature that makes it usable with 11 parallel
  windows ([ask-and-tell docs](https://optuna.readthedocs.io/en/stable/tutorial/20_recipes/009_ask_and_tell.html)).

## 2. Methods

### 2.1 Noise: re-evaluation and deeper cells (do first)

* **What the literature says.** Noisy evaluations overestimate fitness, so MAP-Elites keeps "lucky"
  elites and breeds from them ([Justesen, Risi, Mouret 2019](https://core.ac.uk/download/289098926.pdf);
  [Flageat and Cully, Uncertain QD, 2023](https://arxiv.org/abs/2302.00463)). Remedies:
  * *Adaptive sampling* (Justesen et al.): more samples for solutions that challenge an elite.
    It is sequential and slow.
  * *Deep-Grid* ([Flageat and Cully 2020](https://arxiv.org/abs/2006.14253),
    [code](https://github.com/adaptive-intelligent-robotics/Deep-Grid_MAP-Elites)): each cell holds a
    small population of similar solutions, so performance is estimated from neighbours rather than one run.
  * *Archive-sampling*: re-evaluate the whole archive. Too expensive once the archive is large.
  * *Extract-ME* ([Flageat and Huber 2025](https://arxiv.org/html/2502.06585v1)): a fixed share of each
    batch (25% in the paper) goes to re-evaluating elites. Picks are weighted towards the top of each
    cell, cells are 8 deep, every result is kept per solution, and only the top layer is reported. It
    matched or beat every other method on their tasks, with no time overhead. The authors propose it as
    the default first try.
  * *Reproducibility* ([Grillotti et al. 2023](https://arxiv.org/abs/2304.03672)): re-optimise elites
    until they reproduce reliably.
* **What it means here.** The game is "almost deterministic". 8% of re-checked elites did not repeat
  (`runs/train/econ2/bad.json`: 33 of 414 checked). Your `verify()` is archive-sampling run once at
  startup. It treats any mismatch as a bad game and drops it, instead of averaging. Extract-ME adapted:
  * 10 to 25% of each batch re-plays existing elites, chosen by rank and by how few repeats they have.
  * Each entry stores its list of (gold, people) results. Its score is the mean, or a lower
    confidence bound such as the minimum of its plays.
  * Each cell keeps 3 to 4 candidates, so a demoted elite is replaced by the next one, not by nothing.
* **Measure.** Repeat rate of new champions (target: the reported best reproduces within a few
  percent). Gap between the logged score and the mean re-evaluated score of the top 20 elites (should
  shrink). Whether the best-score curve still climbs at 75 to 90% of the old new-child rate.

### 2.2 Surrogate pre-screening from the game log (largest expected gain)

* **What the literature says.** SAIL ([Gaier et al. 2018](https://arxiv.org/abs/1702.03713)), DSA-ME
  ([Zhang et al. 2022, Hearthstone decks](https://arxiv.org/abs/2112.03534)) and DSAGE
  ([Bhatt et al. 2022](https://arxiv.org/abs/2206.04199)) train a model online on evaluated solutions to
  predict outcome and descriptor. They run MAP-Elites largely inside the model and send only the most
  promising candidates to the real evaluator. DSA-ME is the closest match to our setting: discrete,
  structured solutions with outcomes measured by playing real games. They report large gains in sample
  efficiency. The general EA literature calls this *pre-selection*: generate k children, let the model
  pick which to evaluate ([Tang et al., classifier pre-selection](https://arxiv.org/abs/1708.01146);
  [Hanawa et al. 2025 on model management](https://arxiv.org/abs/2503.00844)). Regression vs
  classification is debated. A ranker is enough.
* **What it means here.** You have 16.5k labelled games, each with plan, trace and the town every
  2,400 ticks. Features need no strategy, only the plan as the game sees it:
  * count of each building type
  * first-run tick of each type (from the parent's trace, shifted by the child's edits)
  * tax and rations settings over time
  * number of steps that waited or failed
  * the parent's measured outcome, and which op made the child

  Targets: log(gold), people, peak people, goods count (predicting the cell lets you favour new cells).
  Loop: make 10 to 20 children per free window, score them with the model, play the top 1 to 2 plus
  one random child. The random child keeps the model honest and keeps exploring. Retrain every few hundred games. Start
  with ridge regression on counts (stdlib or numpy). Move to gradient-boosted trees if the rank
  correlation is weak.
* **Measure.** Offline first, at zero game cost: train on games 0 to 12k, test on 12k to 16.5k. Report
  Spearman rank correlation of predicted vs real score and people. Report precision@k: "of the
  model's top 10% of children, how many beat their parent". Online: champions and new cells per 1,000
  games, against an A/B run without the screen (alternate windows or alternate hours). Expected gain if
  the rank correlation is above about 0.4: a few times more improvements per game. This is not verified for
  this game. The offline test is what decides.

### 2.3 Cheaper games: multi-fidelity and curriculum over game length

* **What the literature says.** Successive halving, Hyperband and racing evaluate many candidates
  cheaply and promote the good ones to full cost. DEHB combines this with evolution
  ([overview, arXiv 2402.13641](https://arxiv.org/html/2402.13641v1)). Echevarrieta, Arza and Pérez
  choose the cheapest partial evaluation that still ranks solutions correctly. They warn that it fails
  when the objective is non-monotone over time, which is exactly the case for "build costs gold
  before it pays" ([paper](https://arxiv.org/pdf/2309.13349v2.pdf)).
* **What it means here.** Each game is already a full 24,000 ticks. A child whose town at tick
  12,000 is clearly worse than its parent's at tick 12,000 (people, housing, food) could be stopped there,
  if your agent can stop a game early without upsetting the next game (`Window.wash` suggests cut-short
  games cause trouble, so check that first). Check offline with the log: the rank correlation between each
  checkpoint (2,400 to 21,600) and the end score among siblings. Use it only from the tick where it is
  high. Expect a gain of up to about 1.5x games per minute, not more. Compare gold relative to the parent
  rather than absolute gold, because early gold is non-monotone.
* **Curriculum over game length** (optimise a 12k-tick game, then extend): this would favour plans that do
  well early, which is the "build nothing" trap the docstring already describes. Do not use it for
  the score. Use checkpoint data for screening only.

### 2.4 Go-Explore from saved states

* **What the literature says.** Go-Explore archives states, returns to promising ones, explores from them
  and records new ones. Restoring simulator state is the cheap way to return
  ([Ecoffet et al., Nature 2021](https://www.nature.com/articles/s41586-020-03157-9)). Intelligent
  Go-Explore (ICLR 2025) uses foundation models to judge interestingness
  ([arXiv 2405.15143](https://arxiv.org/abs/2405.15143)).
* **What it means here.** Your MAP-Elites over open-loop plans is already Go-Explore with
  "return = replay the prefix". The saved-state version would let a child skip replaying the part of the
  plan it shares with its parent. Most mutations touch the middle or end of a lane, so a child could start
  from the parent's state at its first divergent tick. That could save about half of each game's time on
  average (not measured). But loads are crash-prone, and loaded states can differ slightly from replayed
  ones, which adds noise. **Later**: worth it only once loads are reliable. Before that, measure from the log
  the distribution of "first tick where child and parent diverge" to see what the saving would be.

### 2.5 Build-order work from StarCraft

* BOSS ([Churchill and Buro, AIIDE 2011](https://ojs.aaai.org/index.php/AIIDE/article/view/12435);
  [2019 continuous version](https://www.cs.mun.ca/~dchurchill/publications/pdf/cog19_buildorder.pdf);
  [Stanley and Churchill 2024 search ordering](https://www.cs.mun.ca/~dchurchill/publications/pdf/necec24searchorder.pdf))
  uses depth-first branch and bound over a *fast abstract simulator* of the economy, with
  macro-actions and pruning. Evolutionary build orders use NSGA-II over build lists scored by
  an event-driven simulator (Köstler and Gmeiner, KI 2013), and
  COEP evolves build orders continually during play
  ([Justesen and Risi, GECCO 2017](https://njustesen.github.io/njustesen/publications/justesen2017continual.pdf)).
  No 2023 to 2026 QD-for-build-order paper turned up in the search.
* **Lesson for us.** Every strong result came from a cheap economy model, not from the real game. You
  already have measured mechanics (`atlas/mechanics`, `atlas/economy.json`, `mech/`). A coarse SHC economy
  model built only from measured rates, with the real game as the referee, would let the search screen
  millions of plans. It is mechanics, not strategy, so it fits the rule. It is the most expensive item here. The
  surrogate in 2.2 is the cheap, learned version of the same idea. Do 2.2 first, and build a model
  only if the surrogate stalls because of something structural (e.g. a production-chain timing model).

### 2.6 Closed-loop policies vs open-loop plans

* Open-loop plans are fine when the game is nearly deterministic, which it is. Lanes with `wait` steps are
  already partly closed-loop. The noise (8% non-repeating elites) is the argument for some
  feedback: a plan whose step timing depends on readouts is more robust than one tied to exact ticks.
* A mechanics-only extension: a lane step guarded by a readout condition the game shows (people below N,
  a good below M, popularity factor below 0). The search picks the condition and threshold, as it now picks
  build sites. This is learned, not hand-written. Measure: mean and spread of re-played scores of
  champions with vs without guards.

### 2.7 Sample-efficient RL: is it realistic at about 150 games a minute?

* DreamerV3 (Nature, April 2025) used about 100M environment steps for Minecraft diamonds and is
  general-purpose ([arXiv 2301.04104](https://arxiv.org/abs/2301.04104),
  [Nature](https://ideas.repec.org/a/nat/nature/v640y2025i8059d10.1038_s41586-025-08744-2.html)).
  EfficientZero V2 reports beating DreamerV3 on 50 of 66 tasks with 50k to 200k interactions
  ([arXiv 2403.00564](https://arxiv.org/abs/2403.00564)), but on Atari-scale action spaces.
* Arithmetic: at 150 games a minute and a decision every 100 ticks, that is 240 decisions a game, about 36k
  steps a minute. That sounds like plenty, but it assumes decisions do not slow the game. Today each
  game is fast because the whole plan sits in the agent's queue. Stepping a policy across the WSL to
  Windows boundary every 100 ticks would cut games per minute many times over (not measured).
  Also: (a) the action space (building type x tile) needs masking and a factored design; (b) rewards come
  thousands of ticks after the build; (c) a policy network is a black box that is hard to check
  against the "no strategy" rule only in the sense that it is learned. It does fit the rule.
* **Verdict: not now.** Reconsider if the agent DLL could run a small policy in-process or batch decisions,
  and if the QD search stalls with a working surrogate. Even then, the realistic first step is
  behaviour cloning or offline RL on your own logged games, not DreamerV3 from scratch.

## 3. Roadmap (ordered by expected gain per effort)

All steps use only game mechanics and readouts. None adds a human strategy, order or number.

| # | Step | Effort | What to measure to know it worked |
|---|---|---|---|
| 1 | **Offline study of the 16.5k-game log** (no games played): (a) score repeatability from the 381 verified elites; (b) rank correlation of each checkpoint with the final score among siblings; (c) per-op rate of improving the parent or making a new cell, and the people achieved; (d) first divergent tick, child vs parent | 1 to 2 days, CPU light | Numbers that decide steps 2 to 5. Go on to step 3 only if a simple model ranks held-out games well (Spearman > ~0.4). Step 4 needs checkpoint correlation > ~0.8 at some tick. |
| 2 | **Noise-aware archive** (Extract-ME style): 10 to 25% of each batch replays elites, entries keep all results, score = mean or minimum, 3 to 4 candidates per cell | 1 day | Champion repeat rate; logged vs re-played gap for the top 20; best-score curve per 1,000 games stays at least level |
| 3 | **Surrogate pre-screen**: model trained on the log ranks 10 to 20 candidate children per free window; play the top 1 to 2 plus 1 random; retrain every ~500 games | 2 to 4 days | Online precision@k; champions and new cells per 1,000 games vs an unscreened control running at the same time; people at the best gold level |
| 4 | **Pareto (gold, people) front per cell** instead of the single product score for keeping candidates; the final champion still chosen by the referee score | half a day | Peak and final people of the frontier over time. Does the population half of the score rise without gold collapsing? |
| 5 | **Early stop on checkpoints** (only if step 1 shows a reliable tick and the agent can stop cleanly) | 1 to 2 days | Games per minute up, with no drop in improvements per hour |
| 6 | **Later**: guarded (readout-conditioned) lane steps; save-state starts once loads are stable; a coarse measured-mechanics economy model if the surrogate stalls | weeks | Champion robustness (spread over re-plays); wall-clock per improvement |

## 4. What could not be verified

* Whether pyribs accepts object-dtype (non-numeric) solutions. The docs neither confirm nor rule it out.
* Exact current versions of QDax (last seen 0.5.0, May 2025), EvoTorch, pymoo, Sample Factory (2.1.1,
  date unknown), CleanRL activity after mid-2025, and Aim's maintenance status after mid-2025.
* Uncertain-QD method rankings come from the Extract-QD paper and abstracts. I did not read the full
  Flageat and Cully 2023 results tables.
* The cost of per-step RL control in this game, the saving from save-state starts, and the surrogate's
  accuracy are estimates. Step 1 of the roadmap measures all three from the existing log.
* No 2023 to 2026 paper applying QD to RTS build orders was found. The StarCraft build-order work cited is
  2011 to 2024 and relies on fast simulators.
