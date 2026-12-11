"""SUPERSEDED by population_arrivals3.py (this pop_track is the 200-tick-lagged copy, block+0xCE4).
Arrival interval at a held popularity P: popularity is driven down with tax 11 and no food
(-32/month, the people stay at the keep's 10 places), then at the step where it reaches ~P the tax
goes to none and a granary (bread arrives from pending) and 3 hovels are built (total +1/month:
popularity nearly constant) and the arrivals are timed per tick.
Run: python3 mech/population_arrivals2.py P [P ...]"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_arrivals import pop_track  # noqa


def held(lab, T, dur=1600, extra=()):
    st = [(5, "tax 11"), (T, "tax 3"), (T + 1, "build 80 194 346")] + \
         [(T + 2 + i, f"build 54 {209 + 4 * i} 325") for i in range(3)] + list(extra)
    run = lab.game(st, until=T + dur, every=1)
    pt = pop_track(run, T + dur)
    ch = run.changes("people")
    rows, prev = [], None
    for t, v, d in ch:
        rows.append((t, v, d, None if prev is None else t - prev, pt[t]))
        prev = t
    return run, rows


if __name__ == "__main__":
    lab = Lab(PID)
    out = {}
    for P in [int(a) for a in sys.argv[1:]]:
        # pop: 10000 until 400, then -800 per 200 ticks (first step -175 then -800...): find T
        k = 0
        T = None
        for T in range(400, 20000, 200):
            break
        run0 = lab.game([(5, "tax 11")], until=200 * ((10000 - P * 100) // 800 + 4), every=200)
        pt = pop_track(run0, run0.snaps[-1]["tick"])
        T = min(t for t in pt if t % 200 == 0 and pt[t] <= P * 100) + 1
        run, rows = held(lab, T)
        print("P", P, "T", T, "pop", pt[T], run.failed)
        for r in rows:
            print("  ", r)
        out[P] = rows
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/arr2_%s.json" % "_".join(sys.argv[1:]), "w"))
