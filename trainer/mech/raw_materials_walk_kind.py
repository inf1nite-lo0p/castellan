"""Does walking speed depend on the worker kind or the terrain? Build one building of TYPE at X,Y and
measure the new worker's per-step ticks (per-tick window A..B) on its walk from the campfire.

    python3 -m mech.raw_materials_walk_kind TYPE X Y A B
"""
import sys
from collections import defaultdict
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks

if __name__ == "__main__":
    ty, x, y, a, b = map(int, sys.argv[1:6])
    lab = Lab(PID)
    run = game(lab, zero_pending(wood=100) + [(150, f"build {ty} {x} {y}")], until=b, every=None, windows=[(a, b)])
    for uid, tr in tracks(run).items():
        tr = [p for p in tr if p[0] >= a]
        if not tr or all(p[1] == 1 for p in tr) or uid in (3, 4):
            continue
        by = defaultdict(list)
        for p, q in zip(tr, tr[1:]):
            if p[1] != 1:
                by[(q[2] - p[2], q[3] - p[3])].append(q[0] - p[0])
        print(uid, "kinds", sorted({p[1] for p in tr}), tr[0], tr[-1])
        print("   ", {v: sorted(ds) for v, ds in by.items()})
