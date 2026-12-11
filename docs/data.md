# The search's data: logs, Parquet tables, index

Every game the search plays is kept for good. The search writes a plain append-only log as it
plays (no new dependency). A separate process turns finished chunks of that log into Parquet
tables (one dataset per table, zstd). DuckDB queries those tables in-process, with no server, and
a small SQLite index gives instant lookups. The code is in `shctrain/store/` and the tests are in
`test_store.py`.

## Setup

```sh
python3 -m venv .venv-store && .venv-store/bin/pip install -r requirements-store.txt   # pyarrow, duckdb, pandas
```

The search itself does not need the venv. `record` calls `shctrain.store.index.add`, which uses
only the standard library (sqlite3). If that call fails, the search prints one line and the game
is still logged. After three failures in a row it stops trying for the rest of that process.

## Layout on disk

```
runs/train/NAME/
  games.jsonl            the log: one JSON line a game (search.record). The record; never rewritten.
  frames.jsonl.gz        one gzip line a game: checkpoints, per-checkpoint tables, trace, once-a-game tables
  rechecks.jsonl, milestones.jsonl, best.json, bad.json, verified.json   (the search's own small files)
  index.sqlite           one row a game (written live by record; rebuildable from games.jsonl)
  parquet/
    _state.json          chunks converted and verified: ids, row counts, sample checksums, source byte range + SHA-256
    TABLE/chunk-NNNNNN.parquet     games with id in [N*chunk, (N+1)*chunk), chunk = 10,000 by default
    rechecks/run.parquet, milestones/run.parquet, run_files/run.parquet   (per run, rewritten when the files change)
  raw/                   (only after `archive`) games.jsonl.zst, frames.jsonl.gz, MANIFEST.json
```

## Commands

```sh
P=.venv-store/bin/python
$P -m shctrain.store convert econ3 --watch            # beside a running search: converts each chunk once it is finished
$P -m shctrain.store convert econ2 --jobs 4           # a finished run, 4 processes (--final: convert the last partial chunk now)
$P -m shctrain.store verify econ2                     # check every converted chunk again against the log
$P -m shctrain.store status econ2
python3 -m shctrain.store index econ2 --sync          # add the index rows it lacks (standard library)
python3 -m shctrain.store index econ2 --rebuild       # all rows again
$P -m shctrain.store game econ2 1234                  # one game, as JSON (its log line and frames line)
$P -m shctrain.store archive econ2 --yes              # raw logs -> raw/*.zst, verified; originals kept (--remove-originals to drop them)
$P -m shctrain.store.bench econ2                      # the measurements below
$P -m shctrain.store.synth DIR 2000                   # a synthetic run in today's format (tests, measurements)
```

### When a chunk is converted, and how it is checked

Chunk N holds ids [N*chunk, (N+1)*chunk). It is converted once the log holds a game 100 ids past
its end, so that the frames file, which is flushed every 50 games, has caught up. The last,
partial chunk waits until the run has written nothing for `--idle` seconds (900 by default), or
until `--final` is given. If more games arrive later in that chunk, it is converted again. Every
table is written to a hidden `.tmp` file, read back and checked, then renamed into place, and only
then is the chunk entered in `_state.json` (written atomically). Two checks run:

* Row counts: every table's count against the count taken from the source while it was read.
* A sample of about 12 games per chunk, spread evenly with the first and last included. Each one
  is rebuilt from the Parquet files and compared, as canonical JSON with a SHA-256, with its log
  line read again from disk at its recorded offset and with its frames line. Numbers are compared
  by value, so a whole float equals the int.

The conversion is lossless: `store.game()` gives back every log line and frames line exactly. The
tests check this for every game, including odd values, unknown keys and cut-off streams.

### What a crash does, and how it is recovered

| crash | what is left | recovery |
|---|---|---|
| search, mid-line in games.jsonl | a last line with no newline | readers stop at it. A resumed search appends after it, and the reader takes the whole game back out of the glued line (from its last `{"id":`). |
| search, frames not flushed | frames.jsonl.gz cut mid-stream; the resumed search starts a new gzip stream after it | `logs.Frames` finds the next stream and goes on (plain `gzip`/`zcat` stop at the cut). The games written after the last flush have no frames (`games.has_frames` false). A line cut off by the crash does not parse and counts as missing. |
| search, index write | a missing or stale row | `index --sync` adds missing rows; `convert --watch` syncs on every pass. |
| converter, anywhere | `.tmp` files, or a chunk not in `_state.json` | the next run removes the `.tmp` files and does the chunk again. Chunk files are only replaced by verified ones. |
| converter, between the rename and the state write | the new files are in place but not recorded | they are verified data; the chunk is done again and replaced with identical files. |
| power loss | SQLite in WAL with synchronous=NORMAL may lose its last transactions but is never corrupt; `_state.json` is fsynced before its rename | as above |

