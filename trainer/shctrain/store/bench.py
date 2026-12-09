"""Measurements of a converted run: bytes per game, conversion speed, query and lookup times.

    .venv-store/bin/python -m shctrain.store.bench RUN [--game ID]

Prints markdown (docs/data.md has the numbers of econ2 and of a synthetic run).
"""
import argparse
import json
import os
import statistics
import subprocess
import time

from shctrain.store import api, schema as S


def timed(fn, n=3):
    out, ts = None, []
    for _ in range(n):
        t0 = time.perf_counter()
        out = fn()
        ts.append(time.perf_counter() - t0)
    return statistics.median(ts), out


def gz_size(path):
    """Bytes of the file under gzip -6 (as a gzip'd log would be)."""
    p = subprocess.run(f"gzip -6 -c '{path}' | wc -c", shell=True, capture_output=True, text=True)
    return int(p.stdout.strip())


def raw_frames_size(path):
    """Bytes of the frames lines uncompressed (read as the converter reads them: past a cut-off stream)."""
    from shctrain.store.logs import Frames
    fr = Frames(path)
    n = sum(len(raw) + 1 for _, raw in fr.upto(1 << 62))
    fr.close()
    return n


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("run")
    ap.add_argument("--game", type=int, help="the game for the one-game questions (default: the best)")
    a = ap.parse_args()
    d = api.run_dir(a.run)
    st = json.load(open(os.path.join(d, "parquet", "_state.json")))
    n = sum(c["games"] for c in st["chunks"].values())
    nf = sum(c["with_frames"] for c in st["chunks"].values())
    secs = sum(c.get("secs", 0) for c in st["chunks"].values())
    print(f"## {os.path.basename(d)}: {n:,} games ({nf:,} with frames), {len(st['chunks'])} chunks of {st['chunk']:,}\n")
    print(f"Conversion: {secs:.1f} s of chunk work in all, {n / secs:.0f} games/s per process\n")
    gl = os.path.join(d, "games.jsonl")
    fl = os.path.join(d, "frames.jsonl.gz")
    print("| what | bytes per game |\n|---|---:|")
    raw_g = os.path.getsize(gl)
    print(f"| games.jsonl, raw | {raw_g / n:,.0f} |")
    print(f"| games.jsonl, gzip -6 | {gz_size(gl) / n:,.0f} |")
    if os.path.exists(fl):
        print(f"| frames.jsonl.gz, raw (uncompressed) | {raw_frames_size(fl) / max(nf, 1):,.0f} (per game with frames) |")
        print(f"| frames.jsonl.gz, as written | {os.path.getsize(fl) / max(nf, 1):,.0f} (per game with frames) |")
    total = 0
    rows = []
    for name in S.ALL_TABLES:
        fs = api.files(name, d)
        b = sum(os.path.getsize(f) for f in fs)
        if not b:
            continue
        import pyarrow.parquet as pq
        r = sum(pq.ParquetFile(f).metadata.num_rows for f in fs)
        total += b
        rows.append((name, b, r))
    for name, b, r in sorted(rows, key=lambda x: -x[1]):
        print(f"| parquet {name} ({r:,} rows) | {b / n:,.1f} |")
    print(f"| **parquet, all tables** | **{total / n:,.0f}** |")
    idx = os.path.join(d, "index.sqlite")
    if os.path.exists(idx):
        print(f"| index.sqlite | {os.path.getsize(idx) / n:,.0f} |")
    con = api.connect(d)
    gid = a.game
    if gid is None:
        gid = con.sql("SELECT id FROM games ORDER BY score DESC NULLS LAST LIMIT 1").fetchall()[0][0]
    qs = [
        ("games with >= 100 people at tick 7,200",
         "SELECT id, people FROM checks WHERE tick = 7200 AND people >= 100"),
        ("games with >= 60 people at tick 7,200",
         "SELECT id, people FROM checks WHERE tick = 7200 AND people >= 60"),
        (f"lineage of game {gid} (DuckDB, recursive over games)",
         f"""WITH RECURSIVE g AS MATERIALIZED (SELECT id, parent FROM games),
             up(id, parent, depth) AS (SELECT id, parent, 0 FROM g WHERE id = {gid}
             UNION ALL SELECT g.id, g.parent, up.depth + 1 FROM g JOIN up ON g.id = up.parent)
             SELECT * FROM up ORDER BY depth"""),
        (f"deliveries per woodcutter by distance to the nearest stockpile, game {gid}",
         f"""WITH w AS (SELECT x, y, delivered, trips FROM works WHERE id = {gid} AND tick = 24000
                       AND kind = (SELECT kind FROM types WHERE type = 51)),
                  s AS (SELECT x, y FROM steps WHERE id = {gid} AND op = 'build' AND type = 52)
             SELECT w.x, w.y, w.delivered, w.trips, round(min(sqrt((w.x - s.x)^2 + (w.y - s.y)^2)), 1) AS dist
             FROM w, s GROUP BY ALL ORDER BY dist"""),
        ("mean score by operator",
         "SELECT op, avg(score) AS mean, count(*) AS n FROM (SELECT unnest(ops) AS op, score FROM games) GROUP BY op ORDER BY mean DESC"),
        ("people at each checkpoint over all games (mean, max)",
         "SELECT tick, avg(people), max(people) FROM checks GROUP BY tick ORDER BY tick"),
    ]
    print("\n| question | rows | seconds (median of 3, warm) |\n|---|---:|---:|")
    for what, q in qs:
        try:
            t, out = timed(lambda: con.sql(q).fetchall())
            print(f"| {what} | {len(out):,} | {t:.3f} |")
        except Exception as err:
            print(f"| {what} | - | ({str(err).splitlines()[0][:80]}) |")
    t, lin = timed(lambda: api.lineage(d, gid))
    print(f"| lineage of game {gid} (SQLite index) | {len(lin)} | {t:.4f} |")
    t, _ = timed(lambda: api.game(d, gid))
    print(f"| open game {gid} whole (log line + frames line rebuilt from Parquet) | 1 | {t:.3f} |")
    t, _ = timed(lambda: api.index_db(d).execute("SELECT * FROM games WHERE id = ?", (gid,)).fetchall())
    print(f"| game {gid}'s index row (SQLite) | 1 | {t:.5f} |")
    t, _ = timed(lambda: api.table("games", run=d, where=f"id = {gid}"))
    print(f"| game {gid}'s games row (DuckDB over Parquet) | 1 | {t:.3f} |")


if __name__ == "__main__":
    main()
