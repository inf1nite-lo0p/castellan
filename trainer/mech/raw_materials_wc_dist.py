"""Woodcutter output vs distance: one hut per game at each site; wood every 20 ticks, units every 100.
Records each delivery burst (start tick, amount), the stand tiles where he chopped, the hut door.

    python3 -m mech.raw_materials_wc_dist X,Y [X,Y ...] [--until N]
Writes SCRATCH/wc_dist_X_Y.json per site.
"""
import json
import os
import sys
from mech.raw_materials_common import Lab, PID, SCRATCH, game, zero_pending, tracks
from mech.raw_materials_wc_long import deliveries, stops

if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    until = int(sys.argv[sys.argv.index("--until") + 1]) if "--until" in sys.argv else 20000
    args = [a for a in args if a != str(until)]
    lab = Lab(PID)
    for site in args:
        x, y = map(int, site.split(","))
        run = game(lab, zero_pending() + [(150, f"build 51 {x} {y}")], until=until, every=20,
                   units_every=100)
        tr = tracks(run, kinds={3}).get(1, [])
        d = deliveries(run)
        st = stops(tr, hold=150)
        out = {"hut": [x, y], "until": until, "deliveries": d, "stops": st, "failed": run.failed}
        json.dump(out, open(os.path.join(SCRATCH, f"wc_dist_{x}_{y}.json"), "w"))
        gaps = [b[0] - a[0] for a, b in zip(d, d[1:])]
        print(site, "deliv", [(a, n) for a, _, n in d], "gaps", gaps)
        print("   stops", st[:14])
