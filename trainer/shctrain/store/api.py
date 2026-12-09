"""Reading the store: DuckDB over the Parquet files, the SQLite index for lookups.

    from shctrain import store
    store.table("checks", run="econ2", where="tick = 7200 AND people >= 100")   # pyarrow.Table
    store.games("econ2", where="score > 40", columns=["id", "score", "ops"])    # pandas.DataFrame
    store.sql("SELECT ... FROM games JOIN checks USING (run, id) ...")          # duckdb relation
    store.game("econ2", 1234)       # {"line": games.jsonl record, "frames": frames record or None, ...}
    store.lineage("econ2", 1234)    # [(id, parent, score, ops)] back to the first ancestor
    for s in store.samples("econ3", tables=("checks", "ledger", "works")): ...

`run` is a name under runs/train (or a run folder); None means every run there. Tables are read
over all chunk files of the runs with columns unioned by name, so chunks written before a column
was added read it as NULL. Only converted chunks are in the tables; `game` also finds games that
are only in the raw logs so far.
"""
import glob
import json
import os
import sqlite3

from shctrain.store import schema as S

HERE = os.path.dirname(os.path.abspath(__file__))
from ..paths import RUNS
TYPES = os.path.normpath(os.path.join(HERE, "..", "types.json"))


def run_dir(run):
    if os.path.isdir(run):
        return os.path.abspath(run)
    return os.path.join(RUNS, run)


def runs(root=RUNS):
    """Runs that have converted data."""
    return sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob(os.path.join(root, "*", "parquet")))


def files(name, run=None, root=RUNS):
    dirs = [run_dir(r) for r in ([run] if isinstance(run, str) else run)] if run else \
        [os.path.dirname(p) for p in glob.glob(os.path.join(root, "*", "parquet"))]
    out = []
    for d in dirs:
        out += sorted(glob.glob(os.path.join(d, "parquet", name, "*.parquet")))
    return out


def _source(name, run=None, root=RUNS):
    fs = files(name, run, root)
    if not fs:
        return None
    return "read_parquet([" + ", ".join("'" + f.replace("'", "''") + "'" for f in fs) + "], union_by_name = true)"


def connect(run=None, root=RUNS, threads=None):
    """A DuckDB connection with a view per table (over `run`, a list of runs, or all) and `types`
    (genome build type -> the game's building kind and name, from shctrain/types.json)."""
    import duckdb
    con = duckdb.connect()
    if threads:
        con.execute(f"SET threads = {int(threads)}")
    for name in S.ALL_TABLES:
        src = _source(name, run, root)
        if src:
            con.execute(f"CREATE VIEW {name} AS SELECT * FROM {src}")
    if os.path.exists(TYPES):
        t = json.load(open(TYPES))
        con.execute("CREATE TABLE types (type INTEGER, kind INTEGER, name VARCHAR, size INTEGER)")
        con.executemany("INSERT INTO types VALUES (?, ?, ?, ?)",
                        [(int(k), v.get("kind"), v.get("name"), v.get("size")) for k, v in t.items()])
    return con


def sql(query, run=None, root=RUNS):
    """A DuckDB relation for a query over the tables (.to_arrow_table(), .df(), .fetchall())."""
    return connect(run, root).sql(query)


def table(name, run=None, columns=None, where=None, as_="arrow", root=RUNS, limit=None):
    """One table (over `run` or all runs) as a pyarrow.Table (as_="arrow") or pandas.DataFrame ("pandas")."""
    import duckdb
    src = _source(name, run, root)
    if src is None:
        raise LookupError(f"no converted {name!r} files for run {run!r}")
    cols = ", ".join(f'"{c}"' for c in columns) if columns else "*"
    q = f"SELECT {cols} FROM {src}" + (f" WHERE {where}" if where else "") + (f" LIMIT {int(limit)}" if limit else "")
    rel = duckdb.connect().sql(q)
    return rel.df() if as_ == "pandas" else rel.to_arrow_table()


def games(run=None, where=None, columns=None, as_="pandas", root=RUNS):
    """The games table (one row a game; the big JSON columns are left out unless asked for)."""
    if columns is None:
        columns = [c for c, t in S.GAMES if t != "json" or c == "genome_json"]
    return table("games", run, columns, where, as_, root)


def index_db(run):
    """The run's SQLite index, read-only."""
    from shctrain.store import index
    return sqlite3.connect(f"file:{index.path_of(run_dir(run))}?mode=ro", uri=True)


def lineage(run, gid):
    """[(id, parent, score, ops)] from game gid back to its first ancestor (from the index)."""
    from shctrain.store import index
    return index.lineage(run_dir(run), gid)


def children(run, gid):
    db = index_db(run)
    try:
        return db.execute("SELECT id, score, ops FROM games WHERE parent = ? ORDER BY id", (gid,)).fetchall()
    finally:
        db.close()


def _state(d):
    try:
        return json.load(open(os.path.join(d, "parquet", "_state.json")))
    except (OSError, ValueError):
        return None


