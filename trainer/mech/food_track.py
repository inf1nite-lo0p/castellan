"""food_track: follow one farm's worker tile by tile (units snapshot every 10 ticks in a window)
to split its cycle into field work, walking to the store, and waiting.

Usage: python3 mech/food_track.py TYPE X Y [GX GY] FROM TO   (GX GY: a granary for food farms)
Writes SCR/track_TYPE_X_Y.json: {"track": [[tick, kind, x, y]], "deliveries": [[tick, n]]}.
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.food_common import *
from mech.food_farms import GOOD

WORKER = {70: 11, 71: 12, 72: 13, 73: 14}


def track(lab, T, x, y, granary, t0, t1, extra=()):
    steps = clean_start() + base()
    if granary:
        steps.append((605, f"build 80 {granary[0]} {granary[1]}"))
    steps.append((606, f"build {T} {x} {y}"))
    steps += list(extra)
    run, ok = play(lab, steps, t1, every=10, snapshots=range(t0, t1 + 1, 10))
    wk = WORKER.get(T)
    ids = sorted({u[0] for s in run.snaps for u in s.get("units", []) if u[1] == 1 and u[2] == wk})
    tr = unit_track(run, ids[0]) if ids else []
    return {"finished": ok, "track": tr, "deliveries": deliveries(run, GOOD[T]), "ids": ids}


if __name__ == "__main__":
    a = [int(v) for v in sys.argv[1:]]
    T, x, y = a[:3]
    granary = tuple(a[3:5]) if len(a) == 7 else None
    t0, t1 = a[-2:]
    r = track(Lab(PID), T, x, y, granary, t0, t1)
    print(dump(f"track_{T}_{x}_{y}.json", r), r["finished"], len(r["track"]), r["deliveries"])
