"""Raw logs -> Parquet, a chunk of game ids at a time; idempotent, resumable, verified.

runs/train/RUN/parquet/TABLE/chunk-NNNNNN.parquet holds the games with ids in
[N * chunk, (N + 1) * chunk) (zstd, row groups of `group` games, sorted by id). A chunk is
converted when it is finished: the log has a game past its end and so has the frames file (or
the run has been idle `idle` seconds, or --final). Each table is written to a hidden .tmp file,
read back and checked (row counts against the counts taken from the source while reading it; a
sample of games rebuilt from the Parquet files and compared, as canonical JSON with a SHA-256,
with the source lines read again from disk), and only then renamed into place and the chunk
marked done in parquet/_state.json (written whole, atomically). A crash at any point leaves
either the old state or the new: .tmp files are removed and the chunk is done again.
"""
import gc
import hashlib
import json
import os
import time
from itertools import chain, repeat
from operator import itemgetter

import numpy as np
import pyarrow as pa
import pyarrow.compute as pc
import pyarrow.parquet as pq

from shctrain.store import schema as S
from shctrain.store.logs import Frames, iter_games

I32 = (-2 ** 31, 2 ** 31 - 1)
ARROW = {"i32": pa.int32(), "i64": pa.int64(), "f64": pa.float64(), "str": pa.string(), "bool": pa.bool_(),
         "json": pa.string(), "any": pa.string(), "list<str>": pa.list_(pa.string()), "list<i32>": pa.list_(pa.int32()),
         "map<str,i32>": pa.map_(pa.string(), pa.int32())}


def arrow_schema(name):
    return pa.schema([(c, ARROW[t]) for c, t in S.columns(name)])


def dumps(x):
    return json.dumps(x, separators=(",", ":"), ensure_ascii=False)


def canon(x):
    """A value as canonical JSON text (sorted keys; a float that is whole as an int)."""
    def norm(v):
        if isinstance(v, float) and v.is_integer():
            return int(v)
        if isinstance(v, dict):
            return {str(k): norm(w) for k, w in v.items()}
        if isinstance(v, (list, tuple)):
            return [norm(w) for w in v]
        return v
    return json.dumps(norm(x), sort_keys=True, separators=(",", ":"))


def sha(x):
    return hashlib.sha256(canon(x).encode()).hexdigest()


# --- type checks for the slow path (a value that does not fit its column) ---
def _ok(v, t):
    if v is None:
        return True
    if t == "i32":
        return type(v) is int and I32[0] <= v <= I32[1]
    if t == "i64":
        return type(v) is int
    if t == "f64":
        return type(v) in (int, float)
    if t == "str":
        return type(v) is str
    if t == "bool":
        return type(v) is bool
    if t == "map<str,i32>":
        return type(v) is dict and all(type(k) is str and type(n) is int and I32[0] <= n <= I32[1] for k, n in v.items())
    return True


def _col(values, t):
    """An Arrow array for a column, or None when a value does not fit (the caller goes row by row)."""
    try:
        if t == "i32" or t == "i64":
            a = pa.array(values)
            if not (pa.types.is_integer(a.type) or pa.types.is_null(a.type)):
                return None
            return a.cast(ARROW[t])             # (safe: overflow raises)
        if t == "f64":
            a = pa.array(values)
            if not (pa.types.is_integer(a.type) or pa.types.is_floating(a.type) or pa.types.is_null(a.type)):
                return None
            return a.cast(pa.float64())
        if t == "any":
            return pa.array([None if v is None else dumps(v) for v in values], pa.string())
        if t == "map<str,i32>":
            items = []
            for v in values:
                if not v:
                    items.append(None if v is None else [] if type(v) is dict else 0)
                    if items[-1] == 0:
                        return None
                    continue
                if type(v) is not dict or not _ok(v, t):
                    return None
                items.append(list(v.items()))
            return pa.array(items, ARROW[t])
        return pa.array(values, ARROW[t])
    except (pa.ArrowInvalid, pa.ArrowTypeError, OverflowError):
        return None


