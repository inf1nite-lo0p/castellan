"""food_process: mill (74), bakery (75), brewery (76), inn (92): inputs, outputs, cycle, distance.

Each game: clean stores, hovels, 2 extra stockpile builds, a granary, the building under test,
and `pending 1 INPUT N` so its input arrives in the stockpile (1 per 4 ticks). Snapshot every 10
ticks; units every 500 (worker kinds). Writes SCR/process.json:
{label: {"cfg", "series": [[tick, {good: stock}, {good: pending}, people, popularity]], "workers"}}.
Usage: python3 mech/food_process.py [labels...]
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.food_common import *

G = ["wheat", "flour", "bread", "hops", "ale", "apples"]
CASES = {}
for x in (218, 230, 242, 254):
    CASES[f"mill_x{x}"] = dict(builds=[(74, x, 322)], give={"wheat": 200})
    CASES[f"bakery_x{x}"] = dict(builds=[(75, x, 322)], give={"flour": 200}, granary=(x, 327))
    CASES[f"brewery_x{x}"] = dict(builds=[(76, x, 322)], give={"hops": 200})
for gx in (218, 242, 266):
    CASES[f"bakery_g{gx}"] = dict(builds=[(75, 218, 322)], give={"flour": 200}, granary=(gx, 340))
CASES["mill_2bak"] = dict(builds=[(74, 218, 322), (75, 222, 322), (75, 226, 322)], give={"wheat": 300})
CASES["mill_3bak"] = dict(builds=[(74, 218, 322), (75, 222, 322), (75, 226, 322), (75, 230, 322)], give={"wheat": 300})
for n in (1, 2):
    CASES[f"inn{n}"] = dict(builds=[(92, 218 + 7 * i, 314) for i in range(n)], give={"ale": 200, "bread": 300})
# The stockpile (start + 2 builds) fills up near 128 of one good plus the wood: a full stockpile stops
# any worker that must store there (brewer, miller). So the cases below give small amounts.
for x in (218, 230, 242, 254):
    CASES[f"brewery40_x{x}"] = dict(builds=[(76, x, 322)], give={"hops": 40})
CASES["mill60_2bak"] = dict(builds=[(74, 218, 322), (75, 222, 322), (75, 226, 322)], give={"wheat": 60})
CASES["mill60_4bak"] = dict(builds=[(74, 218, 322)] + [(75, 222 + 4 * i, 322) for i in range(4)], give={"wheat": 60})
HOVELS = [(x, y) for y in (300, 305, 310) for x in (160, 165, 170, 175, 180)]
for n in (1, 2, 3):
    CASES[f"inn{n}_big"] = dict(builds=[(92, 218 + 7 * i, 314) for i in range(n)], give={"ale": 40, "bread": 400},
                                hovels=HOVELS, until=14000)
CASES["noinn_big"] = dict(builds=[], give={"ale": 40, "bread": 400}, hovels=HOVELS, until=14000)
CASES["brewery_long"] = dict(builds=[(76, 218, 322)], give={"hops": 40}, until=15000)
# more wood (hovels cost 6) so that housing grows; inns then serve more people
for n in (1, 2):
    CASES[f"inn{n}_huge"] = dict(builds=[(92, 218 + 7 * i, 314) for i in range(n)], give={"ale": 40, "bread": 400},
                                 hovels=HOVELS, until=14000, extra=[(3, "pending 1 wood 400")])
# held-out chain: wheat farm (site 211,351) -> mill (218,322) -> bakery (222,322) -> granary (222,327).
# People get apples so they stay (a town whose people leave stalled this window); bread made = the sum
# of bread increases (eating takes 1 at a time).
CASES["chain"] = dict(builds=[(70, 211, 351), (74, 218, 322), (75, 222, 322)], give={"apples": 200},
                      granary=(222, 327), until=15000)
CASES["inn1_noale"] = dict(builds=[(92, 218, 314)], give={"bread": 300})


def run_case(lab, builds, give, granary=(212, 336), until=12000, seed=None, rations=2, hovels=None, extra=()):
    steps = clean_start() + base() + list(extra)
    if hovels:
        steps += [(620 + i, f"build 54 {x} {y}") for i, (x, y) in enumerate(hovels)]
    steps.append((602, f"build 80 {granary[0]} {granary[1]}"))
    for i, (T, x, y) in enumerate(builds):
        steps.append((606 + i, f"build {T} {x} {y}"))
    for g, n in give.items():
        steps.append((604, f"pending 1 {g} {n}"))
    steps.append((605, f"rations {rations}"))
    kw = {"seed": seed} if seed else {}
    run, ok = play(lab, steps, until, every=10, units_every=500, buildings_every=2000, **kw)
    series, workers = [], {}
    for s in run.snaps:
        st = s["state"]
        series.append([s["tick"], {g: st["stock"][g] for g in G}, {g: st["pending"][g] for g in G},
                       st["people"], s["popularity"], st["housing"]])
        for u in s.get("units", []):
            if u[1] == 1:
                workers.setdefault(str(s["tick"]), {}).setdefault(u[2], []).append([u[0], u[3], u[4]])
    blds = [b for b in run.snaps[-1].get("buildings", []) if b[1] == 1] if "buildings" in run.snaps[-1] else None
    return {"cfg": dict(builds=builds, give=give, granary=granary), "finished": ok,
            "failed": [r["cmd"] for r in run.failed], "series": series, "workers": workers,
            "buildings": [b for s in run.snaps if "buildings" in s for b in s["buildings"] if b[1] == 1][-30:]}


if __name__ == "__main__":
    lab = Lab(PID)
    path = os.path.join(SCR, "process.json")
    out = json.load(open(path)) if os.path.exists(path) else {}
    for label in (sys.argv[1:] or CASES):
        out[label] = run_case(lab, **CASES[label])
        s = out[label]["series"]
        print(label, out[label]["finished"], out[label]["failed"], s[-1][1], flush=True)
        json.dump(out, open(path, "w"))
