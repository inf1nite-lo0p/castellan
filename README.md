# Castellan

A reinforcement-learning agent that learns to run a castle economy in **Stronghold Crusader 1.1**,
and the tools that make that possible: a programmatic bridge into the game, a trainer, and a
desktop console for watching what it learns.

The agent is given the game's mechanics and nothing else. No build order, no "granary first", no
hints. From a random start it found woodcutters by the trees, apple farms, iron to sell, extra
rations paid for by taxes, and after about 47,000 ten-minute games its best game beat the human
game it is measured against.

![Score per training round](docs/images/econ8-learning-curve.svg)

> A castellan is the officer who keeps a castle for its lord. This one is learning the job.

## Results

One task: ten game minutes (the no-rush period) on one skirmish map, economy only. The score is
`sqrt(wealth / 13,017 x people / 300) x 100`, where wealth is gold plus the goods in store at the
game's own selling prices. A good human game scores **106.2**.

| Run | Method | Games | Result |
|---|---|---|---|
| econ2 | Evolutionary search over fixed plans | 59,587 | best plan 52 (on the older gold-and-people score, human = 100) |
| econ5 | PPO, one small network | 53,147 | average 53, best 60 (same older score) |
| **econ8** | PPO, richer inputs and moves, fresh start | 47,457 | **average about 100, best game 109.2** (human = 106.2) |

The runs before econ8 used a different score, so their numbers are not comparable with econ8's.
[docs/history.md](docs/history.md) tells what each run changed and why.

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

![One training round](docs/images/training-loop.svg)

### What the agent sees and does

- **Inputs (1,004 numbers):** gold, people, popularity and its causes, stocks, what each kind of
  building is doing (staffed, asleep, delivering, walking), free ground near a set of landmarks,
  what lies under a building site, market prices, time left.
- **Moves (768, illegal ones hidden):** build a type of building near a landmark, delete, put a
  kind of building to sleep, set tax or rations, buy or sell a good, choose what a workshop
  makes, change how tightly buildings are packed, or do nothing.
- **Network:** one hidden layer of 256 units, and a second network of the same size that
  predicts the final score.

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
| `legacy/` | Where the project started: a bot that played with the mouse and read the screen |

Run data (every game, the networks) is not in the repository. It lives in a data folder named in
`local.env`; [docs/data-layout.md](docs/data-layout.md) describes it.

## Documentation

- [Getting started](docs/getting-started.md)
- [Architecture](docs/architecture.md)
- [The bridge: commands and how it works](docs/bridge.md)
- [Training: the method, the inputs, the safeguards](docs/training.md)
- [The console and the plan editor](docs/console.md)
- [History: econ1 to econ8](docs/history.md)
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

This project is not affiliated with or endorsed by Firefly Studios. Stronghold Crusader is their
game; you need your own copy.