Raw logs are never deleted by the converter. `archive` copies them to `raw/` and checks the copy by
SHA-256. It removes the originals only with `--remove-originals`, and only after every chunk
verifies again and the run has been quiet for an hour.

## Tables

Every row is keyed by `(run, id)`: `run` is the run's folder name and `id` the game id. Checkpoint
tables add `tick` (the game tick of the checkpoint: 2,400, 4,800, ..., 24,000). Row tables add
`seq`, the row's place in its list in the log. Units:

* tick: game ticks (24,000 a game; a game month is 800 ticks; checkpoints every 2,400 ticks = 3 months)
* gold: gold coins; goods: units of a good
* x, y: map tiles (0..399)
* kind: the game's building-record kind (woodcutter 3, quarry 20, stockpile 10, ...). It is not
  the genome's build type: the `types` view maps them (type 51 is kind 3, "Woodcutter's Hut").

Columns ending in `_json` hold JSON text. A NULL there means the key was absent from the log.

### Generic columns of row tables (`works`, `detail`, `workers`, ...)

`width`: the row's length in the log. `more_json`: values past the spec's columns (the agent added
columns). `raw_json`: the whole row, when it was not a list or a value did not fit its column's
type; the typed columns are NULL then. A table not in the spec at all goes to `extra`.

### games (one row a game; from games.jsonl)

