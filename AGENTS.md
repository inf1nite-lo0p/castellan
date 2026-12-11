# AGENTS.md

Guidance for coding agents (and people) working in this repository.

## What this is

Castellan: a reinforcement-learning agent that learns to run a town in Stronghold Crusader 1.1.
Three parts, in three languages and two operating systems:

| Part | Where | Language | Runs on |
|---|---|---|---|
| Bridge: the DLL inside the game, and its CLI | `bridge/` | Rust, 32-bit | Windows |
| Trainer: plays games, learns | `trainer/` | Python, PyTorch | WSL (Linux) |
| Console and plan editor | `console/` | Rust, egui | Windows |
| Game manager, setup, build scripts | `tools/` | Python, sh, cmd | both |

Read `README.md` for the picture and `docs/architecture.md` for how the parts talk.

## Rules that are not negotiable

1. **Offline only.** The bridge must refuse to act in a multiplayer game. Never weaken
   `offline()` checks or add a game mode to `offline_modes` that is not confirmed offline.
2. **Mechanics, no strategy.** The learning agent gets only what the game itself shows or
   enforces. No build orders, no hand-written preferences, no reward for a particular building
   or good, no "fixing" a bad habit for it. A human's game is a yardstick, never training data
   and never the standard of how to play.
3. **Nothing in the bridge may crash the game.** No `unwrap` on data read from the game;
   every command runs under `catch_unwind`; game-changing commands run on the game's thread.
4. **Memory addresses are confirmed before they are used.** They live in
   `bridge/shc-core/src/addresses.rs`, each with a note on how it was confirmed.
5. **Run data is kept.** Never delete or rewrite a run's `games.jsonl`. Change a running
   training run only between rounds, and copy `net.pt` into the run's `keep/` first.
6. **No personal paths in tracked files.** This PC's paths go in `local.env` (see below).

## Settings: `local.env`

One untracked file at the repository root holds everything that differs per PC: where the game
is, where the data goes, the manager's queue folder, which Windows Python to use.
`tools/setup.sh` writes it; `local.example.env` documents every key. An environment variable
of the same name wins.

- Python reads it through `trainer/shcbot/local.py` (`setting(NAME)`, `need(NAME)`): the list
  of valid names is there, and an unknown name raises.
- The console reads it through `console/src/local.rs` (`Setting::Runs.get()`).
- The `.cmd` files load it into the environment.

When you need a new per-PC value, add it to all three places and to `local.example.env`. Do not
add a hard-coded path or a new one-off config file.

## Names of files are defined once

- Console: the files of a run folder are the `RunFile` enum in `console/src/local.rs`. Use
  `RunFile::Games.name()`, never the string `"games.jsonl"`.
- Trainer: the data folder comes from `trainer/shctrain/paths.py` (`DATA`, `RUNS`).

## Build and test

Rust is the Windows toolchain. From WSL call `cargo.exe`.

```sh
tools/setup.sh --check                     # what is installed, what is missing

# Bridge (builds into target/ and target-dev/)
tools/build-agent.sh
cargo.exe test --release -p shc-agent

# Console
cd console && cargo.exe build --release --target x86_64-pc-windows-msvc
cd console && cargo.exe test  --release --target x86_64-pc-windows-msvc

# Trainer (needs torch for the full set; without it about half are skipped)
cd trainer && python3 -m unittest discover -s tests -t .
```

CI (`.github/workflows/ci.yml`) runs these three test suites. None needs the game.

`tools/hooks/pre-commit` runs the trainer's tests when a commit touches `trainer/`
(`cp tools/hooks/pre-commit .git/hooks/`).

## Working with live games

- The game manager (`tools/shcman.py`, started by `tools\shcman-loop.cmd` on Windows) owns the
  game windows. Talk to it from WSL with `trainer/shcbot/man.py`:
  `python3 -m shcbot.man games`, `python3 -m shcbot.man 'agent PID state'`.
- `tools/windows.sh open N | list | pids | close all` opens and closes game windows.
- After changing the bridge: `tools/build-agent.sh`, then `tools/deploy-agent.sh PID...` to
  load the new DLL into windows that are already open. This interrupts whatever they play.
- A training run: `cd trainer && python3 -m shctrain.rl play NAME --pids ...`. Its settings are
  saved in the run's `settings.json`, and a later start with the same name resumes with them.
  Never start a second trainer on the same run.

## Layout in more detail

```
bridge/shc-core/     addresses, protocol, Win32 bindings (no dependencies)
bridge/shc-agent/    the DLL: server.rs (commands), actions.rs, schedule.rs (plans),
                     policy/ (the network in the game), steady.rs (determinism)
bridge/shc/          the command-line client and the injector
trainer/shctrain/    rl.py (the learning run), learn.py (PPO), policy_io.py (file formats),
                     policy_play.py, branch.py (practice games), space.py (what may be chosen),
                     evaluator.py (playing in windows), search.py (the older plan search)
trainer/shcbot/      man.py (manager client), agent.py, local.py (settings)
trainer/mech/        scripts that measured the game's rules
trainer/atlas/mechanics/   what those measurements found (read before guessing a rule)
trainer/tests/       unit tests
console/src/         main.rs, charts.rs, browse.rs (replays), story.rs, cams.rs, local.rs,
                     bin/editor.rs (the plan editor)
tools/               setup.sh, windows.sh, shcman.py, build-agent.sh, deploy-agent.sh
docs/                documentation and its images
legacy/              the first, mouse-driven bot and old tools; nothing current depends on it
```

## Conventions

- Comments and docs are written in plain sentences that say what a thing is for.
- Rust: no new dependencies in `bridge/` (it has none on purpose). `console/` uses eframe/egui.
- Python in `trainer/shcbot` is standard library only (the Windows-side manager imports it).
- When a game rule matters, look it up in `trainer/atlas/mechanics/` or measure it; do not
  assume.
- Replay files (`replays/`) and run data are not committed.
- Regenerate the README chart with `python3 docs/images/make_learning_curve.py`.
