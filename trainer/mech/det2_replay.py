"""Replay logged games of a run in one window and compare with their logged fingerprints.

    python3 mech/det2_replay.py PID RUN OUT REPEATS ID [ID...]
    (env STEADY=on|off: set the fix first; LOAD=1: a busy loop on the game's own core during plays)

One JSON line per play in OUT: id, pid, k, gold, people, logged gold/people, `vs_log` (first_diff
against the logged prints), prints, the window's state (nth, prev)."""
import json
import os
import random
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from shctrain import evaluator as E                                 # noqa: E402
from mech.det2_lib import logged, first_diff, first_diff_core       # noqa: E402

pid, run, out, reps = int(sys.argv[1]), sys.argv[2], sys.argv[3], int(sys.argv[4])
ids = [int(x) for x in sys.argv[5:]]
L = logged(run, ids)
w = E.Window(pid)
if os.environ.get("STEADY"):
    print("steady", w.a("steady " + os.environ["STEADY"]), flush=True)
if os.environ.get("RNG"):
    print("rng", str(w.a("det rng on"))[:200], flush=True)
order = [i for i in ids for _ in range(reps)]
random.Random(pid ^ int(time.time())).shuffle(order)
with open(out, "a") as f:
    for k, i in enumerate(order):
        t = time.time()
        try:
            r = w.play(L[i]["genome"])
        except E.WindowError as e:
            print("ERROR", i, e, flush=True)
            if w.dead:
                break
            continue
        try:
            dt = w.a("det ticks 0 30000", timeout=60)
        except E.WindowError:
            dt = {}
        rng = w.a("det rng", timeout=60) if os.environ.get("RNG") else {}
        d = first_diff(r.prints, L[i]["prints"])
        dc = first_diff_core(r.prints, L[i]["prints"])
        rec = {"id": i, "pid": pid, "k": k, "gold": r.gold, "people": r.people, "log": [L[i]["gold"], L[i]["people"]],
               "vs_log": d, "vs_log_core": dc, "prints": r.prints, "trace": r.trace, "saws": r.saws, "between": dt.get("between"), "rows": dt.get("rows"), "rng_out": rng.get("outside"), "rng_in": rng.get("inside"), "win": r.win, "secs": round(time.time() - t, 2), "at": round(t)}
        f.write(json.dumps(rec) + "\n")
        f.flush()
        print(k, i, "between", len(dt.get("between") or []), (dt.get("between") or [])[:6], r.gold, r.people, "log", L[i]["gold"], L[i]["people"], "core", dc, "all", d, rec["secs"], flush=True)