class RowBuffer:
    """Rows of one row table (S.ROW_TABLES) for the games buffered so far: kept as the log's own
    lists, a segment per (game, tick), and turned into columns at flush."""

    def __init__(self, name):
        self.name = name
        spec = S.ROW_TABLES[name]
        self.vcols = spec["cols"]
        self.nv = len(self.vcols)
        self.derived = spec.get("derived", [])
        allc = S.row_columns(name)
        self.keys = [c for c, _ in allc][:len(allc) - self.nv - len(self.derived) - 3]   # run, id[, tick], seq
        self.types = dict(allc)
        self.segs = []          # (key tuple without run and seq, rows)
        self.all_int = all(t in ("i32", "i64") for _, t in self.vcols)
        self.n = 0

    def _fast(self, rows):
        """All columns at C speed when every row is a list of the spec's width and every value fits
        its type; None otherwise (the general path then sorts it out row by row)."""
        if set(map(type, rows)) != {list} or set(map(len, rows)) != {self.nv}:
            return None
        ints = [k for k, (_, t) in enumerate(self.vcols) if t in ("i32", "i64")]
        out = [None] * self.nv
        if ints:
            part = rows if len(ints) == self.nv else list(map(itemgetter(*ints), rows)) if len(ints) > 1 else \
                [[v] for v in map(itemgetter(ints[0]), rows)]
            got = self._numeric(part, [self.vcols[k] for k in ints])
            if got is None:
                return None
            for k, a in zip(ints, got):
                out[k] = a
        for k, (_, t) in enumerate(self.vcols):
            if out[k] is None:
                out[k] = _col(list(map(itemgetter(k), rows)), t)
                if out[k] is None:
                    return None
        return out

    def _numeric(self, rows, vcols=None):
        """Columns of a table of whole numbers in one go (C speed), or None when the rows are not all
        lists of nv integers that fit (then the general path sorts it out)."""
        try:
            a = pa.array(rows)
        except (pa.ArrowInvalid, pa.ArrowTypeError, OverflowError):
            return None
        if not (pa.types.is_list(a.type) and pa.types.is_integer(a.type.value_type)) or a.null_count:
            return None
        vcols = vcols or self.vcols
        nv = len(vcols)
        lens = pc.list_value_length(a)
        if pc.min(lens).as_py() != nv or pc.max(lens).as_py() != nv:
            return None
        flat = a.flatten()
        if flat.null_count:
            return None
        v = flat.to_numpy().reshape(-1, nv)
        small = v.min() >= I32[0] and v.max() <= I32[1]
        if not small and any(t == "i32" for _, t in vcols):
            return None
        v32 = v.astype(np.int32) if small else v
        return [pa.array(np.ascontiguousarray((v32 if t == "i32" else v)[:, k])) for k, (_, t) in enumerate(vcols)]

    def add(self, key, rows):
        """key: (run, id[, tick]); rows: the log's list of rows."""
        self.segs.append((key[1:], rows))
        self.n += len(rows)
        return len(rows)

    def __len__(self):
        return self.n

    def _derive(self, cols):
        if self.derived:        # trace: the command's first word
            cols["verb"] = pc.list_element(pc.split_pattern(cols["cmd"], " ", max_splits=1), 0)

    def table(self, run):
        n, nv = self.n, self.nv
        rows = list(chain.from_iterable(r for _, r in self.segs))
        cols = {"run": pa.array([run] * n, pa.string())}
        nk = len(self.keys) - 2         # key fields besides run and seq
        lens = np.fromiter((len(r) for _, r in self.segs), np.int64, len(self.segs))
        for k in range(nk):
            kv = pa.array([key[k] for key, _ in self.segs], ARROW[self.types[self.keys[1 + k]]])
            cols[self.keys[1 + k]] = pc.take(kv, pa.array(np.repeat(np.arange(len(self.segs)), lens)))
        starts = np.cumsum(lens) - lens
        cols["seq"] = pa.array((np.arange(n) - np.repeat(starts, lens)).astype(np.int32))
        width = more = raw = None
        fast = self._fast(rows) if n else None
        if fast is not None:
            for (cname, _), arr in zip(self.vcols, fast):
                cols[cname] = arr
            cols["width"] = pa.array(np.full(n, nv, np.int32))
            cols["more_json"] = pa.nulls(n, pa.string())
            cols["raw_json"] = pa.nulls(n, pa.string())
            self._derive(cols)
            self.segs, self.n = [], 0
            return pa.table(cols, schema=arrow_schema(self.name))
        if n and set(map(type, rows)) == {list} and set(map(len, rows)) == {nv}:
            vals = [list(c) for c in zip(*rows)]           # (the usual case: all rows as the spec says)
        else:
            vals = [[None] * n for _ in range(nv)]
            width, more, raw = [None] * n, [None] * n, [None] * n
            for j, r in enumerate(rows):
                if type(r) is not list:
                    raw[j] = dumps(r)
                    continue
                width[j] = len(r)
                for c in range(min(nv, len(r))):
                    vals[c][j] = r[c]
                if len(r) > nv:
                    more[j] = dumps(r[nv:])
        arrays = [_col(vals[c], t) for c, (_, t) in enumerate(self.vcols)]
        if any(a is None for a in arrays):
            # A value of the wrong type somewhere: such rows are kept whole in raw_json.
            if width is None:
                width, more, raw = [nv] * n, [None] * n, [None] * n
            for j in range(n):
                if raw[j] is None and not all(_ok(vals[c][j], t) for c, (_, t) in enumerate(self.vcols)):
                    raw[j] = dumps(rows[j])
                    width[j] = more[j] = None
                    for c in range(nv):
                        vals[c][j] = None
            arrays = [_col(vals[c], t) for c, (_, t) in enumerate(self.vcols)]
        for (cname, _), a in zip(self.vcols, arrays):
            cols[cname] = a
        self._derive(cols)
        cols["width"] = pa.array(width, pa.int32()) if width is not None else pa.array(repeat(nv, n), pa.int32())
        cols["more_json"] = pa.array(more, pa.string()) if more is not None else pa.nulls(n, pa.string())
        cols["raw_json"] = pa.array(raw, pa.string()) if raw is not None else pa.nulls(n, pa.string())
        self.segs, self.n = [], 0
        return pa.table(cols, schema=arrow_schema(self.name))


class Buffer:
    """Rows of a hand-built table: a list of tuples in the table's column order."""

    def __init__(self, name):
        self.name = name
        self.cols = S.columns(name)
        self.rows = []

    def __len__(self):
        return len(self.rows)

    def table(self, run=None):
        cols = list(zip(*self.rows)) if self.rows else [[] for _ in self.cols]
        arrays = []
        for (c, t), v in zip(self.cols, cols):
            a = _col(list(v), t)
            if a is None:
                raise ValueError(f"table {self.name}: column {c} has a value that is not {t}")
            arrays.append(a)
        self.rows = []
        return pa.Table.from_arrays(arrays, schema=arrow_schema(self.name))


def _i(v):
    """An int for a typed column, or None (the exact value stays in the JSON columns)."""
    return v if type(v) is int and I32[0] <= v <= I32[1] else None


def _f(v):
    return float(v) if type(v) in (int, float) else None


def _js(e, k):
    return dumps(e[k]) if k in e else None


STEP_FIELDS = {     # op -> which of type, x, y, what, n, mode its arguments are (genome.py)
    "build": ("type", "x", "y"), "delete": ("type", "x", "y"), "choose": ("type", "x", "y", "n"),
    "tax": ("n",), "rations": ("n",), "market": ("mode", "what", "n"), "sleep": ("type", "n"),
    "wait": ("what", "n", "mode"),
}
STEP_TYPES = {"type": _i, "x": _i, "y": _i, "n": _i, "what": lambda v: v if type(v) is str else None,
              "mode": lambda v: v if type(v) is str else None}


