"""Exact gold cost and good/bad-thing count of each decoration type, with the gold inflow over
(pending gold 20000 at tick 2 has all arrived by tick 1000). One build every 20 ticks from 1000;
snapshot 1 tick before and 2 ticks after each build, and the counts again 1500 ticks later (to see
whether anything counts only later, e.g. ponds). Run: python3 mech/fear_types2.py
Writes mech/data/fear_types2.json."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa

TYPES = [160, 161, 162, 163, 164, 165, 166, 167, 168, 169, 170, 171, 175, 176, 177, 180, 301, 302, 303, 304,
         305, 306, 307, 308, 309, 310, 311, 312, 313, 314, 315, 316, 317, 318, 319, 320, 321, 322, 323, 324,
         325, 326, 327, 328, 329, 330, 342]

if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]) if len(sys.argv) > 1 else PID)
    spots = [(x, y) for y in range(280, 385, 7) for x in range(170, 300, 7)
             if not (183 <= x <= 230 and 312 <= y <= 350)]
    lab.game([], until=20)
    spots = [s for s in spots if lab.raw(f"check 65 {s[0]} {s[1]}").get("can_build")]
    steps = [(2, "pending 1 gold 20000")]
    plan, snaps = [], []
    for i, t in enumerate(TYPES):
        tick = 1000 + 20 * i
        x, y = spots[i]
        steps.append((tick, f"build {t} {x} {y}"))
        plan.append((t, tick, (x, y)))
        snaps += [tick - 1, tick + 2]
    snaps.append(1000 + 20 * len(TYPES) + 1500)
    end = 1000 + 20 * len(TYPES) + 1500
    run = rgame(lab, steps, until=end, snapshots=snaps)
    last = run.at(end)
    out = {}
    for t, tick, spot in plan:
        a, b = run.at(tick - 1), run.at(tick + 2)
        new = [x for x in b["buildings"] if x[1] == 1 and x not in a["buildings"]]
        res = next((r for r in run.results if r["tick"] == tick and r["cmd"].startswith("build")), None)
        recs = [x for x in last["buildings"] if x[1] == 1 and (x[3], x[4]) == spot]
        d = dict(spot=spot, kinds=sorted({n[2] for n in new}), gold=a["state"]["gold"] - b["state"]["gold"],
                 good=b["popularity"]["good_things"] - a["popularity"]["good_things"],
                 bad=b["popularity"]["bad_things"] - a["popularity"]["bad_things"],
                 ok=res["ok"] if res else None, error=(res or {}).get("error"), still_there=bool(recs))
        out[t] = d
        print(t, d, flush=True)
    p = last["popularity"]
    total = dict(good_end=p["good_things"], bad_end=p["bad_things"],
                 good_sum=sum(d["good"] for d in out.values()), bad_sum=sum(d["bad"] for d in out.values()),
                 gold_pending_end=last["state"]["pending"]["gold"])
    print(total)
    out["_totals"] = total
    json.dump(out, open(os.path.join(HERE, "data", "fear_types2.json"), "w"), indent=1)
