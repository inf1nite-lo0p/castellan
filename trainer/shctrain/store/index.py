"""runs/train/NAME/index.sqlite: one row a game, for instant lookups (a replay browser, resume,
lineage). Standard library only: the search calls `add` from `record`.

The index is a convenience, never the record: games.jsonl is. Anything missing or wrong here is
put right from the log (`sync` adds what is missing, `rebuild` does it all again), so a failure
to write it costs nothing but a printed line.

One file per run. Table games (one row a game, id the primary key; see docs/data.md):
    id, run, parent, key, score, gold, people, peak, cell ("a,b,c,d"), ops ("op|op"), kept
    (2 new cell, 1 better than the cell's game, 0 not kept, NULL unknown), kept_src ("live": from
    the search; "rebuild": the archive replayed from the log), t (seconds into the run), twice,
    log_off / log_len (the game's bytes in games.jsonl: seek and read), chunk (id // chunk size),
    parquet (1 once its chunk is converted and verified).
"""
import json
import os
import sqlite3
import time

SCHEMA = """
CREATE TABLE IF NOT EXISTS games (
    id INTEGER PRIMARY KEY, run TEXT NOT NULL, parent INTEGER, key TEXT,
    score REAL, gold INTEGER, people INTEGER, peak INTEGER, cell TEXT, ops TEXT,
    kept INTEGER, kept_src TEXT, t REAL, twice INTEGER,
    log_off INTEGER, log_len INTEGER, chunk INTEGER, parquet INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS games_parent ON games (parent);
CREATE INDEX IF NOT EXISTS games_score ON games (score);
CREATE INDEX IF NOT EXISTS games_key ON games (key);
CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v TEXT);
"""
COLS = ["run", "id", "parent", "key", "score", "gold", "people", "peak", "cell", "ops", "kept", "kept_src",
        "t", "twice", "log_off", "log_len", "chunk"]
KEPT = {"new": 2, "better": 1}
CHUNK = 10_000

_open = {}          # run dir -> connection (the search's process)
_fails = {}         # run dir -> failures in a row


def path_of(run_dir):
    return os.path.join(run_dir, "index.sqlite")


def connect(run_dir, timeout=1.0):
    db = sqlite3.connect(path_of(run_dir), timeout=timeout, isolation_level=None)
    db.execute("PRAGMA journal_mode=WAL")       # readers never block the writer, and the other way
    db.execute("PRAGMA synchronous=NORMAL")     # a power cut can lose the last rows, not break the file
    db.executescript(SCHEMA)
    return db