def step_row(run, gid, part, idx, pos, tick, s, every=None, times=None):
    f = dict.fromkeys(("type", "x", "y", "what", "n", "mode"))
    op = s[0] if isinstance(s, list) and s and type(s[0]) is str else None
    if op in STEP_FIELDS:
        for name, v in zip(STEP_FIELDS[op], s[1:]):
            f[name] = STEP_TYPES[name](v)
    # step_json only when the typed columns do not give the step back exactly (the genome itself is
    # in games.genome_json either way).
    same = op in STEP_FIELDS and (len(s) == 1 + len(STEP_FIELDS[op]) or (op == "wait" and len(s) == 3)) and \
        s == [op] + [f[name] for name in STEP_FIELDS[op]][:len(s) - 1] and not any(type(v) is bool for v in s)
    return (run, gid, part, idx, pos, _i(tick), op, f["type"], f["x"], f["y"], f["what"], f["n"], f["mode"],
            _i(every), _i(times), None if same else dumps(s))


class Chunk:
    """The tables of one chunk being written: buffers, writers to .tmp files, counts, samples."""

    def __init__(self, out, run, chunk, lo, hi, group=200, level=3):
        self.out, self.run, self.chunk, self.lo, self.hi = out, run, chunk, lo, hi
        self.group, self.level = group, level
        self.bufs = {n: RowBuffer(n) for n in S.ROW_TABLES}
        for n in ("games", "checks", "ledger", "steps", "extra"):
            self.bufs[n] = Buffer(n)
        self.writers = {}
        self.counts = {n: 0 for n in S.CHUNK_TABLES}
        self.games = 0
        self.with_frames = 0
        self.frames_bad = 0
        self.flushes = 0
        self.ids = []
        self.pending = 0
        self.samples = {}           # id -> (sha of games line, sha of frames line or None)
        self.first_off = self.end_off = None
        self.src_sha = hashlib.sha256()     # of the chunk's games.jsonl lines, as on disk

    def tmp(self, name):
        d = os.path.join(self.out, name)
        os.makedirs(d, exist_ok=True)
        return os.path.join(d, f".chunk-{self.chunk:06d}.parquet.tmp")

    def final(self, name):
        return os.path.join(self.out, name, f"chunk-{self.chunk:06d}.parquet")

    # --- one game ---
    def add(self, off, length, e, raw, frames, sample=False):
        run, gid = self.run, e["id"]
        if self.first_off is None:
            self.first_off = off
        self.end_off = off + length
        self.src_sha.update(raw)
        self.src_sha.update(b"\n")
        self.games += 1
        self.ids.append(gid)
        f = None
        if frames is not None:
            try:
                f = json.loads(frames)
            except ValueError:          # (a line cut by a crash, with what the decoder made of the bytes after it)
                self.frames_bad += 1
            if not isinstance(f, dict):
                f = None
            else:
                self.with_frames += 1
        s = e.get("summary") if isinstance(e.get("summary"), dict) else {}
        score = e.get("score") if isinstance(e.get("score"), list) else []
        gold, people = (score[-2:] if len(score) >= 2 else (s.get("gold"), s.get("people")))
        known = set(S.GAME_KEYS)
        extra = {k: v for k, v in e.items() if k not in known}
        fits = {"id": type(gid) is int, "parent": e.get("parent") is None or type(e.get("parent")) is int,
                "key": e.get("key") is None or type(e.get("key")) is str, "t": e.get("t") is None or type(e.get("t")) in (int, float),
                "twice": e.get("twice") is None or type(e.get("twice")) is bool,
                "ops": e.get("ops") is None or (isinstance(e["ops"], list) and all(type(o) is str for o in e["ops"])),
                "cell": e.get("cell") is None or (isinstance(e["cell"], list) and all(_i(c) is not None for c in e["cell"]))}
        exact = {k: e[k] for k, ok in fits.items() if not ok and k in e}
        if exact:
            extra["__exact"] = exact
        missing = [k for k in S.GAME_KEYS if k not in e]
        cell = e.get("cell")
        cell = cell if isinstance(cell, list) and all(_i(c) is not None for c in cell) else None
        ops = e.get("ops")
        ops = ops if isinstance(ops, list) and all(type(o) is str for o in ops) else None
        layout = None
        if f is not None:
            layout = {"keys": list(f), "checks": list(f.get("checks") or {}) if isinstance(f.get("checks"), dict) else None,
                      "frames": {t: list(v) for t, v in f["frames"].items() if isinstance(v, dict)}
                      if isinstance(f.get("frames"), dict) else None}
        self.bufs["games"].rows.append((
            run, gid, self.chunk, e.get("parent") if type(e.get("parent")) is int else None, e.get("key") if type(e.get("key")) is str else None,
            _f(score[0]) if len(score) >= 3 else None, _i(gold), _i(people), _i(s.get("peak")),
            cell, ops, len(ops) if ops is not None else None, _f(e.get("t")),
            e["twice"] if type(e.get("twice")) is bool else None,
            _i(s.get("failed")), _i(s.get("steps")), _f(s.get("secs")), _i(s.get("pid")), _i(s.get("kinds")), _i(s.get("goods")),
            len(e["refused"]) if isinstance(e.get("refused"), list) else None, f is not None, off, length,
            _js(e, "score"), _js(e, "summary"), _js(e, "refused"), _js(e, "genome"), _js(e, "diag"), _js(e, "arms"),
            _js(e, "win"), _js(e, "ran"), dumps(extra) if extra else None, missing,
            dumps(layout) if layout else None))
        self.counts["games"] += 1
        self._steps(gid, e.get("genome"))
        if f is not None:
            self._frames(gid, f)
        elif isinstance(s.get("checks"), dict):        # no frames: the town from the summary
            for t, v in s["checks"].items():
                v = v if isinstance(v, list) else [v]
                rest = v[3:]
                self.bufs["checks"].rows.append((run, gid, _i(_tick(t)), "summary", _i(_at(v, 0)), _i(_at(v, 1)), _i(_at(v, 2)), None,
                                                 *([None] * len(S.POPULARITY)), None, [], dumps({"rest": rest}) if rest else None))
                self.counts["checks"] += 1
        if sample:
            self.samples[gid] = (sha(e), sha(f) if f is not None else None)
        self.pending += 1
        if self.pending >= self.group:
            self.flush()

    def _steps(self, gid, g):
        if not isinstance(g, dict):
            return
        rows = self.bufs["steps"].rows
        n0 = len(rows)
        for li, lane in enumerate(g.get("lanes") or []):
            for pos, s in enumerate(lane if isinstance(lane, list) else []):
                rows.append(step_row(self.run, gid, "lane", li, pos, None, s))
        for pos, ts in enumerate(g.get("timed") or []):
            if isinstance(ts, list) and len(ts) == 2:
                rows.append(step_row(self.run, gid, "timed", None, pos, ts[0], ts[1]))
        for ri, r in enumerate(g.get("rules") or []):
            if not isinstance(r, dict):
                continue
            w = r.get("when") if isinstance(r.get("when"), list) else []
            rows.append((self.run, gid, "when", ri, None, None, "when", None, None, None,
                         w[0] if w and type(w[0]) is str else None, _i(w[1]) if len(w) > 1 else None,
                         w[2] if len(w) > 2 and type(w[2]) is str else None, _i(r.get("every")), _i(r.get("times")),
                         dumps(r.get("when"))))
            if rows[-1][10:13] == tuple((w + [None, None, None])[:3]) and 2 <= len(w) <= 3:
                rows[-1] = rows[-1][:15] + (None,)
            for pos, s in enumerate(r.get("do") or []):
                rows.append(step_row(self.run, gid, "rule", ri, pos, None, s, r.get("every"), r.get("times")))
        self.counts["steps"] += len(rows) - n0

    def _frames(self, gid, f):
        run, b = self.run, self.bufs
        self._scope("line", (run, gid), None, f, ("id", "checks", "frames"))
        for k in ("checks", "frames"):
            if k in f and not isinstance(f[k], dict):
                b["extra"].rows.append((run, gid, None, "line", k, dumps(f[k]), None))
                self.counts["extra"] += 1
        checks = f.get("checks")
        if isinstance(checks, dict):
            for t, c in checks.items():
                tick = _tick(t)
                if not isinstance(c, dict):
                    b["extra"].rows.append((run, gid, _i(tick), "check", None, dumps(c), None))
                    self.counts["extra"] += 1
                    continue
                pop = c.get("popularity")
                missing = [k for k in S.CHECK_KEYS if k not in c]
                ex = {k: v for k, v in c.items() if k not in S.CHECK_KEYS}
                pops = []
                if isinstance(pop, dict):
                    missing += ["popularity." + k for k in S.POPULARITY if k not in pop]
                    pex = {k: v for k, v in pop.items() if k not in S.POPULARITY}
                    for k in S.POPULARITY:
                        v = pop.get(k)
                        if v is not None and _i(v) is None:
                            pex[k] = v
                        pops.append(_i(v))
                    if pex:
                        ex["popularity"] = pex
                else:
                    pops = [None] * len(S.POPULARITY)
                    if "popularity" in c:
                        ex["popularity"] = pop
                for k in ("gold", "people", "housing", "work_speed"):
                    if c.get(k) is not None and _i(c[k]) is None:
                        ex.setdefault("exact", {})[k] = c[k]
                for k, ty in (("stock", dict), ("ledger", dict), ("idle", list)):
                    if k in c and not isinstance(c[k], ty):
                        ex[k] = c[k]
                idle = c.get("idle")
                b["checks"].rows.append((run, gid, _i(tick), "frames", _i(c.get("gold")), _i(c.get("people")), _i(c.get("housing")),
                                         _i(c.get("work_speed")), *pops, len(idle) if isinstance(idle, list) else None,
                                         missing, dumps(ex) if ex else None))
                self.counts["checks"] += 1
                if isinstance(c.get("idle"), list):
                    self.counts["idle"] += b["idle"].add((run, gid, _i(tick)), idle)
                self._ledger(gid, tick, c.get("stock"), c.get("ledger"))
        frames = f.get("frames")
        if isinstance(frames, dict):
            for t, fr in frames.items():
                tick = _tick(t)
                if not isinstance(fr, dict):
                    b["extra"].rows.append((run, gid, _i(tick), "frame", None, dumps(fr), None))
                    self.counts["extra"] += 1
                    continue
                self._scope("frame", (run, gid, _i(tick)), _i(tick), fr, ())

    def _scope(self, src, key, tick, d, skip):
        """The row tables of one place (a frames line, or one checkpoint's frames), and the rest to `extra`."""
        b, run, gid = self.bufs, self.run, key[1]
        specs = SCOPES[src]
        for k, v in d.items():
            if k in skip:
                continue
            sp = specs.get(k)
            if sp and len(sp) == 1 and sp[0][1] == [k]:
                if isinstance(v, list):
                    self.counts[sp[0][0]] += b[sp[0][0]].add(key, v)
                    continue
                sp = None
            if not sp:
                b["extra"].rows.append((run, gid, tick, src, k, dumps(v), None))
                self.counts["extra"] += 1
                continue
            rest, taken = v, []
            for name, path in sp:
                sub = _get(rest, path[1:])
                if isinstance(sub, list):
                    rest = _without(rest, path[1:])
                    taken.append(".".join(path[1:]))
                    self.counts[name] += b[name].add(key, sub)
            b["extra"].rows.append((run, gid, tick, src, k, dumps(rest), taken))
            self.counts["extra"] += 1

    def _ledger(self, gid, tick, stock, ledger):
        stock = stock if isinstance(stock, dict) else {}
        ledger = ledger if isinstance(ledger, dict) else {}
        rows = self.bufs["ledger"].rows
        for good in list(stock) + [g for g in ledger if g not in stock]:
            by = ledger.get(good)
            st = stock.get(good)
            ex = {}
            if good in stock and _i(st) is None:
                ex["stock"] = st
            vals = []
            if isinstance(by, dict):
                for col in S.LEDGER_COLS:
                    v = by.get(col)
                    if v is not None and _i(v) is None:
                        ex.setdefault("ledger", {})[col] = v
                    vals.append(_i(v))
                more = {k: v for k, v in by.items() if k not in S.LEDGER_COLS}
                if more:
                    ex.setdefault("ledger", {}).update(more)
                gone = [col for col in S.LEDGER_COLS if col not in by]
                if gone:
                    ex["absent"] = gone
            else:
                vals = [None] * len(S.LEDGER_COLS)
                if good in ledger:
                    ex["entry"] = by
            rows.append((self.run, gid, _i(tick), good, _i(st), isinstance(by, dict), *vals,
                         dumps(ex) if ex else None))
            self.counts["ledger"] += 1

    # --- writing ---
    def flush(self, last=False):
        """Write the buffered rows: the row tables every `group` games, the tables of a row or a few
        a game (PER_GAME) every 10 x `group` games, in larger row groups that compress better."""
        self.flushes += 1
        for name, buf in self.bufs.items():
            if name in PER_GAME and not last and self.flushes % 10:
                continue
            if not len(buf) and name in self.writers:
                continue
            t = buf.table(self.run)
            if name not in self.writers:
                level = max(self.level, 9) if name in JSON_HEAVY else self.level
                self.writers[name] = pq.ParquetWriter(self.tmp(name), t.schema, compression="zstd",
                                                      compression_level=level, write_statistics=True)
            if t.num_rows:
                self.writers[name].write_table(t, row_group_size=t.num_rows)
        self.pending = 0

    def close(self):
        self.flush(last=True)
        for w in self.writers.values():
            w.close()

    def abort(self):
        for w in self.writers.values():
            try:
                w.close()
            except Exception:
                pass
        for name in S.CHUNK_TABLES:
            try:
                os.remove(self.tmp(name))
            except OSError:
                pass


