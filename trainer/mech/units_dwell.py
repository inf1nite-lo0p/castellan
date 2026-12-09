"""units_dwell: how long each kind of worker stands "at a store" (mech/units_count.py) per delivery.
The count is exact when at least one reading falls inside every such stay, so the shortest stay is the
longest safe gap between readings.

    python3 -m mech.units_dwell REC.pkl [REC.pkl ...]
"""
import collections
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.units_count import GOOD, Unit, at_store  # noqa: E402
from mech.units_record import load  # noqa: E402

US = 0x490

if __name__ == "__main__":
    stays = collections.defaultdict(list)
    for path in sys.argv[1:]:
        S = load(path)
        n = len(S[0][4]) // US - 2
        open_ = {}
        for s in S:
            for i in range(1, n):
                u = Unit(s[4], i)
                if not u.alive or u.owner != 1 or u.kind not in GOOD or u.work <= 0:
                    open_.pop(i, None)
                    continue
                here = at_store(u, s[5])
                if here and i not in open_:
                    open_[i] = [s[0], s[0], u.kind, u.hand]
                elif here:
                    open_[i][1] = s[0]
                elif i in open_:
                    t0, t1, k, h0 = open_.pop(i)
                    if h0 > 0 or k in (15,):          # stays that carried something in
                        stays[k].append(t1 - t0)
    for k, v in sorted(stays.items()):
        v.sort()
        print(f"unit kind {k:3d} ({GOOD[k]:6s}): {len(v):3d} stays, shortest {v[0]:4d} ticks, median {v[len(v) // 2]:4d}")
