# Game speed, and saving a game in memory (measured 2026-12-09, Stronghold Crusader 1.1)

## Where a game's time went

At speed 100,000 a 24,000-tick game took 13-28 s. Sampling the game's main thread and timing the
gaps between ticks showed:

- the game runs **at most 11 ticks between two drawn frames**, and a frame costs about 8 ms
  (drawing the map 42%, presenting it 13%, input and interface the rest);
- so about 83% of the time went to frames and 16% to simulation;
- drawing less is not what the display wrapper's limiter controls (`maxgameticks=-1` in ddraw.ini
  changed nothing), and minimising the window changed nothing either.

The main loop (0x57AA60...) asks `0x479B60` how many ticks to run this frame. That function
turns elapsed time into ticks and caps the answer: `mov eax, 11` at **0x479D57** (the immediate
is the i32 at **0x479D58**).

## Ticks per frame

`poke i32 0x479D58 N` raises the cap. Same plan, same result (gold, people) at every value:

| N | 24,000 ticks take | ticks/s |
|---|---|---|
| 11 (the game's) | 27.8 s | 860 |
| 50 | 7.9 s | 3,000 |
| 200 | 3.0 s | 8,000 |
| 1000 | 1.4 s | 16,700 |
| 5000 | 1.1 s | 22,300 |

The trainer sets 1000 (`shctrain/evaluator.py`, `FRAME_TICKS`). All 55 plans of the archive were
played again with it and gave their logged results. The picture then updates about every 60 ms
of real time, which is 1000 ticks: fine to watch, useless to follow. A replay at speed 90 never
reaches the cap, so it looks as before.

## Saving a game in memory (agent: `save`, `load`, `saved`)

The game keeps its state in its data section (0x58C000, 25.3 MB). The agent copies it at the end
of a tick (`at TICK save SLOT`, slots 0-3) and copies it back between two ticks (`load SLOT`),
then arms the plan written since. Measured on plans 1400, 2148 and 3035:

- save at tick 12,000 or 20,000, load, play the rest of the same steps: the same game as the
  uninterrupted one, every building stamp included; 0.2-0.9 s;
- load and play a different ending (tax 0): a different result, the same each time;
- a save from tick 1, loaded for each new plan: the same gold and people as a lobby start on 7
  plans, twice each (the last building stamps can differ by a few hundred);
- **a save from before the first tick crashes the game when loaded** (the map is still being set
  up then). The earliest safe save is `at 1 save N`.

Limits: a save lives in the game process that made it and is for the match it was made in.
The queue's lanes are not part of a save: write the plan for after the save before loading.
A normal start runs the queue once before the first tick; a start loaded from tick 1 cannot,
so the two agree only for plans whose lanes begin with `wait tick 1`.

Not used by the trainer yet. Starting every game from a tick-1 save would save little now: with
the cap raised a lobby start takes about 0.5 s, and most of what is left of a game's 4-5 s is the
manager's file-based requests. The save is for searching from the middle of a game.

## Other notes

- `perf` (agent): ticks run, and the time between ticks in buckets. `profile [MS]`: samples of
  where the main thread is (module, the game's own call, and every game address on its stack).
- A game cut off mid-way spoils the next game in that window; one game run to its end clears it
  (`evaluator.Window.wash`). Cause not found.

## Starting every game from one saved state (tried 2026-12-09, not in use)

Why: games started the usual way (lobby, restart) are not quite repeatable. The same plan in the
same window sometimes ends a few gold or one person different (once 100 gold), at any
ticks-per-frame setting (1000, 200, 37, 11 all gave the same spread), so the fast mode is not the
cause. Something is carried from game to game that the seed does not set.

What worked: save at the end of tick 1 (rules applied), then for every game `plan clear`, the
plan, `load 0`. Six plans played 90 times in random order gave one result each; five fresh windows
gave the same results as each other; all 11 training windows gave the same result for one plan;
and the game's trace replayed as timed steps from the usual start gave the identical result
(3 plans, twice each). A game takes 2.3 to 3.9 s this way.

Why it is not in use: loading crashes the game sooner or later. In the training run 10 windows
died in two minutes. Crash dumps: access violations in ntdll's heap code and in Mss32.dll (the
sound library) with pointers that are ASCII text, i.e. memory that was freed and reused; and two
aborts inside the agent. The data section holds pointers to heap memory (sound, at least) that the
game frees and reallocates as it runs; putting old pointers back makes it use freed memory.
Also seen: going back to the lobby in a window that has loaded a save can crash, and writing the
ticks-per-frame number (0x479D58) while a game is running hung a game once (write it in the lobby).

To make it usable one would have to stop the game allocating between save and load (sound off may
be enough), or save and restore those heap blocks too. The code is in attic/*.snapshot-start.py.

Soak test afterwards (same night), one spare window alone, 150 different logged plans drawn at
random: 600 snapshot-start games in a row, no crash, and every plan gave one result every time
(2.5 s a game). So the crashes in the training run (10 windows in about 400 games) are not about
particular plans; they came with 11 windows running at once (and fresh replacement windows died
too). What differs is not known. The next test needs two or more spare windows running snapshot
starts side by side, with training stopped.

## Snapshot starts made stable (2026-12-09, second try; branch `snap-start` of shc-bridge)

Worktree `C:\Users\Mohammad\dev\shc-bridge-snap`, branch `snap-start` (rebased on main a197533).
Test scripts: `mech/snap_lib.py` (SnapWindow0, `inject`, the exact call order in its docstring),
`mech/snap_soak.py`, `mech/snap_speed.py`, `mech/snap_match.py`, `mech/snap_history.py`.

### Cause of the crashes

Read from the crash dumps (C:\Users\Mohammad\AppData\Local\CrashDumps):

- The sound object at **0x15100C8** (0x328C bytes, inside the data section) holds the Miles
  (Mss32.dll) handles: 5 stream slots at +0xC, 32 sample handles at +0x190, a streamed sample's
  file and buffers at +0x174..+0x180; +8 is "sound on". A load put back handles Miles had freed
  since the save, so the game closed a dead stream (`AIL_close_stream` from 0x473B9E) and Miles
  wrote through text pointers (Mss32+0x1433d); Miles's own streaming thread crashed too
  (Mss32+0x14c6c), and some dumps show ntdll heap corruption (Miles shares the process heap).
- A 50 ms multimedia timer (timeSetEvent, callback 0x4740D0, id at 0x662500) runs the music logic
  (0x474150) on another thread, and it draws from the game's random table (0xEFB0D0) at
  wall-clock moments: a data race with load, and a source of results that differ between runs.
- The heap is the system heap (`__active_heap` = 1), so no CRT heap state lives in the section.

### Fix (agent)

1. `sound off`: calls the game's own sound shutdown (0x473810, thiscall on 0x15100C8). It
   ends the timer and Miles. It also calls timeEndPeriod, which made lobby starts slower
   (5.6 s instead of 3.7 s), so the agent calls timeBeginPeriod(10) again.
   Bink (binkw32.dll) was still set to play video sound through the dead Miles driver, and the
   video on the way back to the menu crashed (Mss32+0x142e3 via binkw32+0x9a15).
   BinkSetSoundSystem refuses a change once a video has been opened, so the agent replaces
   binkw32's sound-open pointer (0x3005F05C, called at 0x30004D89) with a stub that returns 0
   (`xor eax,eax; ret 0x18`). Videos then play without sound. `sound` replies
   `"sound":false,"videos":false` when both are done.
2. Load copies the section back except the sound object and its own globals (0x662500,
   0x6628A8+12, 0x8F4E08+16, 0x8F4E24, 0x8F4E30+8). These stay live. A wider list (0x8F4DC8..) held
   game values written elsewhere (0x474D10, 0x470926, ...). Keeping those live carried state
   from game to game, so the list is narrow.
3. `at 0 save N` is taken as the game goes into tick 0 (before the tick), and a load of such a
   save happens at the same point of a tick, then the queue and rules run as on a lobby start.
   Loading it after the tick had skipped part of tick 0 (the start's 200 bread were missing).
4. A load starts the agent's own books afresh (ledger, works, building, econ, prints, people,
   events; rules' and lanes' wait state).
5. Not the game, the tooling: a manager `agent PID ...` call while a window had no agent made the
   manager load its own build, so windows held two agents serving one pipe; unloading one of
   two window-subclassing agents left a dangling window procedure and crashed window 23268.
   `snap_lib.inject` now checks the process's modules (32-bit PowerShell) and loads this build
   as the only agent.

### Measurements

- Same plans, 6 windows at once (training also running), 40 games each after a warm-up
  (`snap_speed.py`): lobby start 3.78 s/game, snapshot start 3.42 s/game (5 windows; one lobby
  run hit a "restart not run within 3 s" timeout in window 9620, on the lobby path). Each
  window's snapshot results matched its lobby results on 39/40 plans (40/40 in one). Snapshot
  start is about 10% faster. The old estimate of 6-8 s of lobby overhead is out of date. Since the
  ticks-per-frame change the lobby costs about 0.4-1 s, and most of a game is the
  simulation and DirectDraw Blt (0x467001, ~35% of samples).
- Short soak (`snap_soak.py`, 6 windows, 120 games each, 195 plans): 720 games, 0 crashes, 0
  errors, no plan that gave two results in one window or across windows; 5.5 s/game.
- Before the fixes, 2 of 6 windows died in the first short soak (the Bink crash on the way to
  the lobby).
- Snapshot results agree with lobby results to within what the lobby does run to run. In an
  earlier 40-plan check, the lobby repeated itself on 34/40 plans and the snapshot on 38/40.
  Snapshot results are not bit-identical to lobby starts for every plan (1 in 40 differs a
  little).

### Not verified

- 9 pointer-like words differ between two tick-0 saves (0x9A9B84; 0xB353A8.., 0xB39228..,
  0xB3D0A8.., 0xB44DC8..: 32-byte records [ptr, n, 0, kind, x, y, 100, 100]). They seem to
  point into sprite data loaded once, but this was not checked.
- Why the remaining 1-in-40 plan differs from the lobby result.

### Soak totals and later findings (same day, stopped by decision before 3,000 per window)

- Six windows (9620, 7056, 18868, 28172, 26148, 14536), with no window restarted after the
  Bink fix. Snapshot loads per window, counting the last 100-mark of each run: 7056 ≥1669,
  18868 ≥1547, 26148 ≥1380, 28172 ≥1350, 14536 ≥1147, 9620 ≥981. That is about 8,000 loads
  in total, with **0 crashes**.
  The long runs ended because the manager went down for a while (13:58) and later by
  decision, not because a game crashed.
- Differences within one window: one plan (139) gave 47 or 46 people in 18868, built before
  steady.rs. After rebasing on main with steady.rs: lobby-lobby and snap-snap fingerprints
  (`snapshot prints`, every 200 ticks) matched on 5 of 6 plans checked. One lobby pair differed
  at tick 3400.
- Lobby vs snapshot fingerprints: identical for plans with no action at tick 0. Plans with a
  tick-0 `build` differ from tick 200 on, because **a lobby start loses a tick-0 build**: it
  reports ok, but the building is never there. Plan 12: the house at 184,258 is missing at tick
  200, and the snapshot start keeps it. Final gold and people still matched on 29-30 of 30
  plans per window.
- "The game did not run the command within 3 s" (4 in run 3, 9 in run 2, also on lobby
  commands): hiccups while the machine was loaded (load average 8.5 once a test search
  started). The games kept ticking and the next games in those windows ran normally.
- With steady.rs, 6 windows at once, 30 plans each, a loaded machine: lobby 6.66 s/game,
  snapshot 5.92 s/game (11% faster).
