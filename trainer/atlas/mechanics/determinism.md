# Why two plays of one plan were not always the same game (Stronghold Crusader 1.1, 2026-12-09)

Branch `determinism` of shc-bridge (worktree `shc-bridge-det`). Scripts: `mech/det_*.py`.

## The cause: the minimap decides when the map's effect-tile list is rebuilt

- The map object (0xFBB5E8) keeps a **list of tiles where ambient effects may appear**: count at
  map+0x55291C (0x150DF04), tiles at map+0x55292C, weights at map+0x5538CC. It is built by
  `0x50B490` (thiscall, map) from per-tile flags (map+0x165160 dword: 0x100000, bit 0, 0x30;
  map+0x1B3FE0 byte: 0x40, 0x10, 8). On Aw-Lub these are tiles along the left and right edges.
- Every tick, `0x50B5F0` (called from the tick body at 0x454C90) draws a random number, and for
  list entries whose hash matches it makes an effect of kind 0x15 in the effect table
  (0xF0E518, records 0xE8, stamp at +0x44) through `0x401090`. **Making an effect advances the
  game's random generator** (`0x46C670` on 0xEFB0D0: cursor A at +0x9C48, the number at 0xEFB0D2,
  which about 150 places in the simulation read) and takes a stamp from the global creation
  counter 0xD19F04, which buildings (+0xEC) and units (+0x358) also take theirs from.
- The list is built at map load (`0x4EF947`) and on loading a save (`0x484D99`), and otherwise
  **only when the minimap starts a redraw pass**: `0x4ACF50` (minimap drawing, object 0xC60BE0)
  calls `0x50B490` at **0x4AD071** when a pass is wanted (+0x38 > 0) and its progress (+0x34) is
  0; progress then goes up by 2 per drawn frame to 100. Passes are asked for by `0x4AD950`
  (building placement 0x4F734B/0x4F78BE, the command handlers 0x481CB4.., load).
- The list built at load is stale: 86 tiles; rebuilt a moment later it has 89. So which tick the
  first rebuild lands on decides how many effects appear early and how the random numbers fall
  from then on. That tick is a frame's tick: it depends on real time (the trainer draws a frame
  only every 1000 ticks) and on the minimap's progress **left over from the previous game**
  (the restart does not reset 0xC60C14/0xC60C18). Measured rebuild ticks in one window:
  0, 3, 13, 1003, 5002, 13007, or never (list 86 all game).

### Evidence
- Stamp counter traced at every tick (agent `det`): the two variants of the trivial plan part at
  tick 4-5 and again at 35-40; every extra stamp is an effect record of kind 0x15 at the map's
  edge (`mech/det_where.py`, `det_recs.py` on data-section dumps).
- Dumps at tick 0/1/4 (`det_dump2.py`, `det_sep.py`): at tick 0 both variants have list 86; at
  tick 1 variant B has 89 (a pass started at tick 0: minimap progress 0), variant A still 86
  (progress 74-90, a pass left from the last game). The tile flags the list is built from are the
  same in both. In that window the variants alternated game by game (the leftover progress
  alternates).
- Forcing the rebuild tick (`steady on FIRST`, `mech/det_first.py`), two plays each:

  | plan | rebuild from 0 | 200 | 3000 | 12000 | never |
  |---|---|---|---|---|---|
  | replay_46667 (156 people) | 6518/156 | 6489/153 | 6588/155 | 6630/153 | 6621/154 |
  | replay_40615 | 6649/146 | 6653/142 | 6630/140 | 6718/139 | 6726/140 |
  | econ2_59343 | 5678/33 | 5667/36 | 5666/34 | 5666/35 | 5666/34 |

  Each setting repeats exactly; different settings give different games. This is the spread the
  search saw (a few gold or people, sometimes ~200 gold).

### Why a slow or shared core makes it worse
Real time decides on which tick a frame (and so a minimap pass) falls. A game slowed down (two
games on one core) draws its frames at other ticks, and the first rebuild comes late or never.
Test (`mech/det_starve.sh`, a 300-person town given as ~870 timed steps, windows 23844 and 26968,
4 plays each per setting):

