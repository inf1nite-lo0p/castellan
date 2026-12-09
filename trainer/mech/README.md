# Measuring the game's mechanics

Goal: a bot will learn to play Stronghold Crusader 1.1's economy by search. It gets **no strategy**,
only **mechanics**: facts about how the game works (how fast workers walk, how long a building takes
to produce, what people eat, what taxes pay). This folder measures those facts in controlled games
and writes them to `atlas/mechanics/`. Facts must be exact where the game is exact (it is
deterministic), with the measurement that proves each one.

## The lab

The game runs on Windows with an in-game agent (shc-bridge); a manager (shcman) relays commands.
From WSL, in `/home/inf1nite-lo0p/inf1nite-lo0p/shc`:

```python
import sys; sys.path.insert(0, "/home/inf1nite-lo0p/inf1nite-lo0p/shc")
from mech.lab import Lab, save, TYPE_OF
lab = Lab(PID)                          # PID: the game window your task names. Use ONLY that window.
run = lab.game([(10, "build 51 112 264")], until=6000, every=20, units_every=500)
run.changes("wood")                     # [(tick, amount, change)]
run.at(3000)["units"]                   # [[id, owner, kind, x, y], ...]
lab.stop()                              # when you are completely done (leave the window open)
```

Read `mech/lab.py` first (it is short). `lab.game(...)` starts a fresh game (Aw-Lub, 3k deathmatch
start, fixed seed), runs your timed actions and snapshots flat out (6,000 ticks take ~2 s), and
returns everything. `lab.a("...")` sends one agent command to the running game; `lab.a("help")`
lists them all. Useful ones: `state`, `buildings`, `units`, `costs`, `prices`, `popularity`,
`types`, `check TYPE X Y` (can it be placed, and the game's reason if not), `afford TYPE`,
`peek TYPE ADDR` / `read ADDR N` (read game memory), `text GROUP N`.

Planned actions (`steps`): `build TYPE X Y`, `delete ID`, `tax N` (0-2 bribes, 3 none, 4-11 taxes),
`rations N` (0 none, 1 half, 2 normal, 3 extra, 4 double), `market buy|sell GOOD [N]`,
`sleep KIND on|off`, `pending PLAYER GOOD N` (set goods on their way in: a way to give yourself
more wood, gold, food...), `command ID PARAMS...`.

## Facts already known

- Time: 800 ticks = 1 game month; the game starts July 1181 at tick 0. At speed 50 about 40-43
  ticks run per second. The benchmark ends at tick 24,000 (a 10-minute no-rush).
- The map: Aw-Lub ("aw lub watchers"), 400x400 tiles. Player 1's keep is at about (197, 323),
  the first stockpile tiles at (204..207, 325..328) (kind 10), a store at (197, 331) (kind 55).
  The Sultan (player 2) is at about (381, 194); his AI is switched off by the lab.
- Building **types** (build menu numbers, for `build`/`check`) differ from **kinds** (in
  `buildings`/`costs`): see `TYPE_OF` / `KIND_OF_TYPE` in lab.py, `types` (all placeable types with
  sizes) and `costs` (all kinds with names). To learn an unknown type: build it and read the new
  record's kind from `buildings`.
- Goods count only once they are in a store (stockpile: materials; granary: food; armory: weapons).
  `state.stock` is what is in stores, `state.pending` what is owned but not yet in a store.
- Starting goods arrive from `pending`: every 4 ticks 1 wood (and stone...) and gold, and 1 bread
  into each granary that exists. So a game's first few hundred ticks have this inflow: wait it out
  or subtract it (run the same game without your building and compare).
- Units (`units`, `snapshot units`): kinds 1 peasant (idle at the campfire), 3 woodcutter, 4-36
  other workers, 55/57 lord-related, 62 unknown wanderers, 63/64 women/children (off by default).
  Unit records: base 0x177F5A8, stride 0x490, 2500 records; state +0x34C (2 alive), kind +0x34E,
  owner +0x340, x +0x384, y +0x386 (all 16-bit). Other fields are unknown: `read` them if useful.
- Buildings: record list via `buildings` (id, owner, kind, x, y, stamp).
- `state.popularity` has read 0 in these games; `popularity` (the command) gives the factors.
  Whoever measures population should find out what the real popularity value is and where.
- Older notes from a screen-reading bot (a different game mode, approximate, verify before
  trusting): `NIGHT_REPORT.md`, `atlas/economy.json`.
- From the human player: worker walking distance to the stockpile/granary decides real output;
  apple trees can only be picked when they carry fruit; multiplayer has no families from hovels.

## Rules

1. Use only the game window your task names: other windows belong to other people measuring at
   the same time. Do not open or close windows; never `kill`, never the manager's `build` command, never change files under `/mnt/c/Users/Mohammad/dev/shc-bridge`. If you need something
   the agent cannot do, say so in your report instead.
2. Only offline games through the lab. Never multiplayer.
3. Measure, do not guess. One change per experiment; compare against a control game. Use per-tick
   snapshots (`every=1`) over short windows when you need exact ticks. Where the game uses
   randomness (seeds), try 3 seeds and report the spread.
4. Prefer a **rule** (a formula with its constants) over a table of numbers: e.g. "a trip takes
   A + B x tiles walked ticks, delivers N goods". Say how well the rule predicts held-out
   measurements. If you cannot get a rule, give the table and say what it depends on.
5. If a game seems frozen: the window may be minimised (`from mech.lab import restore; restore(PID)`),
   or the game may have ended (a statistics screen): `lab.stop()` then start the game again. A game
   on Aw-Lub takes about 0.6 s per 1,000 ticks.
6. Keep scripts you write in `mech/` named `AREA_*.py` (rerunnable, with a docstring). No sleeps
   longer than needed; games are fast.

## What to deliver

- `atlas/mechanics/AREA.json`: the facts as data (rules with constants, tables, units stated).
- `atlas/mechanics/AREA.md`: the same for a reader: each fact, the experiment that shows it (script
  name), how sure you are (exact / measured within X / uncertain), and what is still unknown.
- Your final message: the main findings in a short list, what is uncertain, what you could not
  measure and why. Call `lab.stop()` when done.
