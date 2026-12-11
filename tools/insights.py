"""What a training run's detail says, as a small file the console's Training tab draws.

    python3 tools/insights.py RUN [--shc DIR] [--every SECONDS]

Reads (never writes) the run's games.jsonl, frames.jsonl.gz (one gzip stream a game, appended)
and index.sqlite under DIR/runs/train/RUN, and writes DIR/runs/train/RUN/insights.json, which
the console reads when it changes. Each game is read once: what it needs of a game is kept in a
cache of its own (~/.cache/shc-insights/RUN.pkl) with how far each file was read, so running it
again (or --every N, which runs it every N seconds until stopped) reads only the games added
since. Runs without a frames file (econ2) get only the parts their log has.

The parts (top = the best 5% of games by score, the rest = the other 95%):
  gold        where the gold at the end came from and went (average per game)
  caps        people, housing, idle peasants and unfilled jobs at each checkpoint
  popularity  the popularity report's parts at each checkpoint
  buildings   buildings standing at the end, per game, the kinds the two groups differ most in
  refusals    share of a plan's steps refused for each reason, average of the last 300 games
  first_change  at which tick a child's game first differs from its parent's, and what came of it
"""
import argparse
import collections
import json
import math
import os
import pickle
import sqlite3
import sys
import time
import zlib

def _data():
    """The trainer's data folder: SHC_DATA, or the one line of trainer/data.path."""
    f = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "trainer", "data.path")
    return os.environ.get("SHC_DATA") or open(f).read().strip()


SHC = _data()
WINDOW = 300
TICKS = list(range(2400, 24001, 2400))
POP = ("food", "tax", "ale", "religion", "fear", "crowding")
BANDS = [(0, 1, "tick 0"), (1, 500, "1-499"), (500, 2400, "500-2,399"), (2400, 12000, "2,400-11,999"),
         (12000, 24001, "12,000-24,000"), (math.inf, math.inf, "never (same game)")]
CACHE_VERSION = 1


def kind_names(shc):
    names = {27: "Well", 70: "Water pot"}
    try:
        for v in json.load(open(os.path.join(shc, "shctrain", "types.json"))).values():
            if v.get("kind") and v.get("name"):
                names.setdefault(v["kind"], v["name"])
    except OSError:
        pass
    return names


def frame_features(f, names):
    """What insights needs of one frames line."""
    ck, fr = f.get("checks") or {}, f.get("frames") or {}
    per = {}
    for t in TICKS:
        c, x = ck.get(str(t)), fr.get(str(t)) or {}
        if not c:
            continue
        now = (x.get("economy") or {}).get("now") or {}
        opened = (x.get("campfire") or {}).get("open") or []
        per[t] = (c.get("people"), c.get("housing"), now.get("idle"),
                  sum(o[3] for o in opened if isinstance(o, list) and len(o) > 3 and isinstance(o[3], (int, float))),
                  tuple((c.get("popularity") or {}).get(p, 0) for p in POP))
    led = ((ck.get("24000") or {}).get("ledger") or {}).get("gold") or {}
    end = fr.get("24000") or {}
    kinds = collections.Counter(names.get(r[0], f"kind {r[0]}") for r in end.get("detail") or [] if isinstance(r, list) and r)
    whys = collections.Counter((w[2].get("code") if isinstance(w[2], dict) else None) or "other"
                               for w in f.get("whys") or [] if isinstance(w, list) and len(w) > 2)
    return {"per": per, "gold": {k: led.get(k, 0) for k in ("start", "made", "bought", "sold", "built", "used", "refunded")} if led else None,
            "kinds": dict(kinds), "whys": dict(whys)}


def read_frames(path, start):
    """(id, line) of each complete gzip stream from byte `start`, and the offset after the last."""
    out = []
    with open(path, "rb") as fh:
        fh.seek(start)
        data = memoryview(fh.read())   # sliced without copying
    pos = 0
    while pos < len(data):
        d = zlib.decompressobj(31)
        try:
            raw = d.decompress(data[pos:])
        except zlib.error:
            break
        if not d.eof:
            break                     # a game still being written
        used = len(data) - pos - len(d.unused_data)
        try:
            line = json.loads(raw)
            out.append((line.get("id"), line))
        except ValueError:
            pass
        pos += used
    return out, start + pos


