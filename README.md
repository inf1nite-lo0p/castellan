# Castellan

[![CI](https://github.com/inf1nite-lo0p/castellan/actions/workflows/ci.yml/badge.svg)](https://github.com/inf1nite-lo0p/castellan/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**A neural network that taught itself to run a medieval town, inside a real copy of a 2002
strategy game that has no API.**

![The same view of its town at minutes 2, 5 and 10 of its best game](docs/images/game/growth.jpg)

Castellan is a reinforcement-learning agent for the economy of **Stronghold Crusader 1.1**,
with everything it took to make that possible: a bridge that reads and commands the game from
inside its process, a trainer, and a desktop console for watching what it learns.

The agent is given the game's mechanics and nothing else. No build order, no hints, no human
games to copy. It starts by pressing buttons at random. About 48,000 ten-minute games later,
its best town is richer and bigger than the human game it is measured against.

> A castellan is the officer who keeps a castle for its lord. This one is learning the job.

**[What it found](#what-it-worked-out-by-itself)** ·
**[Learning curve](#the-learning-curve)** ·
**[Results](#results)** ·
**[How it works](#how-it-works)** ·
**[The method](#the-method-in-one-screen)** ·
**[Run it yourself](#getting-started)** ·
**[Papers](docs/references.md)**

## What it worked out by itself

| | |
|---|---|
| ![The finished town](docs/images/game/town.jpg) | ![Hovels on the plateau](docs/images/game/plateau.jpg) |
| **Jobs hold people.** Dozens of mills with no wheat to grind: each is a cheap workplace, and the game sends peasants only while there is work. | **Housing goes where nothing else can.** A plateau no worker can reach, filled with hovels, leaving the flat land for buildings that need a road. |

**The tax trick.** Look at the top number in the scribe's book in the three frames at the top
of this page: popularity 97, then 99, then **0**. That 0 is not a town in ruins. In this game
nobody leaves until popularity falls below 50, so a town at 100 is sitting on a reserve. It
keeps taxes low for eight minutes so the town fills as fast as the game allows, then switches
to the top tax and spends the reserve: two thirds of its gold arrives in the last two minutes,
and it still ends with more people than before. Many human players never find this. It did not
either for 230 rounds; then, within thirty rounds, it was in nearly every game.

### From pressing buttons to a town

![Four games from four stages of training](docs/images/game/stages.jpg)

The same spot at the end of four games. Round 1: shrines, gardens and a dancing bear, four
people. Round 15: it has found the delete button and removes its own stockpile. Round 106: wood,
food, housing. Round 346: the town above.

![Woodcutters in round 1 and round 346](docs/images/game/woodcutters.jpg)

*Nobody told it that woodcutters belong next to trees. Round 1: two huts on bare sand, 41 tiles
from the nearest tree. Round 346: a row of huts against the palm grove in the first minute.*

![Four habits through the run](docs/images/econ8-habits.svg)

*Four habits, measured over every game of the run: it stops deleting its own buildings, starts
buying wood at once, moves its huts toward the trees (still improving), and, late, finds the
tax trick.*

- It mines iron and sells it, plants apple orchards, and buys 500 wood ten seconds into the game.
- One habit looked like a plain mistake to the people watching. Tested with paired replays, it
  turned out to be right.

All of it, with pictures and the tests behind each claim: **[docs/findings.md](docs/findings.md)**.

## The learning curve

![Score of every game of three runs, from the console](docs/images/console/score.png)

Three attempts, 160,000 games. Pink is a search over fixed plans with no network at all; it
flattens near 52. Yellow is the first network; it collapses several times (the deep dips), is
steadied, and flattens near 60. Teal is the current run, started from nothing with a harder
score, and it is the only one to cross the human game. The older two runs count gold and people
only, so their numbers are not on the same scale as the teal run's; each is drawn against the
same human game on its own scale (the two horizontal lines).

## Results

One task: ten game minutes (the no-rush period) on one skirmish map, economy only. With $W$ the
wealth (gold plus goods in store at the game's own selling prices) and $P$ the people at the end:

```math
\text{score} \;=\; 100\,\sqrt{\frac{W}{13{,}017}\cdot\frac{P}{300}}
```

A geometric mean, so neither a rich empty town nor a crowded poor one scores well. A good human
game scores **106.2**.

| Run | Method | Games | Result |
|---|---|---|---|
| econ2 | Evolutionary search over fixed plans[^mapelites] | 59,587 | best plan 52 (on the older gold-and-people score, human = 100) |
| econ5 | PPO, one small network | 53,147 | average 53, best 60 (same older score) |
| **econ8** | PPO[^ppo], richer inputs and moves, fresh start | 48,303 | **exam average 99.5, best game 109.2** (human = 106.2) |

The runs before econ8 used a different score, so their numbers are not comparable with econ8's.
The exam average is the mean of 64 games on fixed seeds; the best game is the best of all games
played. This is one run on one map; [docs/history.md](docs/history.md) tells what each run changed and
why, including the ones that failed.

## How it works

![Architecture](docs/images/architecture.svg)

**The bridge** (`bridge/`, Rust) is a 32-bit DLL loaded into the game. It reads the town from
the game's memory and acts by queueing the same numbered commands the game's own interface
queues, so the game's rules always apply. It can run a plan ("at tick 1,200 build a hovel
here") exactly, and it can run a neural network inside the game, one decision every 50 ticks.
Games are deterministic: the same seed and the same actions give the same game, at any speed.

**The trainer** (`trainer/`, Python and PyTorch) plays rounds of games in up to nine game
windows at once, at many times normal speed, then learns from them with PPO.

**The console** (`console/`, Rust and egui) shows the training charts, lists every game ever
played and replays any of them in a real game window, tells a game in words, and has a plan
editor for stepping through a game and changing it by hand.

![Eight games training at once, seen from the console](docs/images/console/cameras.png)

*Eight real copies of the game training at once, each many times faster than normal play, as
the console's Cameras tab shows them.*

| | |
|---|---|
| ![Training charts](docs/images/console/training.png) | ![Every game, replayable](docs/images/console/replays.png) |
| Training: score, people and gold of every game, against the human game and an earlier run | Replays: every game ever played, told move by move and playable in the real game |

![One training round](docs/images/training-loop.svg)

### What the agent sees and does

- **Inputs (1,004 numbers):** gold, people, popularity and its causes, stocks, what each kind of
  building is doing (staffed, asleep, delivering, walking), free ground near a set of landmarks,
  what lies under a building site, market prices, time left.
- **Moves (768):** build a type of building near a landmark, delete, put a kind of building to
  sleep, set tax or rations, buy or sell a good, choose what a workshop makes, change how
  tightly buildings are packed, or do nothing. Moves the game would refuse are hidden before
  each choice[^mask].
- **Networks:** two hidden layers of 256 units, and a second network of the same size that
  predicts the final score.

### The method in one screen

The reward at each decision is the change in score since the last one, so the rewards of a game
add up to its final score[^shaping]. Credit is assigned with generalised advantage
estimates[^gae], and the policy is improved with PPO's clipped objective[^ppo]:

```math
L(\theta) = \mathbb{E}\left[\min\big(\rho\,\hat A,\ \mathrm{clip}(\rho,\,0.8,\,1.2)\,\hat A\big)\right] + 0.007\,\mathbb{E}\big[\mathcal{H}(\pi_\theta)\big],
\qquad \rho = \frac{\pi_\theta(a \mid o)}{\pi_{\text{old}}(a \mid o)}
```

Early runs collapsed (an average of 28 fell to 6 in four rounds). What fixed it was a hard
trust region[^trpo] checked after every single gradient step, in both directions:

```math
\max\Big\{\mathrm{KL}\big(\pi_{\text{old}} \,\|\, \pi_\theta\big),\ \mathrm{KL}\big(\pi_\theta \,\|\, \pi_{\text{old}}\big)\Big\} \;\le\; 0.01
```

Three things keep it exploring without telling it what to try:

| | |
|---|---|
| **Moods**[^noise] | In a quarter of its games, a random lean toward some kinds of move and away from others, held for the whole game. One random move never adds up to a different way of playing; a lean held for ten minutes does. |
| **Practice games**[^goexplore] | Thirteen games a round replay one of its own games exactly up to a random decision, force a different legal move there, and let it play on. It learns only from what it does afterwards. |
| **Curiosity**[^rnd] | A small bonus for towns it has rarely seen. |

Progress is judged by an **exam**: 64 games on fixed seeds every fourth round[^crn]. The full
derivation, every setting, and what was tried and dropped: [docs/training.md](docs/training.md).
Every paper, with what was changed from it: [docs/references.md](docs/references.md).

### The rule: mechanics, no strategy

Everything the agent is given must be something the game itself tells a player or enforces. It
may be told that a farm needs fertile ground, because the game refuses the placement otherwise.
It may not be told that farms are a good idea. When a change is proposed, this is the test it
has to pass. [docs/training.md](docs/training.md) has the details, and the methods tried along
the way.

## Getting started

You need Windows with WSL, your own copy of Stronghold Crusader 1.1, Rust, and Python.

```sh
# In WSL, in the repository:
tools/setup.sh --game "C:\path\to\Stronghold Crusader"   # writes local.env, then checks everything
tools/setup.sh --install-map                              # copies the map into the game
tools/build-agent.sh                                      # builds the bridge
```

```bat
rem On Windows: the game manager. Leave its window open.
tools\shcman-loop.cmd
```

```sh
tools/windows.sh open 2                # two game windows, each with the bridge loaded
cd trainer
python3 -m shcbot.man 'agent PID state'                                  # talk to a game
python3 -m shctrain.rl play my-run --pids $(../tools/windows.sh pids)    # train
```

`tools/setup.sh --check` tells you at any time what is missing and how to get it.
[docs/getting-started.md](docs/getting-started.md) walks through all of it, including the
console and replaying a game.

## Layout

| Folder | What is in it |
|---|---|
| `bridge/` | The bridge: `shc-agent` (the DLL in the game), `shc` (the command-line client), `shc-core` (addresses, protocol) |
| `trainer/` | `shctrain` (the learning run, the older plan search, the action space), `shcbot` (the client for the game manager), `mech/` and `atlas/mechanics/` (measurements of the game's rules), tests |
| `console/` | The desktop app and the plan editor |
| `tools/` | Setup, the game manager, build and deploy scripts |
| `docs/` | How each part works, the training method, the history |
| `maps/` | The community map every game is played on, with its credit note |
| `legacy/` | Where the project started: a bot that played with the mouse and read the screen |

Run data (every game, the networks) is not in the repository. It lives in a data folder named in
`local.env`; [docs/data-layout.md](docs/data-layout.md) describes it.

## Documentation

- [Getting started](docs/getting-started.md)
- [Architecture](docs/architecture.md)
- [The bridge: commands and how it works](docs/bridge.md)
- [Training: the method, the inputs, the safeguards](docs/training.md)
- [The console and the plan editor](docs/console.md)
- [What it found on its own](docs/findings.md)
- [History: econ1 to econ8](docs/history.md)
- [References](docs/references.md)
- [Game mechanics, measured](trainer/atlas/mechanics/)
- [For coding agents: AGENTS.md](AGENTS.md)

## Scope and limits

- **Offline only.** The bridge refuses to act in a multiplayer game, and this is not to be
  changed.
- **One map, one task.** Economy during the ten-minute no-rush period on one skirmish map. No
  combat yet.
- **One game build.** Addresses are for Stronghold Crusader 1.1 and are checked against the
  build's fingerprint before use.
- **It needs the real game.** There is no simulator: every training game is a real game
  process. Training speed is limited by CPU cores, one game window a core.

## Citing

If you use this in your own work, [CITATION.cff](CITATION.cff) has the details; GitHub's "Cite
this repository" button reads it.

## License

[MIT](LICENSE). The code, documentation and data formats here are free to use, change and build
on.

Stronghold Crusader is the work of Firefly Studios. This project is not affiliated with or
endorsed by them, contains none of the game's files, and needs your own copy of the game to run.
The map in [`maps/`](maps/) is a community map by another author and is not covered by the MIT
licence; see the note there.
The screenshots in this repository show the game and are included to illustrate the research.

[^ppo]: J. Schulman, F. Wolski, P. Dhariwal, A. Radford, O. Klimov. *Proximal Policy Optimization Algorithms.* 2017. [arXiv:1707.06347](https://arxiv.org/abs/1707.06347) ([pdf](https://arxiv.org/pdf/1707.06347))
[^trpo]: J. Schulman, S. Levine, P. Moritz, M. Jordan, P. Abbeel. *Trust Region Policy Optimization.* ICML 2015. [arXiv:1502.05477](https://arxiv.org/abs/1502.05477) ([pdf](https://arxiv.org/pdf/1502.05477)). Enforced here by undoing a step that crosses the limit and retrying at half the learning rate.
[^gae]: J. Schulman, P. Moritz, S. Levine, M. Jordan, P. Abbeel. *High-Dimensional Continuous Control Using Generalized Advantage Estimation.* ICLR 2016. [arXiv:1506.02438](https://arxiv.org/abs/1506.02438) ([pdf](https://arxiv.org/pdf/1506.02438))
[^shaping]: A. Y. Ng, D. Harada, S. Russell. *Policy Invariance Under Reward Transformations.* ICML 1999. ([pdf](https://people.eecs.berkeley.edu/~russell/papers/icml99-shaping.pdf))
[^mask]: S. Huang, S. Ontañón. *A Closer Look at Invalid Action Masking in Policy Gradient Algorithms.* FLAIRS 2022. [arXiv:2006.14171](https://arxiv.org/abs/2006.14171) ([pdf](https://arxiv.org/pdf/2006.14171))
[^noise]: After the argument for exploration held over a whole episode in M. Plappert et al. *Parameter Space Noise for Exploration.* ICLR 2018. [arXiv:1706.01905](https://arxiv.org/abs/1706.01905) ([pdf](https://arxiv.org/pdf/1706.01905)). Here the noise is on the logits of groups of moves.
[^goexplore]: After A. Ecoffet, J. Huizinga, J. Lehman, K. O. Stanley, J. Clune. *First return, then explore.* Nature 590, 2021. [arXiv:2004.12919](https://arxiv.org/abs/2004.12919) ([pdf](https://arxiv.org/pdf/2004.12919))
[^rnd]: Y. Burda, H. Edwards, A. Storkey, O. Klimov. *Exploration by Random Network Distillation.* ICLR 2019. [arXiv:1810.12894](https://arxiv.org/abs/1810.12894) ([pdf](https://arxiv.org/pdf/1810.12894))
[^crn]: Fixed seeds as common random numbers, after A. Y. Ng, M. Jordan. *PEGASUS.* UAI 2000. [arXiv:1301.3878](https://arxiv.org/abs/1301.3878) ([pdf](https://arxiv.org/pdf/1301.3878))
[^mapelites]: J.-B. Mouret, J. Clune. *Illuminating search spaces by mapping elites.* 2015. [arXiv:1504.04909](https://arxiv.org/abs/1504.04909) ([pdf](https://arxiv.org/pdf/1504.04909))
