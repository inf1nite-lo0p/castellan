"""food_eat: food eaten per person per month at each ration level, eating order, food popularity.

Game: clean stores, hovels (housing 26) or none (housing 10), a granary at (212,336), then
`pending 1 GOOD N` puts food on its way into the granary (it arrives 1 per 4 ticks).
Food owned = stock + pending; eaten = drop of that sum. Snapshot every 10 ticks.
Writes SCR/eat.json: {label: {"snaps": [[tick, people, {food: stock+pending}, popularity factors]]}}.
Usage: python3 mech/food_eat.py [labels...]
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.food_common import *

CASES = {}
for r in range(5):
    CASES[f"r{r}_bread"] = dict(rations=r, food={"bread": 600})
    CASES[f"r{r}_bread_h10"] = dict(rations=r, food={"bread": 600}, hovels=())
CASES["mix4"] = dict(rations=2, food={"bread": 100, "apples": 100, "cheese": 100, "meat": 100})
CASES["mix2"] = dict(rations=2, food={"bread": 100, "apples": 100})
CASES["mix3"] = dict(rations=2, food={"bread": 100, "apples": 100, "cheese": 100})
CASES["mix4_r4"] = dict(rations=4, food={"bread": 100, "apples": 100, "cheese": 100, "meat": 100})
CASES["none"] = dict(rations=2, food={})


def run_case(lab, rations, food, hovels=((190, 330), (185, 330)), until=12000, rat_tick=605, seed=None):
    steps = clean_start() + base(hovels=hovels, stockpiles=False)
    steps.append((602, "build 80 212 336"))
    for g, n in food.items():
        steps.append((604, f"pending 1 {g} {n}"))
    steps.append((rat_tick, f"rations {rations}"))
    kw = {"seed": seed} if seed else {}
    run, ok = play(lab, steps, until, every=10, **kw)
    snaps = []
    for s in run.snaps:
        st = s["state"]
        snaps.append([s["tick"], st["people"], {g: st["stock"][g] + st["pending"][g] for g in FOODS},
                      {g: st["stock"][g] for g in FOODS}, s["popularity"], st["rations"], st["housing"]])
    return {"finished": ok, "failed": [r["cmd"] for r in run.failed], "snaps": snaps}


if __name__ == "__main__":
    lab = Lab(PID)
    path = os.path.join(SCR, "eat.json")
    out = json.load(open(path)) if os.path.exists(path) else {}
    for label in (sys.argv[1:] or CASES):
        out[label] = run_case(lab, **CASES[label])
        sn = out[label]["snaps"]
        print(label, out[label]["finished"], out[label]["failed"], sn[60][1:3], sn[-1][1:3], flush=True)
        json.dump(out, open(path, "w"))