SCOPES = {src: S.scope(src) for src in ("line", "frame")}
PER_GAME = {"games", "steps", "checks", "ledger", "extra"}     # (flushed in larger row groups)
JSON_HEAVY = {"games", "extra"}                                # (zstd 9: their JSON text compresses much better)


def _get(node, path):
    for p in path:
        if not isinstance(node, dict) or p not in node:
            return None
        node = node[p]
    return node


def _without(node, path):
    """A copy of node (dicts along the path copied, nothing else) without the value at path."""
    node = dict(node)
    if len(path) == 1:
        del node[path[0]]
    else:
        node[path[0]] = _without(node[path[0]], path[1:])
    return node


def _put(node, path, value):
    for p in path[:-1]:
        node = node.setdefault(p, {})
    node[path[-1]] = value


def _tick(t):
    try:
        return int(t)
    except (TypeError, ValueError):
        return None


def _at(v, i):
    return v[i] if len(v) > i else None


# --- rebuilding a game from the Parquet files (verification, and api.game) ---
def _row_value(r, cols):
    if r["raw_json"] is not None:
        return json.loads(r["raw_json"])
    out = []
    for c, t in cols:
        v = r[c]
        if t == "map<str,i32>" and v is not None:
            v = dict(v)
        elif t == "any" and v is not None:
            v = json.loads(v)
        out.append(v)
    out = out[:r["width"]]
    if r["more_json"] is not None:
        out += json.loads(r["more_json"])
    return out


