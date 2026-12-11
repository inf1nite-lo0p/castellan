# Architecture

![Architecture](images/architecture.svg)

The project has to cross two boundaries: into a 2002 game that has no API, and between Windows,
where the game runs, and Linux, where the training stack is comfortable. Each part exists to
make one of those crossings boring.

## The parts

### Bridge (`bridge/`)

A 32-bit DLL (`shc-agent`) injected into the game process, a command-line client (`shc`), and a
shared crate (`shc-core`) with the address table and the wire protocol.

- **Reading.** The game always loads at the same address, so a memory address found once is
  valid for every run of the same build. The agent checks the build's fingerprint first.
- **Acting.** Every player action in the game is a numbered command with up to six parameters
  on a queue. The interface, the computer players and multiplayer all use it. The agent queues
  the same commands, so cost, territory and placement rules are the game's own.
- **Talking.** A named pipe per game, one JSON line in, one JSON line out.
- **Threading.** Commands that change the game run on the game's own thread, inside its message
  loop, so the game never sees its state change under it.
- **Plans and determinism.** `at TICK ACTION` runs an action on an exact tick. With a fixed
  seed, the same plan gives the same game at any speed. That one property is what replays,
  benchmarks, exams and practice games are all built on.
- **Policy mode.** The agent can hold a network's weights and play a whole game itself: every N
  ticks it builds the inputs, works out which moves are legal now, draws one, and writes the
  decision to a record file. Running the network inside the game is what lets a ten-minute game
  take a few seconds: there is no round trip to Python per decision.

### Game manager (`tools/shcman.py`)

A small Windows program that owns the game windows. It starts them, pins each to a CPU core at
below-normal priority, loads the bridge, and relays commands. It takes requests as files in a
queue folder, which needs no network and keeps working when WSL's Windows interop does not. The
trainer's client is `trainer/shcbot/man.py`; the console's is `console/src/man.rs`.

### Trainer (`trainer/`)

Python. A round is: write the network's weights, play 128 games across the windows, read every
game's record, update the network, repeat. See [training.md](training.md).

### Console (`console/`)

A Rust desktop app that reads the run data and talks to the manager. It never trains anything;
it is how a person sees what happened. See [console.md](console.md).

## One training game, end to end

1. The trainer writes `weights.bin` and asks the manager to tell a window's agent: load these
   weights, use this seed, play to tick 24,000 in policy mode.
2. The agent restarts the skirmish and lets the game run at full speed. Every 50 ticks it
   decides. Each decision is appended to a record file.
3. At the end the agent reads the town's gold, goods and people.
4. The trainer reads the record file and the result, and appends one line to the run's
   `games.jsonl`: the seed, the actions on their ticks, the score. That line is enough to replay
   the game exactly, in the console or anywhere else.

## Where things are kept

| What | Where | In git |
|---|---|---|
| Code | this repository | yes |
| This PC's settings | `local.env` at the repository root | no |
| Run data | the data folder (`SHC_DATA`), see [data-layout.md](data-layout.md) | no |
| Replay files saved by hand | `replays/` | no |
| Measured game rules | `trainer/atlas/mechanics/` | yes |

## Design choices worth knowing

- **The real game, not a simulator.** Writing a faithful simulator of this game's economy would
  be a project of its own, and every difference would be something the agent could learn to
  exploit. Running the real game costs CPU but is never wrong about the rules.
- **The game's own command queue, not memory writes.** Writing gold or buildings into memory
  would be easier and would let a script do things a player cannot.
- **Files, not sockets,** between WSL and Windows. Slower by milliseconds, and it never breaks.
- **No dependencies in the bridge.** The DLL lives inside someone else's process; everything it
  uses is declared by hand in `shc-core`.
