"""Woodcutter exploration: one hut at (200,315) near the keep, units every 10 ticks; where does he go?"""
import sys
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks

if __name__ == "__main__":
    until = int(sys.argv[1]) if len(sys.argv) > 1 else 6000
    lab = Lab(PID)
    run = game(lab, zero_pending() + [(150, "build 51 200 315")], until=until, every=10, units_every=10,
               name="wc_explore")
    print("elapsed", run.elapsed, run.failed)
    print(run.changes("wood"))
    for uid, tr in tracks(run, kinds={3}).items():
        print(uid, tr)