def rebuild_line(g):
    """The games.jsonl record from a games table row (a dict)."""
    e = {}
    missing = set(g["missing_keys"] or [])
    vals = {"id": g["id"], "parent": g["parent"], "ops": g["ops"], "key": g["key"],
            "score": None if g["score_json"] is None else json.loads(g["score_json"]), "cell": g["cell"], "t": g["t"],
            "twice": g["twice"]}
    for k in ("summary", "refused", "genome", "diag", "arms", "win", "ran"):
        if g[k + "_json"] is not None:
            vals[k] = json.loads(g[k + "_json"])
    for k in S.GAME_KEYS:
        if k in missing:
            continue
        e[k] = vals.get(k)
    if g["extra_json"]:
        ex = json.loads(g["extra_json"])
        e.update(ex.pop("__exact", {}))
        e.update(ex)
    return e


def _rows_of(rows, name, tick=None):
    rs = [r for r in rows.get(name, []) if tick is None or r["tick"] == tick]
    return [_row_value(r, S.ROW_TABLES[name]["cols"]) for r in sorted(rs, key=lambda r: r["seq"])]


def _rebuild_scope(src, d, keys, rows, tick):
    """Put one place back together: its single-path tables, then `extra` (with the paths taken)."""
    specs = SCOPES[src]
    for k in keys:
        sp = specs.get(k)
        if sp and len(sp) == 1 and sp[0][1] == [k]:
            d[k] = _rows_of(rows, sp[0][0], tick)
    for r in rows.get("extra", []):
        if r["src"] != src or r["key"] is None or (src == "frame" and r["tick"] != tick):
            continue
        if src == "line" and r["key"] in ("checks", "frames"):
            continue
        v = json.loads(r["json"])
        for p in r["taken"] or []:
            path = [r["key"]] + p.split(".")
            name = next(n for n, pp in specs[r["key"]] if pp == path)
            _put(v, path[1:], _rows_of(rows, name, tick))
        d[r["key"]] = v


