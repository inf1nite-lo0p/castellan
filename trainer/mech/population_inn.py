"""Inn (type 92) with ale: town of hovels + granary (+ woodcutters for more people); ale given with
a marketplace (77) at tick 300 and `market buy ale 4` (20 ale; `pending` alone does not deliver
ale while the stockpile is full of the start's wood); inns placed at tick 400. Ale factor, ale coverage and
inns serving over time, ale stock. Run: python3 mech/population_inn.py"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_religion import town  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    out = {}
    for n_inns, n_h, n_w in ((1, 4, 0), (1, 8, 6), (2, 8, 6)):
        st = town(n_h, n_w) + [(300, "build 77 229 347"), (320, "market buy ale 4")] + [(400 + i, f"build 92 {205 + 6 * i} 333") for i in range(n_inns)]
        run = rgame(lab, st, until=5000, every=100)
        ser = [(s["tick"], s["popularity"]["ale"], s["popularity"]["ale_coverage"], s["popularity"]["inns_serving"],
                s["state"]["stock"]["ale"], s["state"]["people"]) for s in run.snaps]
        chg = [r for r, p in zip(ser[1:], ser) if r[1:4] != p[1:4]]
        out[f"{n_inns}_{n_h}_{n_w}"] = dict(changes=chg, series=ser, failed=[f["error"] for f in run.failed])
        print("inns", n_inns, "hovels", n_h, "woodcutters", n_w, "failed", [f["error"] for f in run.failed])
        print("  changes (tick, ale factor, coverage, inns serving, ale stock, people):", chg[:20])
        print("  ale stock / people", [(r[0], r[4], r[5]) for r in ser[::5]], flush=True)
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/inn.json", "w"))
