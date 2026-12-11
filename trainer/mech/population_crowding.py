"""Crowding factor vs people/housing: 4 hovels (ids 20-23 after the granary 19) let people grow;
when there are n people all 4 hovels are deleted (housing back to the keep's 10), so people/housing
= n/10. Reads the crowding factor and whether anyone leaves. Run: python3 mech/population_crowding.py"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    out = []
    for n in [11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 24]:
        T = 50 * n + 20 if n < 24 else 1400
        st = [(299, "build 80 194 346")] + [(300 + i, f"build 54 {209 + 4 * i} 325") for i in range(4)]
        st += [(T + i, f"delete {23 - i}") for i in range(4)]
        run = lab.game(st, until=T + 1600, every=10)
        s = run.at(T + 200)
        cr = sorted(set(x["popularity"]["crowding"] for x in run.snaps if x["tick"] > T + 10))
        later = [(t, v, d) for t, v, d in run.changes("people") if t > T]
        out.append(dict(n=s["state"]["people"], housing=s["state"]["housing"], crowding=cr, later=later))
        print("people", s["state"]["people"], "housing", s["state"]["housing"], "pct", 100 * s["state"]["people"] / s["state"]["housing"],
              "crowding", cr, "people changes after", later, [f["error"] for f in run.failed], flush=True)
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/crowding.json", "w"))