def rebuild_frames(g, rows):
    """The frames.jsonl record of one game from its rows: rows[table] = list of row dicts."""
    layout = json.loads(g["frames_layout"])
    f = {k: None for k in layout["keys"]}
    f["id"] = g["id"]
    _rebuild_scope("line", f, [k for k in layout["keys"] if k not in ("id", "checks", "frames")], rows, None)
    if "checks" in layout["keys"] and layout["checks"] is not None:
        f["checks"] = _rebuild_checks(layout["checks"], rows)
    if "frames" in layout["keys"] and layout["frames"] is not None:
        f["frames"] = {}
        for t, keys in layout["frames"].items():
            fr = f["frames"][t] = {k: None for k in keys}
            _rebuild_scope("frame", fr, keys, rows, int(t))
    for r in rows.get("extra", []):
        if r["src"] == "frame" and r["key"] is None:            # (a checkpoint's frames that were not a dict)
            f["frames"][str(r["tick"])] = json.loads(r["json"])
        if r["src"] == "line" and r["key"] in ("checks", "frames"):     # (checks or frames that were not dicts)
            f[r["key"]] = json.loads(r["json"])
    return f


def _rebuild_checks(order, rows):
    out = {}
    checks = {r["tick"]: r for r in rows.get("checks", []) if r["src"] == "frames"}
    idle, ledger = {}, {}
    for r in rows.get("idle", []):
        idle.setdefault(r["tick"], []).append(r)
    for r in rows.get("ledger", []):
        ledger.setdefault(r["tick"], []).append(r)
    bad = {r["tick"]: json.loads(r["json"]) for r in rows.get("extra", []) if r["src"] == "check"}
    for t in order:
        tick = int(t)
        if tick in bad:
            out[t] = bad[tick]
            continue
        r = checks[tick]
        missing = set(r["missing_keys"] or [])
        ex = json.loads(r["extra_json"]) if r["extra_json"] else {}
        exact = ex.pop("exact", {})
        c = {}
        stock, led = {}, {}
        for lr in ledger.get(tick, []):
            lex = json.loads(lr["extra_json"]) if lr["extra_json"] else {}
            if lr["stock"] is not None or "stock" in lex:
                stock[lr["good"]] = lex.get("stock", lr["stock"])
            if lr["in_ledger"]:
                absent = set(lex.get("absent", []))
                by = {col: lr[col] for col in S.LEDGER_COLS if col not in absent}
                by.update(lex.get("ledger", {}))
                led[lr["good"]] = by
            elif "entry" in lex:
                led[lr["good"]] = lex["entry"]
        pop_ex = ex.pop("popularity", None)
        for k in S.CHECK_KEYS:
            if k in missing:
                continue
            if k in ("gold", "people", "housing", "work_speed"):
                c[k] = exact.get(k, r[k])
            elif k == "stock":
                c[k] = stock
            elif k == "ledger":
                c[k] = led
            elif k == "idle":
                c[k] = [_row_value(x, S.ROW_TABLES["idle"]["cols"]) for x in sorted(idle.get(tick, []), key=lambda x: x["seq"])]
            elif k == "popularity":
                if pop_ex is not None and not isinstance(pop_ex, dict):
                    c[k] = pop_ex
                    continue
                p = {}
                for pk in S.POPULARITY:
                    if "popularity." + pk not in missing:
                        p[pk] = r["pop_" + pk]
                p.update(pop_ex or {})
                c[k] = p
        c.update(ex)
        out[t] = c
    return out


# --- the run's state ---
def state_path(out):
    return os.path.join(out, "_state.json")


def load_state(out, chunk_size):
    try:
        st = json.load(open(state_path(out)))
    except (OSError, ValueError):
        st = {"format": S.FORMAT, "chunk": chunk_size, "chunks": {}, "offsets": {}}
    return st


def save_state(out, st):
    tmp = state_path(out) + ".tmp"
    with open(tmp, "w") as f:
        json.dump(st, f, indent=1)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, state_path(out))


def read_chunk_rows(out, chunk, ids, tmp=False):
    """{id: {table: [row dicts]}} for some games of a chunk, from its files (or its .tmp files)."""
    import pyarrow.compute as pc
    res = {i: {} for i in ids}
    for name in S.CHUNK_TABLES:
        p = os.path.join(out, name, (f".chunk-{chunk:06d}.parquet.tmp" if tmp else f"chunk-{chunk:06d}.parquet"))
        if not os.path.exists(p):
            continue
        t = pq.read_table(p, filters=[("id", "in", list(ids))])
        for r in t.to_pylist():
            res[r["id"]].setdefault(name, []).append(r)
    return res


def verify_chunk(out, chunk, info, games_path, tmp=False):
    """Row counts of every table against `info["rows"]`, and the sample games rebuilt and compared
    with their source lines read again from disk. Returns a list of problems ([] = good)."""
    problems = []
    for name, n in info["rows"].items():
        p = os.path.join(out, name, (f".chunk-{chunk:06d}.parquet.tmp" if tmp else f"chunk-{chunk:06d}.parquet"))
        got = pq.ParquetFile(p).metadata.num_rows if os.path.exists(p) else 0
        if got != n:
            problems.append(f"{name}: {got} rows, the source has {n}")
    sample = info["sample"]
    rows = read_chunk_rows(out, chunk, [int(i) for i in sample], tmp=tmp)
    for i, (want_line, want_frames) in sample.items():
        r = rows[int(i)]
        g = r.get("games", [None])[0]
        if g is None:
            problems.append(f"game {i}: not in the games table")
            continue
        # the source line read again from disk at its offset
        with open(games_path, "rb") as f:
            f.seek(g["log_off"])
            src = json.loads(f.read(g["log_len"]))
        if sha(src) != want_line:
            problems.append(f"game {i}: the log line at its offset is not the one converted")
        if sha(rebuild_line(g)) != want_line:
            problems.append(f"game {i}: the games row does not give back its log line")
        if want_frames is not None and sha(rebuild_frames(g, r)) != want_frames:
            problems.append(f"game {i}: the rows do not give back its frames line")
    return problems


