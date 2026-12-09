# shc-bridge

A programmatic API for **Stronghold Crusader 1.1**: read the game's state and command it
without the GUI. Scripts, bots and tools talk to the game the way Dota 2 bots talk to Dota:
`state`, `build`, `tax`, with answers as JSON instead of screenshots and clicks.

Offline only: the agent will refuse to act in a multiplayer game.

## How it works

```
 your script / bot ──►  shc (CLI)  ──named pipe──►  shc-agent.dll (inside the game)
                       JSON lines                    reads memory, calls game functions
```

* **shc-agent**: a 32-bit DLL loaded into the game. It serves `\\.\pipe\shc-bridge-PID`:
  one command per line in, one JSON line out.
* **shc**: the client. `shc inject` loads the agent; `shc <command>` sends one command;
  `shc -` streams commands from stdin.
* **shc-core**: shared code: build fingerprints, the protocol, Win32 bindings. No dependencies.

SHC 1.1 always loads at `0x400000` (its exe has no relocations), so an address found once is
valid on every run of the same build. The agent checks the build fingerprint before it uses one.

## Build

Needs Rust (stable) with the `i686-pc-windows-msvc` target and the MSVC build tools
("Desktop development with C++": MSVC x86/x64 tools plus a Windows SDK).

```
cargo build --release
```

Outputs `target/i686-pc-windows-msvc/release/{shc.exe, shc_agent.dll}`.

## Use

```
shc inject                      # game running; prints the agent's info
shc games                       # the running games: {"pid":24248,"agent":true}
shc --game 24248 state          # with several games running, pick one (or set SHC_GAME=24248)
shc inject --game all           # load the agent into every running game
shc state                       # your town: date, speed, tax, rations, people, popularity, gold, goods
shc state 2                     # another player (players are numbered 1..=8)
shc tax 4                       # 0-2 bribes, 3 none, 4-11 taxes
shc rations 3                   # 0 none, 1 half, 2 normal, 3 extra, 4 double
shc speed 90                    # 20..=90 like the game; up to 1000 for training (1000: 0.8 s a month)
shc build 95 215 330            # place a building (type, map x, y); replies once it is placed, or why not
shc buildings 1                 # building records: id, owner, kind, x, y
shc check 54 230 345            # would the game allow a hovel there? if not, the game's own reason
shc afford 54                   # can you pay for it now? (goods in stores only)
shc types                       # every placeable building type and its size
shc setup                       # the skirmish settings: map, each player's lord and team
shc setup map Aw-Lub-1x1-By_Ahilles   # any map in the maps folder (shc maps lists them)
shc setup lord 2 sultan         # player 2's AI lord, by name or number (Rat 1 ... Abbot 16); adds player 2 if absent
shc setup lord 2 remove         # take player 2 out of the game (`none` keeps them, with no AI)
shc setup position 1 0          # where player 1 starts: one of the map's start positions 0..7 (swaps with whoever is there)
shc popularity                  # the scribe's popularity factors: food, tax, crowding, fear, religion, ale (+ coverage, good/bad things, work speed)
shc costs                       # every building kind's cost: wood, stone, iron, pitch, gold
shc prices                      # market buy and sell price for 5 units of each good
shc market buy wood 3           # 3 batches at your marketplace (refused without one, like the game)
shc at 1200 build 54 190 318    # plan: run an action right after tick 1200, inside the game (exact, replayable)
shc at 30000 snapshot           # plan: record the town at tick 30000
shc plan                        # what is planned; `plan clear` drops it; `plan arm` runs it in this game
shc results                     # what planned actions did: tick, cmd, ok, reply or error
shc seed                        # the random seed games start from; `seed N` sets it (a restart then replays that game's randomness)
shc market sell metal_armor     # goods by name or number
shc sleep 3 on                  # every building of kind 3 (woodcutters) sleeps, like ZZZ; `sleep` lists
shc delete 19                   # delete a building; the game's own delete check decides what may go
shc command 38 0 2              # low-level: queue player command 38 with parameters, as the UI does (offline only)
shc setup team 2 1              # teams: not supported yet (the game resets them when a skirmish starts)
shc restart                     # start a game with those settings (also from the main menu) and check that map loaded
shc quit                        # to the main menu, from an offline game or the intro
shc lobby                       # from the main menu: open the offline skirmish lobby as the menu does (a fresh
                                #   process must do this once, or its games give you nothing); then restart
shc setup raw [HEX]              # the whole settings block: save a preset made in the game's skirmish screen, or load it
shc watch on                    # note every command the game runs: then act in the GUI...
shc watch                       # ...and read them: [{"seq":0,"id":34,"params":[5,0,0,0,0,0]}] (tax 5)
shc text 77 22                  # a line of the game's text (group 77 holds the placement messages)
shc unload                      # remove the agent (puts the game's window procedure back)
```