def update(run, shc, cache_dir):
    sys.path.insert(0, shc)
    from shctrain import resume
    from shctrain.store import logs
    d = os.path.join(shc, "runs", "train", run)
    os.makedirs(cache_dir, exist_ok=True)
    cpath = os.path.join(cache_dir, f"{run}.pkl")
    st = None
    try:
        st = pickle.load(open(cpath, "rb"))
        log = os.path.join(d, "games.jsonl")
        with open(log, "rb") as fh:
            head = fh.read(256)
        if st.get("version") != CACHE_VERSION or st.get("head") != head:
            st = None                 # an older cache, or a new run under the same name
    except (OSError, EOFError, pickle.PickleError, AttributeError):
        st = None
    log = os.path.join(d, "games.jsonl")
    if st is None:
        with open(log, "rb") as fh:
            head = fh.read(256)
        st = {"version": CACHE_VERSION, "head": head, "log_at": 0, "frames_at": 0, "games": {}, "where": {}, "frames": {}}
    names = kind_names(shc)
    # The log: each game's figures, its parent, and the first tick its game can differ from its parent's.
    for off, length, e, _ in logs.iter_games(log, st["log_at"]):
        st["log_at"] = off + length + 1
        if e is None:
            continue
        i, s = e["id"], e.get("summary") or {}
        st["where"][i] = (off, length)
        p = e.get("parent")
        first = None
        if p is not None and p in st["where"]:
            try:
                pe = logs.read_game_line(log, *st["where"][p])
                first = resume.first_change(pe["genome"], (pe.get("diag") or {}).get("ticks") or {}, e["genome"])
            except Exception:
                first = None
        sc = e.get("score") or []
        st["games"][i] = {"score": sc[0] if len(sc) >= 3 else None, "steps": s.get("steps"), "failed": s.get("failed"), "first": first}
    fpath = os.path.join(d, "frames.jsonl.gz")
    if os.path.exists(fpath):
        if os.path.getsize(fpath) < st["frames_at"]:
            st["frames_at"], st["frames"] = 0, {}
        lines, st["frames_at"] = read_frames(fpath, st["frames_at"])
        for i, f in lines:
            st["frames"][i] = frame_features(f, names)
    tmp = cpath + ".tmp"
    with open(tmp, "wb") as fh:
        pickle.dump(st, fh)
    os.replace(tmp, cpath)
    return st, d


def mean(xs):
    xs = [x for x in xs if x is not None]
    return sum(xs) / len(xs) if xs else None