def row(run, e, off=None, length=None, kept=None, kept_src=None, chunk=CHUNK):
    """The index row of a games.jsonl record."""
    s = e.get("summary") or {}
    score = e.get("score") or [None, None]
    gold, people = score[-2:] if len(score) >= 2 else (s.get("gold"), s.get("people"))
    return (run, e["id"], e.get("parent"), e.get("key"), score[0] if len(score) >= 3 else None, gold, people,
            s.get("peak"), ",".join(str(c) for c in e.get("cell") or []), "|".join(e.get("ops") or []),
            kept, kept_src, e.get("t"), None if "twice" not in e else int(bool(e["twice"])), off, length,
            e["id"] // chunk)


def add(run_dir, e, got=None):
    """One game just logged by the search (`record`): its row. `got`: what the archive made of it
    ("new", "better" or None). Its place in games.jsonl is the end of the file, the line being the
    one `record` wrote (same compact JSON). After 3 failures in a row it stops trying for this run
    (one line says so) and `sync` fills in later."""
    if _fails.get(run_dir, 0) >= 3:
        return
    try:
        db = _open.get(run_dir)
        if db is None:
            db = _open[run_dir] = connect(run_dir)
        n = len(json.dumps(e, separators=(",", ":"))) + 1     # (ASCII: characters are bytes)
        end = os.path.getsize(os.path.join(run_dir, "games.jsonl"))
        r = row(os.path.basename(os.path.normpath(run_dir)), e, end - n, n - 1, KEPT.get(got, 0), "live")
        db.execute(f"INSERT OR REPLACE INTO games ({','.join(COLS)}) VALUES ({','.join('?' * len(COLS))})", r)
        _fails[run_dir] = 0
    except Exception:
        _fails[run_dir] = _fails.get(run_dir, 0) + 1
        if _fails[run_dir] >= 3:
            _open.pop(run_dir, None)
            raise RuntimeError(f"index {path_of(run_dir)}: 3 failures in a row, not written again by this "
                               f"process (python3 -m shctrain.store index RUN --sync fills it in)")
        raise


def _archive_replay():
    """Replays the search's archive decisions over logged games (cell as logged, score tuple):
    what `kept` was at the time, without re-checks."""
    cells = {}

    def offer(e):
        sc = e.get("score") or []
        if len(sc) < 2 or e.get("cell") is None:
            return None
        s = tuple(sc)
        c = tuple(e["cell"])
        old = cells.get(c)
        if old is not None and old >= s:
            return 0
        cells[c] = s
        return 1 if old is not None else 2
    return offer


def sync(run_dir, rebuild=False, log=print):
    """Rows for every game of games.jsonl that the index lacks (rebuild: all rows again, `kept`
    from replaying the archive over the log). Safe while the search runs."""
    from shctrain.store.logs import iter_games
    run = os.path.basename(os.path.normpath(run_dir))
    db = connect(run_dir, timeout=30)
    chunk = int(dict(db.execute("SELECT k, v FROM meta").fetchall()).get("chunk", CHUNK))
    have = set() if rebuild else {i for (i,) in db.execute("SELECT id FROM games")}
    offer = _archive_replay() if rebuild else None
    t0, n, batch, bad = time.time(), 0, [], 0
    verb = "INSERT OR REPLACE" if rebuild else "INSERT OR IGNORE"
    sql = f"{verb} INTO games ({','.join(COLS)}) VALUES ({','.join('?' * len(COLS))})"
    for off, length, e, _ in iter_games(os.path.join(run_dir, "games.jsonl")):
        if e is None or not isinstance(e.get("id"), int):
            bad += 1
            continue
        kept = offer(e) if offer else None
        if e["id"] in have:
            continue
        batch.append(row(run, e, off, length, kept, "rebuild" if offer else None, chunk))
        if len(batch) >= 5000:
            db.execute("BEGIN")
            db.executemany(sql, batch)
            db.execute("COMMIT")
            n += len(batch)
            batch = []
    if batch:
        db.execute("BEGIN")
        db.executemany(sql, batch)
        db.execute("COMMIT")
        n += len(batch)
    if rebuild:     # (games converted already keep their mark)
        _mark_converted(db, run_dir, run)
    db.close()
    log(f"index {path_of(run_dir)}: {n} rows written, {bad} unreadable lines, {time.time() - t0:.1f} s")
    return n


def _mark_converted(db, run_dir, run):
    try:
        st = json.load(open(os.path.join(run_dir, "parquet", "_state.json")))
    except (OSError, ValueError):
        return
    for c, info in st.get("chunks", {}).items():
        lo, hi = info["ids"]
        db.execute("UPDATE games SET parquet = 1 WHERE id >= ? AND id < ?", (lo, hi))


def lineage(run_dir, gid):
    """[(id, parent, score, ops)] from game gid back to its first ancestor."""
    db = sqlite3.connect(f"file:{path_of(run_dir)}?mode=ro", uri=True)
    rows = db.execute("""WITH RECURSIVE up(id, parent, score, ops, depth) AS (
                SELECT id, parent, score, ops, 0 FROM games WHERE id = ?
                UNION ALL SELECT g.id, g.parent, g.score, g.ops, up.depth + 1 FROM games g JOIN up ON g.id = up.parent)
            SELECT id, parent, score, ops FROM up ORDER BY depth""", (gid,)).fetchall()
    db.close()
    return rows
