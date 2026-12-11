"""Fear level -> popularity per month. Town: keep only (housing 10, so people <= 10 and one thing
= one level), no granary (food -8), tax 4 (-2): a base of -10/month, so popularity falls from 100
and never sits at the cap. F good (statues) or bad (gibbets) things at tick 100 set fear to F.
Read the real popularity (block+0x990, 1/100 points) right after tick 2050, and predict it from the
rule P += 25*total every 200 ticks with total = sum of the scribe's factors (fear included).
Run: python3 mech/fear_popularity.py"""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa
from mech.fear_map import things  # noqa

FEARS = [-5, -3, -1, 0, 1, 3, 5]

if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]) if len(sys.argv) > 1 else PID)
    lay = layout(lab)
    out = {}
    for F in FEARS:
        st = [(2, "pending 1 gold 5000"), (2, "tax 4")] + things(lay, max(F, 0), max(-F, 0), t=100)
        run = rgame(lab, st, until=2050, every=200, snapshots=[2050])
        P = lab.a(f"peek i32 {TICK} {POP}")["values"]
        pred, totals = 10000, []
        for s in run.snaps:
            if s["tick"] % 200 == 0 and s["popularity"]["people"] > 0:
                tot = s["popularity"]["total"]
                totals.append((s["tick"], s["popularity"]["fear"], tot))
                pred = max(0, min(10000, pred + 25 * tot))
        out[F] = dict(tick=P[0], popularity=P[1], predicted=pred, totals=totals)
        print(F, out[F], flush=True)
    json.dump(out, open(os.path.join(HERE, "data", "fear_popularity.json"), "w"), indent=1)