def summarize(run, st, d):
    G, F = st["games"], st["frames"]
    kept = {}
    try:
        con = sqlite3.connect(f"file:{os.path.join(d, 'index.sqlite')}?mode=ro", uri=True, timeout=5)
        kept = {i: k for i, k in con.execute("SELECT id, kept FROM games WHERE kept IS NOT NULL")}
        con.close()
    except sqlite3.Error:
        pass
    out = {"run": run, "games": len(G), "with_frames": len(F), "made": time.time()}
    # Top 5% and the rest, among games with frames and a score.
    scored = sorted((G[i]["score"], i) for i in F if i in G and G[i]["score"] is not None)
    if len(scored) >= 40:
        cut = int(len(scored) * 0.95)
        top = [i for _, i in scored[cut:]]
        rest = [i for _, i in scored[:cut]]
        out["top_cut"] = scored[cut][0]
        out["top_n"], out["rest_n"] = len(top), len(rest)

        def gold(group):
            rows = [F[i]["gold"] for i in group if F[i]["gold"]]
            g = {k: mean(r[k] for r in rows) or 0 for k in ("start", "made", "bought", "sold", "built", "used", "refunded")}
            return [g["start"], g["made"], g["bought"] + g["refunded"], -g["built"], -g["sold"], -g["used"],
                    g["start"] + g["made"] + g["bought"] + g["refunded"] - g["built"] - g["sold"] - g["used"]]
        out["gold"] = {"labels": ["starting gold", "taxes", "goods sold", "buildings", "goods bought", "bribes", "left at the end"],
                       "top": gold(top), "rest": gold(rest)}

        def per(group, k, pop=None):
            """The average at each checkpoint of a checkpoint figure (k) or a popularity part."""
            def value(i, t):
                row = F[i]["per"].get(t)
                if not row:
                    return None
                return row[k] if pop is None else (row[4] or (None,) * len(POP))[pop]
            return [mean(value(i, t) for i in group) for t in TICKS]
        out["caps"] = {"ticks": TICKS, "series": ["people", "housing", "idle peasants", "unfilled jobs"],
                       "top": [per(top, k) for k in range(4)], "rest": [per(rest, k) for k in range(4)]}
        out["popularity"] = {"ticks": TICKS, "series": list(POP),
                             "top": [per(top, 4, k) for k in range(len(POP))], "rest": [per(rest, 4, k) for k in range(len(POP))]}
        kinds = sorted({k for i in F for k in F[i]["kinds"]})
        t_avg = {k: sum(F[i]["kinds"].get(k, 0) for i in top) / len(top) for k in kinds}
        r_avg = {k: sum(F[i]["kinds"].get(k, 0) for i in rest) / len(rest) for k in kinds}
        diff = sorted(kinds, key=lambda k: -abs(t_avg[k] - r_avg[k]))[:14]
        out["buildings"] = {"kinds": diff, "top": [t_avg[k] for k in diff], "rest": [r_avg[k] for k in diff]}
    # Refusals by reason over the run (average of the last 300 games with frames and steps).
    ids = sorted(i for i in F if i in G and (G[i]["steps"] or 0) > 0)
    if ids:
        totals = collections.Counter()
        for i in ids:
            totals.update(F[i]["whys"])
        reasons = [r for r, _ in totals.most_common(5)]
        thin = max(1, math.ceil(len(ids) / 600))
        sums, q, xs, ys = [0.0] * len(reasons), collections.deque(), [], [[] for _ in reasons]
        for n, i in enumerate(ids):
            v = [100.0 * F[i]["whys"].get(r, 0) / G[i]["steps"] for r in reasons]
            q.append(v)
            sums = [a + b for a, b in zip(sums, v)]
            if len(q) > WINDOW:
                sums = [a - b for a, b in zip(sums, q.popleft())]
            if n + 1 >= min(WINDOW, len(ids)) and (n % thin == 0 or n + 1 == len(ids)):
                xs.append(i)
                for k in range(len(reasons)):
                    ys[k].append(sums[k] / len(q))
        out["refusals"] = {"reasons": reasons, "games": xs, "shares": ys}
    # Where children first differ from their parents, and what came of them.
    best, new_best = -1.0, set()
    for i in sorted(G):
        s = G[i]["score"]
        if s is not None and s > best:
            best = s
            new_best.add(i)
    bands = []
    for lo, hi, label in BANDS:
        kids = [i for i, g in G.items() if g["first"] is not None and (lo <= g["first"] < hi or (lo == hi == math.inf and g["first"] == math.inf))]
        known = [i for i in kids if i in kept]
        bands.append({"band": label, "children": len(kids),
                      "kept": 100.0 * sum(kept[i] > 0 for i in known) / len(known) if known else None,
                      "new_kind": 100.0 * sum(kept[i] == 2 for i in known) / len(known) if known else None,
                      "new_bests": sum(i in new_best for i in kids)})
    out["first_change"] = bands
    tmp = os.path.join(d, "insights.json.tmp")
    with open(tmp, "w") as fh:
        json.dump(out, fh, separators=(",", ":"), default=lambda x: None)
    os.replace(tmp, os.path.join(d, "insights.json"))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("run")
    ap.add_argument("--shc", default=SHC)
    ap.add_argument("--cache", default=os.path.expanduser("~/.cache/shc-insights"))
    ap.add_argument("--every", type=float, default=0, help="run again every N seconds until stopped")
    a = ap.parse_args()
    while True:
        t0 = time.time()
        st, d = update(a.run, a.shc, a.cache)
        out = summarize(a.run, st, d)
        print(f"{a.run}: {out['games']} games, {out['with_frames']} with frames, in {time.time() - t0:.1f} s", flush=True)
        if a.every <= 0:
            break
        time.sleep(a.every)


if __name__ == "__main__":
    main()
