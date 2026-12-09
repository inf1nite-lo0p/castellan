"""Tests of shctrain.store.

    .venv-store/bin/python -m unittest test_store -v       # everything
    python3 -m unittest test_store -v                      # the standard-library parts only (the rest skip)
"""
import gzip
import json
import os
import random
import shutil
import sqlite3
import tempfile
import unittest

from shctrain.store import index, logs

try:
    import duckdb  # noqa: F401
    import pyarrow  # noqa: F401
    HAVE = True
except ImportError:
    HAVE = False
need = unittest.skipUnless(HAVE, "needs the .venv-store packages (pyarrow, duckdb)")


def line(i, parent=None, score=(10.0, 1000, 20), cell=(1, 1, 1, 1), **kw):
    e = {"id": i, "parent": parent, "ops": ["add"], "key": f"k{i}", "score": list(score), "cell": list(cell),
         "summary": {"gold": score[1], "people": score[2], "peak": score[2], "checks": {"2400": [1, 2, 3]}},
         "refused": [], "genome": {"lanes": [[["build", 51, 10, 10]]], "timed": []}, "t": i * 0.5}
    e.update(kw)
    return e


def write_like_record(d, e, got=None):
    """What search.record does: the compact line, flushed, then the index call."""
    with open(os.path.join(d, "games.jsonl"), "a") as f:
        f.write(json.dumps(e, separators=(",", ":")) + "\n")
    index.add(d, e, got)