| | alone on its core | both on one core |
|---|---|---|
| game's own behaviour (`steady off`) | 8/8 13017/304 (list rebuilt at tick 0) | 7/8 different: 9617..10013 gold, 299..304 people |
| fix (`steady on`) | 8/8 13017/304 | 8/8 13017/304 |

In the starved `steady off` games the first rebuild came at tick 3005, 4001, 8003, 12005 or never
(list 86 all game); the two "never" games ended alike (9871/301). Fingerprints part from tick 400.

## The fix (agent, `crates/shc-agent/src/steady.rs`)

While the tick hook is installed, the minimap's call at 0x4AD071 is replaced by 5 NOPs (the
original `call 0x50B490` bytes are checked first and put back when the hook is removed), and the
tick hook rebuilds the list itself at the start of every 200th tick (tick 0 included). The list
then changes on the same ticks in every play, whatever the frames and whatever the last game left.
`steady off` / `steady on [FIRST]` switch it for comparisons; `perf` reports the rebuilds and their
time. The fixed game is the common case of the old one (rebuild at tick 0: the logged replay
results 6518/156 etc. come out unchanged).

Cost: one rebuild takes about 255 us (8,591 rebuilds took 2.19 s in `perf`); 121 per game is
about 31 ms, against about 1.0 s of tick time for 24,000 ticks (about 3% of the simulation,
under 1% of a game's wall time). The `det` research trace in the same build adds a few reads per tick.

## Proof
210 plays (3 windows: 9264, 23844, 26968; 10 plans, 17-21 plays each, shuffled): trivial,
rand7_60, rand8_60, four econ2 genomes (up to 37 people), three econ2 milestone replays (146-156
people). Every plan gave one result, and its goods, buildings and units fingerprints were the same
in every row of every play (0 mismatches). Before the fix the same plans in one window showed two
early variants and, with forced rebuild ticks, five different results per big plan.

## Raw fingerprint: fields that only the drawing writes

After the fix, goods/buildings/units fingerprints matched in every play, but the raw hash (all
bytes of both tables) still differed. Field diffs between dumps (`mech/det_fields.py`): unit
+0x24C..+0x253 and +0x2D4..+0x2DB, building +0xD0. The unit fields are written by the frame's
drawing (0x4DC0A1.., function 0x4DAA70, called from the main loop at 0x57AC41) from the view
origin 0x99BD00/04: the unit's place on the screen. Building +0xD0 is read by drawing code
(0x4DE2BF, 0x4E0B7C). They differ with the camera and with when frames fall and change nothing
else (all other bytes and the results match), so `prints` leaves them out of the raw hash.

## Seen and harmless (so far)
- The second random cursor (+0x9C4C, number at 0xEFB0D0) is advanced once per tick by the
  simulation and a few times by frames during loading (2 or 6 at tick 0). Games with 2 and with 6
  were identical in every fingerprint (trivial, rand8_60), and it never moved off one per tick in
  the first 600 ticks. Not fixed; watch it if differences come back.

## Tools
- agent: `det` (per-tick stamp counter, random cursors, minimap state, effect list; ticks where the
  list changed), `dump TAG` / `at T dumpat TAG` (data section to %TEMP%\shcdet\TAG.bin),
  `steady [on [FIRST]|off]`.
- `mech/det_lib.py` (load a build alone: unload every agent first, never inject twice),
  `det_play.py` (plans from `mech/data/det_plans.json`, log per game), `det_check.py` (summary).

## Not explained yet
- The raw hash still differs in 47 of the 210 proof plays (later ticks, 3600 on), while goods,
  buildings, units and the results match (the proof build already leaves out the drawn fields).
  In dumps of 4 plays of replay_46667 the only unmasked difference was one building record (id
  30, tick 14400) differing in
  +0x48..+0x58, +0xB2 and +0xE2 (0 in one play, set in the other); those fields are used by the
  building code at 0x416000-0x423FFF, so they may be real state. It did not change anything the
  other fingerprints or the result see. Next step: dump both plays every 200 ticks around it.
- The `Window.wash` effect (the first game after a reload or an abandoned game comes out different)
  fits the leftover minimap progress; not re-tested with the fix.

# Round two (2026-12-09): the agent's books were left over from the last game

Branch `determinism2` of shc-bridge (worktree `shc-bridge-det2`). Scripts: `mech/det2_*.py`,
data in `mech/data/det2/`.

## What was seen
Run econ3: 46 (later 64) archive games did not give their logged result when replayed on a
resume; 44 of the first 46 had id >= 2109. Replaying bad ids in windows 9264/23844 against the
LOGGED fingerprints (`mech/det2_replay.py`, `det2_lib.first_diff`), main's agent, 3 plays each:

| id | logged | replays | first differing row |
|---|---|---|---|
| 2236 | 5729/43 | 5729/43, 5736/41 (2 of 4) | tick 200, goods+buildings+units |
| 2274 | 5993/44 | 5993/44 once, 5992/43 twice | 200 |
| 3159 | 1735/47 | 553/30 three times, then 1735/47 twice | 600 |
| 2900 | 5184/52 | 5182/52 twice, 5184/52 once | 4200 |
| 2736 | 3711/48 | 3712/48 twice, 3711/48 once | 8200 |
| 2205 (verified) | 1520/62 | 1345/63 once | 4200 |
| 2419, 2122, 2664, 3014 | | all equal to the log | |

So a plan was "sometimes different", with two or three discrete variants: a hidden switch, not
noise.

## The cause
Per-tick counters (`det ticks`: stamp counter and both random cursors before every tick) put the
first difference of 2236's variants at tick 8 (one more stamp, one more draw of cursor A: a
building made on another tick). The step traces showed why: in the variant, the plan's rule
`when tax_last 49` fired **at tick 0** and built its three buildings at once. Its `saw` at tick 0
was 77, 56 or 73: the tax of the last tax day **of the game the window played before**.

