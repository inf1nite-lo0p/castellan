"""Several woodcutter huts in one game (each gets its own worker); units + wood every 20 ticks.
Per worker: the hut it belongs to (first stop next to a hut), its chop stand tiles, its stockpile visits
(the tick it stops at the stockpile) and the cycle period between visits.

    python3 -m mech.raw_materials_wc_multi X,Y [X,Y ...] [--until N] [--tag T]
Writes SCRATCH/wc_multi_TAG.json.
"""
import json
import os
import sys
from mech.raw_materials_common import Lab, PID, SCRATCH, game, zero_pending, tracks
from mech.raw_materials_wc_long import deliveries, stops

STOCK = (203, 324, 209, 330)   # tiles where workers unload (pile area of the first stockpile)


def at_stock(p):
    return STOCK[0] <= p[2] <= STOCK[2] and STOCK[1] <= p[3] <= STOCK[3]


def analyse(run):
    res = {}
    for uid, tr in tracks(run, kinds={3}).items():
        st = stops(tr, hold=60)
        visits = [s for s in st if at_stock((0, 0, s[2], s[3]))]
        # merge consecutive stock stops
        v2 = []
        for s in visits:
            if v2 and s[0] - v2[-1][1] < 100:
                v2[-1] = (v2[-1][0], s[1], s[2], s[3])
            else:
                v2.append(s)
        res[uid] = {"start": tr[0], "stops": st, "stock_visits": v2,
                    "periods": [b[0] - a[0] for a, b in zip(v2, v2[1:])]}
    return res


if __name__ == "__main__":
    until = int(sys.argv[sys.argv.index("--until") + 1]) if "--until" in sys.argv else 12000
    tag = sys.argv[sys.argv.index("--tag") + 1] if "--tag" in sys.argv else "x"
    sites = [tuple(map(int, a.split(","))) for a in sys.argv[1:] if "," in a]
    steps = zero_pending(wood=10 + 3 * len(sites)) + [(150 + 2 * i, f"build 51 {x} {y}") for i, (x, y) in enumerate(sites)]
    lab = Lab(PID)
    run = game(lab, steps, until=until, every=20, units_every=20, speed=3000)
    res = analyse(run)
    out = {"sites": sites, "until": until, "failed": run.failed, "bursts": deliveries(run), "workers": res}
    json.dump(out, open(os.path.join(SCRATCH, f"wc_multi_{tag}.json"), "w"))
    print("elapsed", run.elapsed, run.failed)
    print("bursts", deliveries(run))
    for uid, r in res.items():
        print(uid, "start", r["start"], "visits", [(v[0], v[1]) for v in r["stock_visits"]], "periods", r["periods"])
        print("    stops", [s for s in r["stops"] if not at_stock((0, 0, s[2], s[3]))][:10])