def game(run, gid, rows=False):
    """Everything of one game: {"source": "parquet" or "raw", "line": its games.jsonl record,
    "frames": its frames.jsonl.gz record (None if it has none), "rows": {table: [row dicts]}
    (with rows=True and from Parquet)}."""
    from shctrain.store import convert as C, logs
    d = run_dir(run)
    st = _state(d)
    if st:
        c = gid // st["chunk"]
        info = st["chunks"].get(str(c))
        if info and info["first"] <= gid <= info["last"]:
            r = C.read_chunk_rows(os.path.join(d, "parquet"), c, [gid])[gid]
            if r.get("games"):
                g = r["games"][0]
                out = {"source": "parquet", "line": C.rebuild_line(g),
                       "frames": C.rebuild_frames(g, r) if g["frames_layout"] else None}
                if rows:
                    out["rows"] = r
                return out
    # Not converted yet: the raw logs (the index says where the line is; else a scan).
    line = None
    try:
        db = index_db(d)
        hit = db.execute("SELECT log_off, log_len FROM games WHERE id = ?", (gid,)).fetchone()
        db.close()
        if hit and hit[0] is not None:
            line = logs.read_game_line(os.path.join(d, "games.jsonl"), *hit)
            if line.get("id") != gid:
                line = None
    except sqlite3.Error:
        pass
    if line is None:
        for _, _, e, _ in logs.iter_games(os.path.join(d, "games.jsonl")):
            if e and e.get("id") == gid:
                line = e
                break
    if line is None:
        raise KeyError(f"no game {gid} in {d}")
    fr = logs.Frames(os.path.join(d, "frames.jsonl.gz"))
    frames = None
    for i, raw in fr.upto(gid + 1):
        if i == gid:
            try:
                frames = json.loads(raw)
            except ValueError:
                frames = None
    fr.close()
    return {"source": "raw", "line": line, "frames": frames}


def samples(run, where=None, tables=("checks", "ledger"), src="frames", root=RUNS):
    """Training samples: for each game and each checkpoint t but the last, a dict
        {"run", "id", "tick": t, "next_tick": t2,
         "state": {table: [row dicts at t]}, "actions": [trace rows with t <= tick < t2],
         "next": {table: [row dicts at t2]}}
    `tables`: checkpoint tables for the state (checks, ledger, idle, works, detail, workers, legs).
    The first sample of a game starts at tick 0 with an empty state. (Whether a checkpoint's
    snapshot is taken before or after the steps of its own tick is the agent's order; here those
    steps count as actions after it.)
    `where`: a condition on the games table (e.g. "score > 30"). Read a chunk file at a time."""
    import duckdb
    con = duckdb.connect()
    dirs = [run_dir(r) for r in ([run] if isinstance(run, str) else run)] if run else \
        [os.path.dirname(p) for p in glob.glob(os.path.join(root, "*", "parquet"))]
    for d in dirs:
        st = _state(d)
        if not st:
            continue
        for c in sorted(int(k) for k in st["chunks"]):
            gpath = os.path.join(d, "parquet", "games", f"chunk-{c:06d}.parquet")
            ids = [r[0] for r in con.execute(
                f"SELECT id FROM read_parquet('{gpath}')" + (f" WHERE {where}" if where else "") + " ORDER BY id").fetchall()]
            if not ids:
                continue
            con.execute("CREATE OR REPLACE TEMP TABLE pick AS SELECT unnest(?) AS id", [ids])
            by = {}
            for name in tables:
                p = os.path.join(d, "parquet", name, f"chunk-{c:06d}.parquet")
                if not os.path.exists(p):
                    continue
                cond = " AND src = 'frames'" if name == "checks" and src else ""
                q = f"SELECT * FROM read_parquet('{p}') WHERE id IN (SELECT id FROM pick){cond}"
                for r in con.sql(q).to_arrow_table().to_pylist():
                    by.setdefault(r["id"], {}).setdefault(r["tick"], {}).setdefault(name, []).append(r)
            acts = {}
            p = os.path.join(d, "parquet", "trace", f"chunk-{c:06d}.parquet")
            if os.path.exists(p):
                for r in con.sql(f"SELECT * FROM read_parquet('{p}') WHERE id IN (SELECT id FROM pick) ORDER BY id, seq").to_arrow_table().to_pylist():
                    acts.setdefault(r["id"], []).append(r)
            for gid in ids:
                # (tick 0: the start, an empty state; its actions are the plan's first steps)
                ticks = [0] + sorted(t for t in by.get(gid, {}) if t is not None and t > 0)
                by.setdefault(gid, {}).setdefault(0, {})
                steps = acts.get(gid, [])
                for t, t2 in zip(ticks, ticks[1:]):
                    yield {"run": os.path.basename(d), "id": gid, "tick": t, "next_tick": t2,
                           "state": by[gid][t], "actions": [a for a in steps if a["tick"] is not None and t <= a["tick"] < t2],
                           "next": by[gid][t2]}
