"""food_farms: farm output vs distance to the store.

One farm per game (clean stores, 2 hovels, 2 extra stockpile builds, rations normal is irrelevant:
nobody eats what we count because the granary starts empty and food farms' goods are logged as
deliveries = increases in store). Food farms (orchard 72, dairy 73) deliver to one granary placed
at increasing distance north of the farm at site (199,351) (labels T_gY: the path bends
round the stockpile, so prefer) or of the farm at (163,351) with the granary at (166,Y) (labels T_wY); wheat (70) and hops (71) farms deliver to
the stockpile, so the farm site changes. Snapshot every 10 ticks to tick 15,000.
Writes SCR/farms.json: {label: {"type", "farm", "store", "deliveries": [[tick, n]], "finished"}}.
Usage: python3 mech/food_farms.py [labels...]   (label@SEED runs it with that seed)
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.food_common import *

GOOD = {72: "apples", 73: "cheese", 70: "wheat", 71: "hops", 78: "meat"}
CASES = {}
for T in (72, 73):
    for gy in (346, 336, 326, 316, 306):
        CASES[f"{T}_g{gy}"] = (T, (199, 351), (212, gy))
for T in (72, 73):
    for gy in (346, 336, 326, 316, 306, 296, 286, 276):
        CASES[f"{T}_w{gy}"] = (T, (163, 351), (166, gy))   # west line: no buildings in the way
for gy in (347, 344, 341, 338):
    CASES[f"72_w{gy}"] = (72, (163, 351), (166, gy))
    CASES[f"73_w{gy}"] = (73, (163, 351), (166, gy))
for T in (70, 71):
    for site in [(163, 351), (175, 351), (187, 351), (199, 351), (211, 351), (223, 351), (187, 375), (199, 375)]:
        CASES[f"{T}_s{site[0]}_{site[1]}"] = (T, site, None)


def run_case(lab, T, site, granary, until=15000, seed=None):
    steps = clean_start() + base()
    if granary:
        steps.append((605, f"build 80 {granary[0]} {granary[1]}"))
    steps.append((606, f"build {T} {site[0]} {site[1]}"))
    kw = {"seed": seed} if seed else {}
    run, ok = play(lab, steps, until, every=10, **kw)
    return {"type": T, "farm": site, "store": granary, "failed": [r["cmd"] for r in run.failed],
            "deliveries": deliveries(run, GOOD[T]), "finished": ok,
            "people": run.series("people")[::50]}


if __name__ == "__main__":
    lab = Lab(PID)
    path = os.path.join(SCR, "farms.json")
    out = json.load(open(path)) if os.path.exists(path) else {}
    for label in (sys.argv[1:] or CASES):
        name, _, seed = label.partition("@")          # label@SEED: the same case with another seed
        out[label] = run_case(lab, *CASES[name], seed=int(seed) if seed else None)
        d = out[label]["deliveries"]
        print(label, out[label]["finished"], out[label]["failed"], d[:3], len(d), sum(n for _, n in d), flush=True)
        json.dump(out, open(path, "w"))
