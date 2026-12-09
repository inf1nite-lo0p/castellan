"""Enclosed building, second form: the centre woodcutter's hut is built FIRST (tick 400, so its worker is
assigned first), then 8 huts around it at ticks 402..430 that touch it on every side and corner. Where does
the centre's worker go? Follows kind-3 units every 8 ticks to tick 3000; writes
mech/data/rules_enclosed2.json.   python3 -m mech.map_enclosed2
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_rules import follow  # noqa: E402

lab = Lab(28012)
cx, cy = 185, 300
ring = [(cx + 3 * i, cy + 3 * j) for i in (-1, 0, 1) for j in (-1, 0, 1) if (i, j) != (0, 0)]
run = lab.game([(400, f"build 51 {cx} {cy}")] + [(402 + 4 * i, f"build 51 {x} {y}") for i, (x, y) in enumerate(ring)],
               until=3000, snapshots=list(range(8, 3001, 8)))
lab.a("speed 20")
w = follow(run)
out = {"centre": [cx, cy], "ring": ring, "failed": run.failed, "buildings": run.at(3000)["buildings"], "woodcutters": w}
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "data", "rules_enclosed2.json"), "w"))
for uid, tr in w.items():
    stays, cur, t0 = [], None, None
    for t, x, y in tr:
        if (x, y) != cur:
            if cur and t - t0 >= 48 and 170 <= cur[0] <= 200 and 285 <= cur[1] <= 315:
                stays.append((t0, t - t0, cur))
            cur, t0 = (x, y), t
    print(uid, tr[0], tr[-1], stays)
