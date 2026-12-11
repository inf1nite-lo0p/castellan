"""Departure rate per popularity band at an exactly held popularity: drive to P (as in
population_arrivals3), then tax 5 (-4) + extra rations (+4) + granary = total 0, so P stays put.
Run: python3 mech/population_departures2.py DUR P [P ...]"""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_arrivals3 import drive, pop_track  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    dur = int(sys.argv[1])
    every = int(os.environ.get("EVERY", "1"))
    out = {}
    for P in [int(a) for a in sys.argv[2:]]:
        st, T = drive(P)
        st += [(T, "tax 5"), (T, "rations 3"), (T + 1, "build 80 194 346")]
        run = lab.game(st, until=T + dur, every=every)
        pt = pop_track(run, T + dur)
        ch = [(t, v, d, pt[t]) for t, v, d in run.changes("people") if t > 600]
        tots = sorted(set(s["popularity"]["total"] for s in run.snaps if s["tick"] > T + 300))
        print("P", P, "T", T, "held", pt[T + 300], pt[T + dur], "totals", tots, run.failed, ch, flush=True)
        out[P] = {"T": T, "changes": ch}
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/dep2_%s.json" % "_".join(sys.argv[2:]), "w"))