def pick_sample(lo, hi, k=12):
    """Ids of a chunk to check: spread evenly, first and last included."""
    step = max(1, (hi - lo) // k)
    return set(range(lo, hi, step)) | {hi - 1}


class Converter:
    def __init__(self, run_dir, chunk=None, group=200, level=3, log=print, clean=True):
        self.dir = os.path.abspath(run_dir)
        self.run = os.path.basename(self.dir)
        self.out = os.path.join(self.dir, "parquet")
        os.makedirs(self.out, exist_ok=True)
        self.games_path = os.path.join(self.dir, "games.jsonl")
        self.frames_path = os.path.join(self.dir, "frames.jsonl.gz")
        self.st = load_state(self.out, chunk or S.CHUNK)
        if chunk and chunk != self.st["chunk"] and self.st["chunks"]:
            raise SystemExit(f"{self.out} was converted with chunks of {self.st['chunk']} games; remove "
                             f"parquet/ first to change it")
        self.st["chunk"] = chunk or self.st["chunk"]
        self.group, self.level, self.log = group, level, log
        self.frames = None
        self.stats = {"games": 0, "secs": 0.0}
        for root, _, files in (os.walk(self.out) if clean else []):     # what a crash left half-written
            for fn in files:
                if fn.endswith(".tmp"):
                    os.remove(os.path.join(root, fn))

    def scan(self):
        """Where each chunk's games begin in games.jsonl, the last id, and whether a line was bad."""
        size = self.st["chunk"]
        offs = self.st.setdefault("offsets", {})
        start = max([0] + [v for v in offs.values()])
        last_id, bad = None, 0
        known = {int(c) for c in offs}
        resume = self.st.get("scanned", 0)
        start = max(start, resume)
        for off, length, e, _ in iter_games(self.games_path, start):
            if e is None or not isinstance(e.get("id"), int):
                bad += 1
                continue
            c = e["id"] // size
            if c not in known:
                offs[str(c)] = off
                known.add(c)
            last_id = e["id"]
            self.st["scanned"] = off + length + 1
            self.st["last_id"] = max(self.st.get("last_id", -1), last_id)
        return self.st.get("last_id", -1), bad

    def idle_for(self):
        t = max(os.path.getmtime(p) for p in (self.games_path, self.frames_path) if os.path.exists(p))
        return time.time() - t

    def todo(self, final=False, idle=900):
        """Chunks ready to convert now: (chunk, lo, hi, full)."""
        if not os.path.exists(self.games_path):        # (archived, or nothing played yet)
            return []
        last, _ = self.scan()
        size = self.st["chunk"]
        if last < 0:
            return []
        quiet = final or self.idle_for() >= idle
        if self.frames is None:
            self.frames = Frames(self.frames_path)
        out = []
        for c in range((last // size) + 1):
            lo, hi = c * size, (c + 1) * size
            done = self.st["chunks"].get(str(c))
            full = last >= hi
            if done and done.get("format") == S.FORMAT and (done["full"] or done["last"] >= min(last, hi - 1)):
                continue
            if not quiet and (not full or last < hi + 100):    # (frames are flushed every 50 games)
                continue
            out.append((c, lo, hi, full))
        return out

    def convert_chunk(self, c, lo, hi, full, final=False, idle=900, commit=True):
        t0 = time.time()
        size = self.st["chunk"]
        if self.frames is None or self.frames.last >= lo:     # (only forward: start again for an earlier chunk)
            if self.frames is not None:
                self.frames.close()
            self.frames = Frames(self.frames_path)
        for _ in self.frames.upto(lo):
            pass
        ck = Chunk(self.out, self.run, c, lo, hi, self.group, self.level)
        sample = pick_sample(lo, hi)
        last = -1
        gc_was = gc.isenabled()
        gc.disable()            # (millions of small objects that live until the flush: the collector only costs)
        try:
            fr = self.frames
            start = self.st["offsets"].get(str(c), 0)
            pend = None
            fit = fr.upto(hi)
            for off, length, e, raw in iter_games(self.games_path, start):
                if e is None or not isinstance(e.get("id"), int):
                    continue
                gid = e["id"]
                if gid >= hi:
                    break
                if gid < lo or gid <= last:
                    continue
                last = gid
                fl = None
                while True:
                    if pend is None:
                        pend = next(fit, None)
                    if pend is None or pend[0] > gid:
                        break
                    if pend[0] == gid:
                        fl = pend[1]
                    pend = None
                ck.add(off, length, e, raw, fl, sample=gid in sample)
            if last < 0:
                ck.abort()
                return None
            if not final and self.idle_for() < idle and os.path.exists(self.frames_path) \
                    and (pend is None or pend[0] < hi) and fr.peek_id() is None:
                ck.abort()          # the frames file has not got past this chunk yet: next pass
                self.log(f"{self.run} chunk {c}: waiting for the frames file")
                return None
            ck.close()
            info = {"format": S.FORMAT, "ids": [lo, hi], "full": full, "games": ck.games, "first": ck.ids[0],
                    "last": last, "with_frames": ck.with_frames, "rows": ck.counts,
                    "sample": {str(i): list(v) for i, v in ck.samples.items()},
                    "src": {"games_bytes": [ck.first_off, ck.end_off], "games_sha256": ck.src_sha.hexdigest()},
                    "frames_reader": {"cuts": fr.cuts, "bad": fr.bad, "disorder": fr.disorder, "unreadable": ck.frames_bad},
                    "converted": time.strftime("%Y-%m-%d %H:%M:%S")}
            problems = verify_chunk(self.out, c, info, self.games_path, tmp=True)
            if problems:
                ck.abort()
                raise RuntimeError(f"chunk {c} of {self.run} failed verification: " + "; ".join(problems[:5]))
            for name in S.CHUNK_TABLES:
                os.replace(ck.tmp(name), ck.final(name))
            info["secs"] = round(time.time() - t0, 2)
            if commit:
                self.commit(c, info)
        except BaseException:
            ck.abort()
            raise
        finally:
            if gc_was:
                gc.enable()
        self.stats["games"] += ck.games
        self.stats["secs"] += time.time() - t0
        self.log(f"{self.run} chunk {c}: {ck.games} games ({ck.with_frames} with frames), "
                 f"{sum(ck.counts.values()):,} rows, verified, {time.time() - t0:.1f} s")
        return info

    def commit(self, c, info):
        """A chunk whose files are in place: into the state file, and marked in the index."""
        self.st["chunks"][str(c)] = info
        save_state(self.out, self.st)
        self._mark_index(*info["ids"])

    def _mark_index(self, lo, hi):
        from shctrain.store import index
        if not os.path.exists(index.path_of(self.dir)):
            return
        try:
            db = index.connect(self.dir, timeout=10)
            db.execute("UPDATE games SET parquet = 1 WHERE id >= ? AND id < ?", (lo, hi))
            db.close()
        except Exception as err:
            self.log(f"  index not marked for ids {lo}..{hi - 1}: {err}")

    def small_tables(self):
        """rechecks, milestones and the run's other small files: written whole when they changed."""
        files = sorted(fn for fn in os.listdir(self.dir)
                       if os.path.isfile(os.path.join(self.dir, fn)) and fn.endswith((".json", ".jsonl"))
                       and fn != "games.jsonl" and not fn.startswith("human"))
        sig = {fn: [os.path.getsize(os.path.join(self.dir, fn)), os.path.getmtime(os.path.join(self.dir, fn))] for fn in files}
        if self.st.get("small") == sig:
            return
        tabs = {"rechecks": Buffer("rechecks"), "milestones": Buffer("milestones"), "run_files": Buffer("run_files")}
        for fn in files:
            p = os.path.join(self.dir, fn)
            if os.path.getsize(p) > 64 << 20:
                self.log(f"  {fn}: over 64 MB, not copied into run_files")
                continue
            data = open(p, "rb").read()
            tabs["run_files"].rows.append((self.run, fn, len(data), hashlib.sha256(data).hexdigest(),
                                           data.decode("utf-8", "replace")))
        for line in _lines(os.path.join(self.dir, "rechecks.jsonl")):
            sc = line.get("score") or []
            ex = {k: v for k, v in line.items() if k not in ("after", "of", "was", "score", "cell", "summary", "win")}
            tabs["rechecks"].rows.append((self.run, line.get("after"), line.get("of"), _f(sc[0]) if len(sc) >= 3 else None,
                                          _i(sc[-2]) if len(sc) >= 2 else None, _i(sc[-1]) if len(sc) >= 2 else None,
                                          line.get("cell"), _js(line, "was"), _js(line, "score"), _js(line, "summary"),
                                          _js(line, "win"), dumps(ex) if ex else None))
        for line in _lines(os.path.join(self.dir, "milestones.jsonl")):
            ex = {k: v for k, v in line.items() if k not in ("id", "why", "score", "gold", "people", "peak", "replay")}
            tabs["milestones"].rows.append((self.run, line.get("id"), line.get("why"), _f(line.get("score")), _i(line.get("gold")),
                                            _i(line.get("people")), _i(line.get("peak")), line.get("replay"),
                                            dumps(ex) if ex else None))
        for name, buf in tabs.items():
            d = os.path.join(self.out, name)
            os.makedirs(d, exist_ok=True)
            t = buf.table()
            tmp = os.path.join(d, ".run.parquet.tmp")
            pq.write_table(t, tmp, compression="zstd", compression_level=self.level)
            os.replace(tmp, os.path.join(d, "run.parquet"))
        self.st["small"] = sig
        save_state(self.out, self.st)

    def run_once(self, final=False, idle=900, jobs=1):
        done = []
        todo = self.todo(final, idle)
        save_state(self.out, self.st)           # (the chunks' offsets, for the jobs)
        if jobs > 1 and len(todo) > 1:
            import multiprocessing as mp
            from concurrent.futures import ProcessPoolExecutor
            t0 = time.time()
            with ProcessPoolExecutor(jobs, mp_context=mp.get_context("fork")) as ex:
                futs = {ex.submit(_job, self.dir, c, lo, hi, full, final, idle, self.group, self.level): c
                        for c, lo, hi, full in todo}
                for f in futs:
                    info = f.result()
                    if info:
                        self.commit(futs[f], info)
                        self.stats["games"] += info["games"]
                        done.append(futs[f])
                        self.log(f"{self.run} chunk {futs[f]}: {info['games']} games ({info['with_frames']} with frames), "
                                 f"{sum(info['rows'].values()):,} rows, verified, {info['secs']:.1f} s")
            self.stats["secs"] += time.time() - t0
        else:
            for c, lo, hi, full in todo:
                if self.convert_chunk(c, lo, hi, full, final, idle):
                    done.append(c)
        self.small_tables()
        return done


def _job(run_dir, c, lo, hi, full, final, idle, group, level):
    conv = Converter(run_dir, group=group, level=level, log=lambda *a: None, clean=False)
    return conv.convert_chunk(c, lo, hi, full, final, idle, commit=False)


def _lines(path):
    try:
        f = open(path)
    except OSError:
        return
    with f:
        for l in f:
            try:
                yield json.loads(l)
            except ValueError:
                continue


def watch(run_dir, every=30, idle=900, **kw):
    """Convert chunks as the run finishes them, and keep the index in step, until interrupted."""
    from shctrain.store import index
    conv = Converter(run_dir, **kw)
    while True:
        try:
            index.sync(conv.dir, log=lambda *a: None)
        except Exception as err:
            conv.log(f"  index sync failed: {err}")
        conv.run_once(idle=idle)
        time.sleep(every)
