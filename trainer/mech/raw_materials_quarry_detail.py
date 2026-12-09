"""Quarry (171,331) + 1 tether (180,335): per-tick windows: masons walking from the campfire
(380..780) and the ox's trip with the stone (3150..3800). Prints each unit's per-step ticks and
the stone changes per tick.

    python3 -m mech.raw_materials_quarry_detail A B
"""
import sys
from collections import defaultdict
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks

if __name__ == "__main__":
    a, b = int(sys.argv[1]), int(sys.argv[2])
    lab = Lab(PID)
    steps = zero_pending(wood=100) + [(150, "build 56 171 331"), (160, "build 55 180 335")]
    run = game(lab, steps, until=b, every=None, windows=[(a, b)])
    print("stone", run.changes("stone"))
    for uid, tr in tracks(run).items():
        tr = [p for p in tr if p[0] >= a]
        if not tr or all(p[1] == 1 for p in tr) or uid in (3, 4):
            continue
        st = [(q[0] - p[0], (q[2] - p[2], q[3] - p[3])) for p, q in zip(tr, tr[1:])]
        by = defaultdict(list)
        for d, v in st:
            by[v].append(d)
        print(uid, "kinds", {p[1] for p in tr}, tr[0], tr[-1])
        print("   ", {v: sorted(ds) for v, ds in by.items()})
        print("   ", tr[:200])
