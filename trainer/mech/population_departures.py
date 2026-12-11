"""Departures: popularity driven to P (as in population_arrivals3) then held (+0.25/step), with
the 10 starting people and 3 hovels; people timed per tick for DUR ticks.
Run: python3 mech/population_departures.py DUR P [P ...]"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_arrivals3 import drive, pop_track  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    dur = int(sys.argv[1])
    out = {}
    for P in [int(a) for a in sys.argv[2:]]:
        st, T = drive(P)
        st += [(T, "tax 3"), (T + 1, "build 80 194 346")] + [(T + 2 + i, f"build 54 {209 + 4 * i} 325") for i in range(3)]
        run = lab.game(st, until=T + dur, every=int(__import__("os").environ.get("EVERY", "1")))
        pt = pop_track(run, T + dur)
        ch = [(t, v, d, pt[t]) for t, v, d in run.changes("people") if t > 600]
        print("P", P, "T", T, run.failed, ch[:30], flush=True)
        out[P] = {"T": T, "changes": ch}
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/dep_%s.json" % "_".join(sys.argv[2:]), "w"))
