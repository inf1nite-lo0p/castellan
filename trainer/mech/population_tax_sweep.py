"""Tax levels 0..11 with the starting 10 people: popularity factor and gold paid at each month end.
Snapshots around ticks 1600/2400/3200 find the payment tick. Run: python3 mech/population_tax_sweep.py"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    out = {}
    for lvl in [None] + list(range(12)):
        steps = [] if lvl is None else [(10, f"tax {lvl}")]
        snaps = [t + d for t in (1600, 2400, 3200) for d in (-2, -1, 0, 1, 2)]
        run = lab.game(steps, until=3300, every=200, snapshots=snaps)
        g = run.changes("gold")
        g = [c for c in g if c[0] >= 1000]
        p = run.at(1200)
        out[str(lvl)] = {"tax_state": p["state"]["tax"], "factor": p["popularity"]["tax"], "people": p["state"]["people"],
                         "gold_changes": g, "people_series": [(s["tick"], s["state"]["people"]) for s in run.snaps if s["tick"] % 800 == 0]}
        print(lvl, out[str(lvl)], flush=True)
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/tax_sweep.json", "w"))
