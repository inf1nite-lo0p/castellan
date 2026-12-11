# The console and the plan editor

A Windows desktop app (`console/`, Rust and egui). Start it with `tools\console.cmd`. It reads
the run data (`SHC_RUNS` in `local.env`) and talks to the game manager.

## Tabs

![Cameras](images/console/cameras.png)

![Training](images/console/training.png)

![Replays](images/console/replays.png)

- **Training.** Charts for one run or several side by side: score per round and per exam against
  the human game, what the agent builds, how often it does nothing, its openings (the families
  its games fall into by what is built first), and what the learning step did each round.
- **Replays.** Every game the console can find: each run's games (filter by kind, by round, by
  score; sort by newest or best), saved replay files, benchmark records. Opening a game shows it
  told in words: each action on its tick, whether the game accepted it, and the town at
  checkpoints. **Play** replays it in a real game window, at any speed.
  Practice games are linked to the game they were replayed from, with the difference in score.
- **Cameras.** Every game window live, as thumbnails.
- **Why.** For a plan from the older plan search: the history of each step and what it is worth.

## Plan editor

`tools\editor.cmd PLAN.json PID` opens a narrow panel beside one game window. It lists every
action of a plan and lets you step through the game and change it:

- Step to the next action, run to a chosen one, or drag a time slider to any moment. Going back
  replays the game from the start, fast, with the plan as it now stands.
- Skip, delete, move in time, rewrite or duplicate any action, or add a new one.
- Anything you do in the game window with the mouse is recorded at its tick and becomes an
  action of the plan.
- Actions the game refuses are marked with the game's own reason.
- Between steps the game is held at one tick a second, not paused: the game's own pause blocks
  building, and a paused game does not replay exactly.

It was built to write a "best possible game" by hand as a yardstick. Such a plan is for
measuring only; it is never shown to the agent.

## Building

```
cd console
cargo build --release --target x86_64-pc-windows-msvc
cargo test  --release --target x86_64-pc-windows-msvc
```

## Source map

| File (`console/src/`) | What it does |
|---|---|
| `main.rs` | The window, the tabs, background loading |
| `local.rs` | This PC's settings and the names of a run's files, each defined once |
| `runs.rs`, `data.rs` | Finding and indexing every game |
| `charts.rs`, `train.rs`, `openings.rs` | The Training tab |
| `browse.rs`, `story.rs`, `names.rs` | The Replays tab; a game told in words |
| `score.rs` | A run's score as its own settings describe it |
| `cams.rs`, `win.rs` | Live window thumbnails |
| `man.rs` | Client for the game manager |
| `bin/editor.rs` | The plan editor |