```
$ shc state
{"ok":true,"player":1,"local":true,"year":1181,"month":7,"speed":50,"tax":0,"rations":2,
 "housing":10,"people":10,"popularity":94,"gold_shown":3000,"gold":3000,
 "stock":{"wood":150,"hops":0,"stone":0,...},"pending":{"wood":0,"hops":20,"stone":150,...}}
$ shc build 72 215 340
{"ok":false,"error":"the game refuses 72 at 215,340: Farms must be placed on an oasis. (reason 22)"}
$ shc build 54 215 330
{"ok":true,"type":54,"x":215,"y":330,"size":4,"placed":true,"id":19,"kind":1}
```

`stock` is what is in your stores and can be spent; `pending` is what you own but has not
arrived: starting goods still counting in, and goods with no store to go to (food needs a
granary, weapons an armory). `gold` is the real amount; `gold_shown` is the panel's, which
catches up a moment later.

Every reply is one JSON line with `"ok"`; failures add `"error"`. Exit status is 0 if all replies
were ok. `shc -` reads commands from stdin, one per line, and prints each answer as soon as it
comes, so a program can hold one `shc -` open and talk to the game through it.

Commands that change the game run on the game's main thread: the agent subclasses the game
window and runs each command when the game's message loop delivers a private message, so the
game never sees its state change under it. They call the game's own functions where it has them
(`set_rations`, the tax commit), and they run only in game modes confirmed to be offline.

Every player action in the game is a numbered command (about 120 of them) with up to six
parameters, queued on the game's command queue; the UI, the AI and multiplayer all go through
it. `build` fills the parameters and queues command 0x1C exactly as the build menu does, so the
game applies its own rules (cost, territory, free ground). The rest of the command table is the
road map for more commands.

### Finding more of the game

```
shc scan gold i32 1500          # value search in the game's static data (add `all` for the heap)
shc keep gold 1320              # narrow after the value changes
shc keep gold changed           # or: same, up, down
shc peek i32 0xD6476C
shc read 0x58C000 64
```

Everything known about the game lives in `crates/shc-core/src/addresses.rs`, each entry with a
note on how it was confirmed.

## Status

| Milestone | What | State |
|---|---|---|
| 1 | Agent loads, pipe, memory read and scan | done |
| 2 | Live state: date, speed, tax, rations, people, housing, popularity, gold, goods | done (food types next) |
| 3 | Commands on the game thread: tax, rations, speed | done |
| 4 | Building placement through the game's own command queue | done (type table and walls next) |
| 5 | Skirmish setup and restart without the menus | map, lords, adding and removing players, restart (also from the menu), quit done; teams next |
| 6 | Map and tile data | |

## Layout

- `crates/`: the bridge (the agent that runs inside the game, and the `shc` command).
- `console/`: the desktop app (training figures, replays, game windows).
- `tools/`: the game manager (`shcman.py`), `deploy-agent.sh`, chart insights.
- `trainer/`: the search that learns the economy (Python: `shctrain`, `shcbot`, tests, research
  scripts in `mech/`, notes in `atlas/`). Its data (every run's games) is not in the repository:
  `trainer/data.path` names the folder (see `trainer/shctrain/paths.py`). Tests:
  `cd trainer && python3 -m unittest discover -s tests -t .`; before a long run:
  `python3 -m shctrain.preflight --pids ... -- <the run's settings>`.