class Tmp(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp(prefix="store-test-")
        self.run = os.path.join(self.d, "run1")
        os.makedirs(self.run)

    def tearDown(self):
        index._open.clear()
        index._fails.clear()
        shutil.rmtree(self.d)


class TestIndex(Tmp):
    def test_add_points_at_the_line(self):
        for i in range(5):
            write_like_record(self.run, line(i, parent=i - 1 if i else None, score=(5.0 + i, 100 * i, i)),
                              "new" if i % 2 else None)
        db = sqlite3.connect(index.path_of(self.run))
        rows = db.execute("SELECT id, log_off, log_len, kept, kept_src, parent, score FROM games ORDER BY id").fetchall()
        self.assertEqual([r[0] for r in rows], list(range(5)))
        self.assertEqual([r[3] for r in rows], [0, 2, 0, 2, 0])
        for i, off, n, *_ in rows:
            self.assertEqual(logs.read_game_line(os.path.join(self.run, "games.jsonl"), off, n)["id"], i)
        self.assertEqual([x[0] for x in index.lineage(self.run, 4)], [4, 3, 2, 1, 0])

    def test_sync_fills_gaps_and_rebuild_matches(self):
        for i in range(6):
            e = line(i, cell=(i % 2, 0, 0, 0), score=(float(i), i, i))
            if i == 3:
                with open(os.path.join(self.run, "games.jsonl"), "a") as f:     # (a game the index missed)
                    f.write(json.dumps(e, separators=(",", ":")) + "\n")
            else:
                write_like_record(self.run, e, "new" if i < 2 else "better")
        live = dict(sqlite3.connect(index.path_of(self.run)).execute("SELECT id, log_off FROM games").fetchall())
        self.assertNotIn(3, live)
        index.sync(self.run, log=lambda *a: None)
        db = sqlite3.connect(index.path_of(self.run))
        self.assertEqual(db.execute("SELECT count(*) FROM games").fetchone()[0], 6)
        index.sync(self.run, rebuild=True, log=lambda *a: None)
        rows = dict(db.execute("SELECT id, log_off FROM games").fetchall())
        for i, off in live.items():
            self.assertEqual(rows[i], off)          # the live offsets are the true ones
        kept = [r[0] for r in db.execute("SELECT kept FROM games ORDER BY id")]
        self.assertEqual(kept, [2, 2, 1, 1, 1, 1])  # the archive replayed: every game beats its cell's last

    def test_failures_never_raise_past_three(self):
        e = line(0)
        os.makedirs(os.path.join(self.run, "index.sqlite"))     # (a directory: sqlite cannot open it)
        n = 0
        for _ in range(5):
            try:
                index.add(self.run, e, None)
            except Exception:
                n += 1
        self.assertEqual(n, 3)                      # then it stops trying, silently


class TestLogs(Tmp):
    def test_unfinished_and_glued_lines(self):
        p = os.path.join(self.run, "games.jsonl")
        a, b, c = (json.dumps(line(i), separators=(",", ":")) for i in range(3))
        with open(p, "w") as f:
            f.write(a + "\n" + b[:40] + c + "\n" + '{"id":3,"par')        # cut-off game 1, glued to 2; 3 unfinished
        got = [(e["id"] if e else None) for _, _, e, _ in logs.iter_games(p)]
        self.assertEqual(got, [0, 2])
        for off, n, e, raw in logs.iter_games(p):
            self.assertEqual(logs.read_game_line(p, off, n), e)

    def test_frames_after_a_crash(self):
        from shctrain.store import synth
        synth.write_run(self.run, 70, buildings=4, units=3, cut=55)
        with self.assertRaises(Exception):          # what a plain reader does: it stops at the cut
            for _ in gzip.open(os.path.join(self.run, "frames.jsonl.gz"), "rt"):
                pass
        fr = logs.Frames(os.path.join(self.run, "frames.jsonl.gz"))
        good = []
        for i, raw in fr.upto(10 ** 9):
            try:
                good.append(json.loads(raw)["id"])
            except ValueError:
                pass                                # (the cut-off line, with what the decoder made of what follows)
        self.assertEqual(fr.cuts, 1)
        self.assertTrue(set(range(70)) - set(good) <= {54, 55})         # only what was not flushed is lost
        self.assertEqual(good[-1], 69)

    def test_frames_forward_reading(self):
        from shctrain.store import synth
        synth.write_run(self.run, 30, buildings=3, units=2)
        fr = logs.Frames(os.path.join(self.run, "frames.jsonl.gz"))
        self.assertEqual([i for i, _ in fr.upto(10)], list(range(10)))
        self.assertEqual(fr.peek_id(), 10)
        self.assertEqual([i for i, _ in fr.upto(30)], list(range(10, 30)))
        self.assertIsNone(fr.peek_id())


@need
class TestConvert(Tmp):
    def convert(self, final=True, **kw):
        from shctrain.store import convert as C
        conv = C.Converter(self.run, log=lambda *a: None, **kw)
        return conv, conv.run_once(final=final)

    def all_lines(self):
        lines = {}
        for _, _, e, _ in logs.iter_games(os.path.join(self.run, "games.jsonl")):
            lines[e["id"]] = e
        frames = {}
        for i, raw in logs.Frames(os.path.join(self.run, "frames.jsonl.gz")).upto(10 ** 9):
            try:
                frames[i] = json.loads(raw)
            except ValueError:
                pass
        return lines, frames

    def assert_lossless(self):
        from shctrain.store import api, convert as C
        lines, frames = self.all_lines()
        for i in lines:
            g = api.game(self.run, i)
            self.assertEqual(g["source"], "parquet")
            self.assertEqual(C.canon(g["line"]), C.canon(lines[i]), f"game {i} line")
            self.assertEqual(C.canon(g["frames"]) if g["frames"] else None,
                             C.canon(frames[i]) if i in frames else None, f"game {i} frames")

    def test_round_trip_chunks_idempotent(self):
        from shctrain.store import synth
        synth.write_run(self.run, 45, buildings=6, units=5, cut=30)
        conv, done = self.convert(chunk=16)
        self.assertEqual(done, [0, 1, 2])
        self.assertEqual(conv.st["chunks"]["2"]["games"], 13)
        self.assert_lossless()
        _, again = self.convert()
        self.assertEqual(again, [])                 # nothing to do the second time

    def test_crash_mid_chunk_is_redone(self):
        from shctrain.store import synth, convert as C
        synth.write_run(self.run, 40, buildings=4, units=3)
        conv, _ = self.convert(chunk=20)
        st = json.load(open(os.path.join(self.run, "parquet", "_state.json")))
        del st["chunks"]["1"]                       # as if the process died before marking chunk 1 done
        C.save_state(os.path.join(self.run, "parquet"), st)
        open(os.path.join(self.run, "parquet", "works", ".chunk-000001.parquet.tmp"), "w").write("half")
        conv, done = self.convert()
        self.assertEqual(done, [1])
        self.assertFalse(any(fn.endswith(".tmp") for _, _, fs in os.walk(self.run) for fn in fs))
        self.assert_lossless()

    def test_partial_chunk_grows(self):
        from shctrain.store import synth
        synth.write_run(self.run, 10, buildings=3, units=2, seed=1)
        self.convert(chunk=100)
        synth.write_run(self.run, 5, buildings=3, units=2, seed=2, start=10)
        conv, done = self.convert()
        self.assertEqual(done, [0])
        self.assertEqual(conv.st["chunks"]["0"]["games"], 15)
        self.assert_lossless()

    def test_waits_for_frames_and_quiet(self):
        from shctrain.store import synth
        synth.write_run(self.run, 30, buildings=3, units=2)
        _, done = self.convert(final=False, chunk=10)
        self.assertEqual(done, [])                  # just written: not quiet, and no chunk is 100 games behind
        _, done = self.convert(final=True)
        self.assertEqual(done, [0, 1, 2])

    def test_odd_values_kept_exactly(self):
        e0 = line(0, extra_field={"a": [1, 2]}, twice=True, win=None)
        e1 = line(1, parent=0, cell=[1, 2.5], ops="x")      # values that fit no typed column
        e1.pop("t")
        f0 = {"id": 0, "new_top": [1, 2], "trace": [[0, "tax 3", True, None, None], [5, "build 1 2 3", False, 1, "no", "more"]],
              "checks": {"2400": {"gold": 1.5, "people": 3, "housing": None, "stock": {"wood": 3, "odd": None},
                                  "idle": [[1, 2, 3], [4, 5]], "ledger": {"wood": {"start": 1, "made": 2, "new": 7}},
                                  "work_speed": None, "popularity": {"food": -2, "tax": None, "new": 3}, "trees": 9}},
              "frames": {"2400": {"works": [[3, 1, 2, "wood", 1, 1, 0, 0, "", 0, 1, 1, 0, 2, 99]],
                                  "detail": [[3, 1, 2, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1, 1, {"wood": 2}], {"odd": 1},
                                             [3, 1, 2, True, 0, 1, 0, 0, 0, 0, 0, 0, 1, 1, {}]],
                                  "workers": [[1] * 17, [2] * 16, [2.5] * 17], "legs": [],
                                  "animals": [[1, 2], [3, 4]]},
                         "4800": "not a dict"}}
        f1 = {"id": 1, "checks": {"2400": {"gold": 1}}, "frames": {}}
        with open(os.path.join(self.run, "games.jsonl"), "w") as f:
            for e in (e0, e1):
                f.write(json.dumps(e) + "\n")
        with gzip.open(os.path.join(self.run, "frames.jsonl.gz"), "wt") as f:
            for x in (f0, f1):
                f.write(json.dumps(x) + "\n")
        conv, done = self.convert()
        self.assertEqual(done, [0])
        self.assert_lossless()
        from shctrain.store import api
        ex = api.table("extra", run=self.run, as_="pandas")
        self.assertEqual(set(ex["key"].dropna()), {"new_top", "animals"})

    def test_api_queries(self):
        from shctrain.store import synth, api
        synth.write_run(self.run, 25, buildings=8, units=6)
        index.sync(self.run, rebuild=True, log=lambda *a: None)
        self.convert(chunk=10)
        g = api.games(self.run, where="people >= 0")
        self.assertEqual(len(g), 25)
        c = api.table("checks", run=self.run, where="tick = 7200", as_="pandas")
        self.assertEqual(len(c), 25)
        n = api.sql("SELECT count(*) FROM works w JOIN types t ON t.kind = w.kind WHERE t.type = 51", run=self.run).fetchall()[0][0]
        self.assertGreaterEqual(n, 0)
        lin = api.lineage(self.run, 24)
        self.assertEqual(lin[0][0], 24)
        self.assertIsNone(lin[-1][1])
        ss = list(api.samples(self.run, tables=("checks", "ledger", "works")))
        self.assertEqual(len(ss), 25 * 10)          # ticks 0, 2400, ..., 21600 -> next
        s = ss[1]
        self.assertEqual((s["tick"], s["next_tick"]), (2400, 4800))
        self.assertTrue(s["state"]["works"] and s["next"]["checks"])
        self.assertTrue(all(2400 <= a["tick"] < 4800 for a in s["actions"]))
        for name in ("timeline", "events", "prices", "taxes", "months", "inns", "campfire_open", "things",
                     "thing_visits", "whys", "saws", "prints", "traffic", "nature_series", "nature_huts", "animals"):
            self.assertGreater(len(api.table(name, run=self.run)), 0, name)
        rest = api.table("extra", run=self.run, where="key = 'economy'", as_="pandas")
        self.assertEqual(list(rest["taken"].iloc[0]), ["months", "inns"])
        idx = sqlite3.connect(index.path_of(self.run))
        self.assertEqual(idx.execute("SELECT count(*) FROM games WHERE parquet = 1").fetchone()[0], 25)

    def test_new_column_needs_no_migration(self):
        from shctrain.store import synth, api, schema as S
        synth.write_run(self.run, 20, buildings=3, units=2)
        from shctrain.store import convert as C
        conv = C.Converter(self.run, chunk=10, log=lambda *a: None)
        conv.todo(final=True)
        conv.convert_chunk(0, 0, 10, True, final=True)
        old = S.ROW_TABLES["legs"]["cols"]
        S.ROW_TABLES["legs"]["cols"] = old + [("newcol", "i32")]
        try:
            conv.convert_chunk(1, 10, 20, True, final=True)
            t = api.table("legs", run=self.run, columns=["id", "newcol"], as_="pandas")
        finally:
            S.ROW_TABLES["legs"]["cols"] = old
        self.assertEqual(sorted(set(t.id)), list(range(20)))     # both chunks, one with the column, one without
        self.assertTrue(t["newcol"].isna().all())               # (the rows have no value for it)


if __name__ == "__main__":
    unittest.main()
