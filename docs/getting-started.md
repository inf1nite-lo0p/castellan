# Getting started

From a fresh clone to a training run. Allow half an hour, most of it compiling.

## What you need

| | |
|---|---|
| Windows 10 or 11 with WSL 2 | The game and the Rust builds run on Windows; the trainer runs in WSL |
| Stronghold Crusader **1.1** | Your own copy. Other builds are refused: the bridge checks the build's fingerprint |
| Rust on Windows | [rustup.rs](https://rustup.rs), then `rustup target add i686-pc-windows-msvc`, plus the MSVC build tools ("Desktop development with C++") |
| Python 3.10+ on Windows | Runs the game manager. Standard library only |
| Python 3.10+ in WSL | Runs the trainer: `pip install -r trainer/requirements.txt` (PyTorch, NumPy). A GPU helps but is not required |

Clone the repository on the Windows disk (for example `C:\dev\castellan`, seen from WSL as
`/mnt/c/dev/castellan`), so both sides can reach it.

## 1. Settings

Everything that differs between PCs is in one untracked file, `local.env`. A script writes it:

```sh
tools/setup.sh --game "C:\Games\Stronghold Crusader" --data ~/castellan-data
```

`tools/setup.sh --install-map` then copies the project's map (a community map, in `maps/`) into
the game's `maps` folder.

It finds the Windows temp folder, a Windows Python and the WSL path of the data folder itself,
then runs a list of checks and says how to fix each thing that is missing. Run
`tools/setup.sh --check` again whenever something does not work. `local.example.env` explains
every setting, including the optional ones for how many games run at once and on which cores.

## 2. Build

```sh
tools/build-agent.sh                                                       # the bridge
(cd console && cargo.exe build --release --target x86_64-pc-windows-msvc)  # the console
```

## 3. Start the game manager

On Windows, run `tools\shcman-loop.cmd` and leave its window open. The manager starts and closes
game windows, pins each to a CPU core, loads the bridge into it, and relays commands. Everything
else talks to the games through it.

## 4. Attach to a game

```sh
tools/windows.sh open 1        # prints the new game's pid
tools/windows.sh list
cd trainer
python3 -m shcbot.man 'agent PID state'            # the town as JSON
python3 -m shcbot.man 'agent PID help'             # every command
```

To use a game you started yourself, load the bridge into it with the client:
`target/i686-pc-windows-msvc/release/shc.exe inject`, then `shc.exe state`.
[bridge.md](bridge.md) lists the commands.

## 5. Score a plan

A plan is a list of actions on exact ticks. The benchmark referee plays one and scores it:

```sh
cd trainer
python3 bench.py PID                 # no actions at all: the floor
python3 bench.py PID plan.json       # a plan
```

## 6. Train

```sh
tools/windows.sh open 8
cd trainer
python3 -m shctrain.rl play my-run --pids $(../tools/windows.sh pids) >> my-run.log 2>&1 &
```

- One game window per fast CPU core is the limit that matters. Two windows on one core each run
  at half speed.
- The run's settings are saved in its folder on the first start. Starting it again with the same
  name resumes it with those settings, whatever is on the command line.
- `python3 -m shctrain.rl play --help` lists the settings. The defaults are a reasonable start;
  `docs/training.md` explains the ones that matter.
- Stop it with `pkill -f 'shctrain.rl play my-run'`. The round in progress is played again on
  resume; nothing else is lost.

## 7. Watch

```bat
tools\console.cmd
```

The console finds the runs through `SHC_RUNS` in `local.env`. The Training tab draws each run's
charts as it goes; the Replays tab lists every game and plays any of them in a game window.
[console.md](console.md) describes both, and the plan editor.

## When something is wrong

| Symptom | Likely cause |
|---|---|
| `shcman is not running, or its queue is not at ...` | The manager's window was closed, or `SHCMAN_QUEUE` in `local.env` does not match Windows' `%TEMP%\shcman` |
| A new window sits in the lobby and never starts | Its bridge is older than the trainer expects: `tools/build-agent.sh`, then `tools/deploy-agent.sh PID` |
| `could not open: N games are running: that is the limit` | `SHCMAN_MAX_GAMES` in `local.env` |
| The console shows no runs | `SHC_RUNS` in `local.env` must be the data folder's `runs\train` as Windows sees it (`\\wsl.localhost\...`) |
| The bridge refuses to load | The game is not build 1.1, or it is in a multiplayer game |