The plan is armed in `restart`, right after the game is started and before its first tick, and
`arm` runs the due steps, the lanes and the rules once (`schedule::arm`). The agent's books
(econ.rs: months, `tax_last`, `eaten_last`, `popularity_change`...; people.rs: `idle_longest`,
`on_break`, `jobs_filled`, `peasants_hired`; events.rs; works.rs `delivered`/`trips`;
building.rs work clocks) were only renewed by the tick hook on the new game's first tick. So
every rule or lane wait on a book-based condition first looked at the last game's numbers.
Whether that changed the game depended on the last game in that window (its town size, its
last tax day) and on the threshold: a rule `tax_last 38` fired at tick 0 after a big town and
not after a small one; `popularity_change -996` did not fire at tick 0 after a game whose last
month lost popularity (saw -2275). The trainer's windows play random plans one after another,
so a plan's result depended on its predecessor; `Window.wash` (an empty game first) only made
the first game after a reload see zeros.

Why later ids: rules on economy waits (econ-data r3) came into the genome later, and bigger
towns (later in the run) leave bigger `tax_last` values that pass thresholds like 38-49.
Machine load and window were not the cause (the same variants in both windows; see the proof).

## The fix (agent)
`schedule::disarm` (called by `restart` and `quit` before the new game starts) empties those
books, and their looks read 0 until the tick hook makes the first one (econ.rs, people.rs; the
others already gave 0 with no book). A look at tick 0 now sees what a fresh game has: nothing
eaten, paid or hired yet. `steady books on|off` (default on) switches it, for comparisons. Cost:
nothing per tick (five mutex writes per game).

The fixed game is the game the plan means, but it is not always the logged one: a logged game
whose tick-0 decision came from a left-over value differs from it. `mech/det2_tainted.py RUN`
finds them from the logs (a rule on a book-based condition whose tick-0 decision with the logged
`first` value differs from the decision with 0; `up`/`down` rules whose base was a left-over
value). econ3 at 4,228 games: **694 tainted** (16%; 45% of the games with such rules). It
predicts the replays exactly: of the proof's econ3 plans, the tainted ones (2419, 2759, 2900,
2947, 3014: their logged rule fired at tick 0 on tax_last 46..109) all differ from the log, and
every untainted one equals it.

## Research aids added
- `det ticks [T0 T1]`: [stamp, cursor A, cursor B] before every tick of the game, and changes
  between ticks.