| column | meaning |
|---|---|
| chunk | id // chunk size |
| parent | id of the parent game (NULL: random) |
| key | genome.key: the plan's stable id (16 hex) |
| score | the referee's score (100 = the human's game). NULL in logs older than 3-element scores (econ2's first 1,241 games) |
| gold, people | at tick 24,000 |
| peak | most people at any checkpoint |
| cell | the archive cell as logged: (people at 7,200 // 10, people at 16,800 // 10, peak // 10, gold at 12,000 // 1,000) |
| ops, n_ops | the changes that made this child (operator names, `aim_*`, cross, clean, random) |
| t | seconds since the run (or its resume) started |
| twice | played twice before being kept (the lower result counts) |
| failed, steps, secs, pid, kinds, goods | summary: refused steps, steps run, seconds the game took, game window pid, building kinds, goods ever stored |
| refused_n | steps the game refused |
| has_frames | its frames line was read |
| log_off, log_len | the line's bytes in games.jsonl |
| score_json, summary_json, refused_json, genome_json, diag_json, arms_json, win_json, ran_json | the log's fields as JSON (diag: the hints, lane ticks and compact works/ledger; arms: the bandit's choices; win: the window's state; ran: steps run per lane) |
| extra_json | keys the converter does not know (with `__exact` for values that did not fit a typed column) |
| missing_keys | known keys absent from the line |
| frames_layout | the frames line's shape (keys, checkpoint ticks), for rebuilding it |

### checks (one row a game and checkpoint)

From the frames line's `checks` (`src = 'frames'`). Games without frames (old runs) have rows from
`summary.checks` (`src = 'summary'`: gold, people and housing only).

| column | meaning |
|---|---|
| gold, people, housing | treasury, population, housing places |
| work_speed | the game's work-speed readout |
| pop_food, pop_tax, pop_crowding, pop_fear, pop_religion, pop_ale | the popularity report's factors (points) |
| n_idle | buildings with a job and not all their workers |
| missing_keys, extra_json | keys absent / unknown keys of the check record |

### ledger (one row a game, checkpoint and good)

Stock and the agent's account of each good so far (ledger.rs): `stock` (units in store, NULL if the
good was not in the stock list), `in_ledger`, `start` (starting goods arrived), `made` (brought in
by workers; gold: taxes), `bought`, `sold`, `built` (paid for buildings), `used` (eaten, taken by
workshops; gold: bribes), `refunded`. start + made + bought + refunded - sold - built - used = stock.

### Per checkpoint (frames[tick]), keys (run, id, tick, seq)

| table | source | columns |
|---|---|---|
| works | works.rs `json` | kind, x, y, good (delivered), delivered, trips, first, last (ticks of the first and last delivery), input, taken, looks (samples of its workers, every 8 ticks), walking, waiting (standing idle at the workplace), tiles (moved) |
| detail | building.rs `json` | kind, x, y, workers, missing, working (1 producing), progress (ticks worked in the job under way), asleep, waiting (output waiting to be taken), drink (inn, 160 an ale), crop (growth stage), phase, delivered, trips, held (map good -> units lying at it) |
| workers | works.rs `workers_json` | unit (unit id), kind (unit kind), x, y, to_x, to_y, target_kind, target_x, target_y (the building it goes to; 0s none), hand (goods in hand), step (task step), moving (2 walking), work_kind, work_x, work_y (workplace), before_x, before_y (place at the last look, 8 ticks ago at most) |
| legs | works.rs `legs_json` | kind, x, y, looks, walking, loaded (walking with goods), waiting, at_store, tiles |
| months | econ.rs `economy.months` | month_tick, people, popularity, eaten, ale_to_inns, drink_used, tax, idle, ale_coverage, food, tax_pts, crowding, fear, religion, ale_pts, total (the popularity report at each month start so far) |
| inns | `economy.inns` | x, y, drink (now), drink_used, drink_in (1/160 ale) |
| campfire_open | people.rs `campfire.open` | kind, x, y, open_jobs, oldest_open (tick) |
| campfire_waits | `campfire.histogram` | upper_edge (ticks; NULL: the rest), count |
| things | people.rs `things.buildings` | kind, x, y, looks, going_good, at_good, going_bad, at_bad, breaks, break_ticks |
| thing_visits | `things.visits` | work_kind, x, y, thing_kind, thing_x, thing_y, looks, breaks |
| nature_series | nature.rs `nature.series` | at_tick, trees_standing, trees_being_cut, trees_felled, animals (every 200 ticks so far) |
| nature_huts | `nature.huts` | hut_x, hut_y, nearest_tree (tiles, Chebyshev from the hut's centre; -1 none), trees_10, trees_20, trees_40 (standing trees within) |
| animals | `nature.animal_list` | unit, kind, x, y, home_kind (the building it belongs to; 0 wild) |
| animal_kinds | `nature.animal_kinds` | kind, count, mean_x, mean_y (wild ones) |
| idle | checks[tick].idle | kind, x, y |

The remaining scalar parts of `economy`, `campfire`, `things` and `nature` (e.g. `economy.popularity`,
`campfire.waited`, `things.fear`, `nature.trees_standing`) are in `extra`, one row per checkpoint. `taken` lists the paths
that went to their own tables.

### Once a game, keys (run, id, seq)

| table | source | columns |
|---|---|---|
| trace | Result.trace | tick, cmd (the agent command), verb (its first word), ok, lane (NULL: timed step or rule), error |
| whys | Result.whys | tick, cmd, why (JSON: the agent's reason a step was refused, e.g. cannot_afford with short goods) |
| saws | Result.saws | tick, cmd, lane, rule, saw, first, min, max (what a wait or rule saw) |
| prints | prints.rs | tick, goods, buildings, units, raw (state hashes every 200 ticks; raw "0" between its ticks) |
| timeline | `once.timeline.rows` | type (genome build type), kind, x, y, ordered, placed, stands, assigned, arrived, delivered, gone (ticks; 0 not yet) |
| events | `once.events.log` | tick, event, action, trigger, month, year |
| event_list | `once.events.list` | month, year, trigger, action, done |
| traffic | nature.rs `once.traffic.rows` | x, y, looks (looks, every 8 ticks, that found one of the player's units walking on the tile; tiles never walked left out) |
| prices | `once.prices` | good (id), name, buy, sell (gold for 5) |
| taxes | `once.taxes` | level, popularity (points a month), gold (a month per 10 people; negative: paid out) |
| steps | games' genome | part (lane / timed / when / rule), idx (lane or rule number), pos, tick (timed), op, type, x, y, what (wait target or market good), n, mode, every, times, step_json (only when the typed columns do not give the step back) |

### Other tables

* `extra` (run, id, tick, src, key, json, taken): anything the spec does not know yet: a new
  top-level key of the frames line (`src = 'line'`), a new per-checkpoint table (`src = 'frame'`),
  a value that is not the expected shape, and the remainders described above. Nothing is dropped.
* `rechecks` (run, after, of, score, gold, people, cell, was_json, score_json, summary_json, win_json, extra_json)
* `milestones` (run, id, why, score, gold, people, peak, replay, extra_json)
* `run_files` (run, name, bytes, sha256, content): every other .json/.jsonl file of the run folder
  up to 64 MB, as text: the map's layers (`map.json`, written once per run by `record`), best.json,
  verified.json, ... (files starting with "human" are skipped).
* `types` (in `connect()` only): genome build type -> kind, name, size (shctrain/types.json).

### New tables and columns

To add a table, add one entry to `schema.ROW_TABLES` with its place in the log (`src`, `path`) and
its columns in the agent's order. Chunks converted from then on have it. Older chunks can be
redone from the raw logs (delete their files and state entry, or bump `schema.FORMAT`). New columns
at the end of a spec need no migration: the readers union columns by name, so older chunk files
read the new column as NULL. Until a spec exists, the data sits in `extra` as JSON.

## index.sqlite (one file per run; the replay browser's index)

Table `games`, `id` the primary key: id, run, parent, key, score, gold, people, peak, cell ("a,b,c,d"),
ops ("op|op"), kept (2 a new cell, 1 better than its cell's game, 0 not kept, NULL unknown),
kept_src ("live" from the search; "rebuild" the archive replayed from the log, without re-checks),
t, twice, log_off / log_len (seek and read that many bytes of games.jsonl: the game's line), chunk,
parquet (1 once its chunk is converted). Indexes: parent, score, key. Table `meta` (k, v): `raw =
archived` once the originals were removed.

**What the GUI should read:** `index.sqlite` for the list, sorting, filtering and lineage (rusqlite;
WAL, so it can read while the search writes). For one game's plan and summary, read the line at
`log_off` / `log_len` in games.jsonl. For a game's checkpoint tables, use the Parquet files once
`parquet = 1` (duckdb-rs or the parquet crate: filter `id = N` on
`parquet/TABLE/chunk-{id / 10000:06}.parquet`), or `python3 -m shctrain.store game RUN ID`. Before
that, they are only in frames.jsonl.gz, which cannot be read from the middle.

## Python API

```python
from shctrain import store
store.games("econ2", where="score > 40")                      # pandas, one row a game (big JSON columns left out but genome_json)
store.table("works", run="econ3", columns=["id", "kind", "delivered"], where="tick = 24000")   # pyarrow.Table (as_="pandas")
store.sql("SELECT op, avg(score) FROM (SELECT unnest(ops) op, score FROM games) GROUP BY op", run="econ2").df()
con = store.connect("econ2")                                  # DuckDB connection with a view per table, and `types`
store.game("econ2", 1234)            # {"source": "parquet"|"raw", "line": the log line, "frames": the frames line}
store.lineage("econ2", 1234)         # [(id, parent, score, ops)] back to the first ancestor (SQLite)
store.children("econ2", 1234)
for s in store.samples("econ3", where="score > 30", tables=("checks", "ledger", "works")):
    s["state"], s["actions"], s["next"]   # rows at tick t, trace rows with t <= tick < t2, rows at t2 (from tick 0)
```

`run=None` means every run under runs/train. `game` also finds games that are only in the raw logs
so far.

## Measurements (2026-12-09; WSL2, 8 cores; zstd 3, games and extra zstd 9)

**econ2** (old format, no frames file: 59,587 games, 637 MB of log). Index rebuilt from the log in
8.8 s. Converted with `--jobs 4` in 48 s wall (504 games/s per process, 1,543 games/s for the four).
Peak memory was 790 MB for the four processes.

| | bytes per game |
|---|---:|
| games.jsonl raw | 10,687 |
| games.jsonl gzip -6 | 1,745 |
| Parquet, all tables | 1,256 (games 773, steps 445, checks 34) |
| index.sqlite | 183 |

**Synthetic, today's format** (`synth`, a grown town: 120 buildings, 300 units, all tables, 2,000
games). The values are made up but move the way the real ones do. Random walks compress worse than
real units probably do, so these sizes are on the high side.

| | bytes per game |
|---|---:|
| games.jsonl raw / gzip -6 | 9,022 / 2,706 |
| frames line raw / as written (gzip) | 426,455 / 129,636 |
| Parquet, all tables | 75,196: workers 39,685, works 9,218, legs 6,782, detail 5,003, prints 4,313, things 2,572, games 2,417, months 1,721, trace 1,236, ledger 580, the rest < 500 each |

(These numbers were measured before the `nature` and `traffic` tables existed. Those add a few
hundred rows a game.) Conversion took 27 games/s in one process and 69 games/s with `--jobs 4` (about 8,900 rows a game).
The search plays about 2 games/s now, so one `--watch` process keeps up with a lot of headroom.

The real run ztest2 (today's format, small towns, 144 games) converts at 166 games/s. It takes
1,625 B/game in Parquet against 1,060 B/game for its two gzip logs. With only 144 games in a chunk,
the per-file overhead of 30 small files dominates.

Query times (warm, median of 3; DuckDB over all chunk files of the run):

| question | econ2 | synthetic |
|---|---:|---:|
| games with >= 100 people at tick 7,200 | 8 ms (0 games; 1,889 with >= 60) | 11 ms |
| lineage of the best game (DuckDB, recursive CTE) | 22 ms (173 ancestors) | 16 ms |
| lineage, SQLite index | 1.8 ms | 1.0 ms |
| deliveries per woodcutter by distance to the nearest stockpile, one game | (no works in econ2) | 26 ms |
| mean score by operator | 21 ms | 15 ms |
| mean and max people at each checkpoint, all games | 9 ms | 10 ms |
| one game's index row (SQLite) | 0.5 ms | 0.6 ms |
| open one game whole from Parquet (log line + frames line rebuilt) | 113 ms | 295 ms |
| open one game from the raw logs (not converted yet) | n/a | 0.5 s (game 10) to 6.2 s (game 1,999): the gzip stream is read from its start |
