"""Tax gold per month vs people count and level. Hovels are built at a chosen tick so that a
chosen number of people are there at the month end (tick 1600); the tax is set at 801. The payment
is the jump of gold + gold still pending at the month tick. Run: python3 mech/population_tax_people.py"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa


def total_gold(s):
    return s["state"]["stock"]["gold"] + s["state"]["pending"]["gold"]


def one(lab, level, build_at, extra=()):
    st = [(801, f"tax {level}")] + [(build_at + i, f"build 54 {209 + 4 * i} 325") for i in range(2)] + list(extra)
    snaps = list(range(1590, 1611)) + list(range(2390, 2411))
    run = lab.game(st, until=2410, snapshots=snaps)
    out = []
    for m in (1600, 2400):
        g = [(t, total_gold(run.at(t)), run.at(t)["state"]["people"]) for t in range(m - 10, m + 11)]
        jumps = [(b[0], b[1] - a[1], a[2], b[2]) for a, b in zip(g, g[1:]) if b[1] != a[1]]
        out.append({"month_tick": m, "people_before": run.at(m - 1)["state"]["people"],
                    "people_at": run.at(m)["state"]["people"], "jumps": jumps,
                    "people_series": [(t, p) for t, _, p in g]})
    return run, out


if __name__ == "__main__":
    lab = Lab(PID)
    res = []
    for level in [1, 2, 4, 5, 6, 7, 8, 9, 10, 11]:
        for build_at in (1050, 1250, 1450, 1560):
            run, out = one(lab, level, build_at)
            for o in out:
                pay = sum(j[1] for j in o["jumps"])
                res.append({"level": level, "build_at": build_at, "tick": o["month_tick"], "people_before": o["people_before"],
                            "people_at": o["people_at"], "pay": pay, "jumps": o["jumps"]})
                print(level, build_at, o["month_tick"], o["people_before"], o["people_at"], pay, o["jumps"], flush=True)
    json.dump(res, open("/tmp/claude-1000/s/882669978045/scratchpad/tax_people.json", "w"))