- `det rng on|off` / `det rng`: the two random functions (0x46C670 A, 0x46C6A0 B) are replaced by
  stubs that note their caller, and the main loop's call of the per-tick update (0x454970 at
  0x57AB1F) is wrapped, so draws outside the update are listed with tick and caller. Found:
  outside the update only the four B draws during loading (0x4755DF, 0x475652/672/696 or
  0x4756C5/6E9) and A draws at 0x40A7F1, which is building creation run by the command queue
  (0x4806B0, in the tick loop just before each update: deterministic). No frame draws from
  either cursor during a game.

## Seen and harmless
- Cursor B's offset from the tick (2 or 6 at the start, +2 at tick 1, +4 at some tick near
  1000-8000 that differs per play): plays with different B histories were identical in stamp,
  cursor A and every fingerprint. B's number does not reach the simulation in these games.
- "A lobby start loses a tick-0 build" (the saved-state work, speed.md): with the fix, five econ3
  plans with an ok `build` at tick 0 (4228, 4077, 431, 742, 4423) gave one result each in 77
  lobby plays, equal to their logged results. Whatever happens to the tick-0 build, it happens
  the same way in every lobby start.

## Proof (`mech/det2_proof.py`, `mech/det2_check.py`, data `mech/data/det2/proof.jsonl`)
305 plays of 20 plans (14-17 each, shuffled, so each followed different games): 13 econ3 plans
(9 of the bad list), 5 with a tick-0 build, replay_46667 (156 people) and the 300-person human
play. 153 plays ended with 50+ people. 149 plays ran under load: a busy process pinned to the
game's own core at the game's priority (BelowNormal), so the game had about half its core; window
9264 (slow, 70-130 s a game) and 23844 (5-11 s).

**Every play of every plan had goods, buildings and units fingerprints equal to the plan's first
play in every row (0 of 305 differ); one result per plan.** Against the logs: the 15 plans whose
logged game did not decide on a left-over value equal their logged result and fingerprints; the
5 tainted ones (2419, 2759, 2900, 2947, 3014) differ from the log from tick 200..9000, the same way
in every play. (A first, 16-play part before a manager restart: also 0 of 16.)

Control (`mech/det2_control.py 23844 3014 2236 3`): 2236 right after 3014 (a town whose last tax
day paid 125-128): `steady books off` 3 of 3 gave 5736/41 with the rule fired at tick 0 on 125/128;
`steady books on` 3 of 3 gave the logged 5729/43. After reloading the agent, the first game with
no wash gave the logged result (2236, 3159; twice each), so `Window.wash` is no longer needed for
this (it was very likely the same left-over books).

## Raw part
21 of 305 plays have a raw row that differs from the plan's usual one, at one or a few of the
1200-tick raw rows (1200..24000), and the next rows agree again: transient. A dump of 5 plays of
742 at 19200 (two raw variants) differs in one building record (id 26, kind 19, owner 1, at
205,255): +0x48 = 1, +0x4C = 0x20, +0x50 = 0x20, +0x54 = 7, a word at +0xB2/+0xB4, +0xD0, +0xE2
set in one variant and 0 in the other (units only in the masked drawn fields). The same field
group as round one's. +0x48 is written by the per-building handler at 0x415EB0 (0x416019,
reached through a kind table, it also calls 0x448DF0 on 0xF04DF8); +0xD0 is read by the drawing.
It changed no other fingerprint and no result in any play. Not explained; next step would be a
write watch on building 26's +0x48 in two plays.

## Not explained / not done
- The raw variants above.
- Cursor B's history differs per play (loading draws 2 or 6, a +4 step at a play-dependent tick):
  harmless in every test, but it is the one counter that still depends on time.
- Requests from outside (the trainer's `plan` polls every 0.15 s, the console's polls): the
  proof ran with the evaluator's polls going on (and whatever the console polled); no effect seen.

## What the trainer should do
1. Use an agent with this fix (branch `determinism2`): nothing to call, it is on by default.
2. Logged results of games that decided on a left-over value cannot be replayed: list them with
   `python3 mech/det2_tainted.py runs/train/econ3 OUT.json` (694 of 4,228 at the time) and replay
   them once with the fixed agent (or drop them) before trusting their score; rechecks of other
   games should now always agree.
3. `Window.wash` can stay (it costs one short game per window start) but is no longer needed for
   repeatability.
