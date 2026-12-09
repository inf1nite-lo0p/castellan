"""Woodcutter full cycle: one hut placed next to trees (default 266,266), units every 10 ticks.

    python3 -m mech.raw_materials_wc_cycle X Y UNTIL
"""
import sys
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks

if __name__ == "__main__":
    x, y, until = (int(a) for a in (sys.argv[1:4] if len(sys.argv) > 3 else (266, 266, 10000)))
    lab = Lab(PID)
    run = game(lab, zero_pending() + [(150, f"build 51 {x} {y}")], until=until, every=10, units_every=10,
               name=f"wc_cycle_{x}_{y}")
    print("elapsed", run.elapsed, run.failed)
    print([c for c in run.changes("wood") if c[0] > 150])
    for uid, tr in tracks(run, kinds={3}).items():
        # compress: print stops (positions held > 10 ticks) and every 10th point
        print(uid, [p for i, p in enumerate(tr) if i == 0 or i == len(tr) - 1 or
                    (i + 1 < len(tr) and tr[i + 1][0] - p[0] > 30)])
