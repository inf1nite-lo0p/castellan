"""Which build types make good things / bad things: build each candidate type once (one every 10
ticks from tick 400) on a grid of free spots, with plenty of gold, and read after each build the new
building record (kind), the gold it took, and the game's good/bad-thing counters (block+0x2A60 /
+0x2A5C via `popularity`). Run: python3 mech/fear_types.py [PID]
Writes mech/data/fear_types.json."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa

CANDIDATES = ([160, 163, 166, 169, 175, 176, 177, 180] + list(range(248, 261)) + list(range(270, 287))
              + [t for t in range(301, 331) if t not in (309, 323, 329)] + list(range(332, 339)) + [342, 358]
              + list(range(350, 358)) + list(range(360, 371)) + [190, 194, 210, 211])

if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]) if len(sys.argv) > 1 else PID)
    names = {c[0]: (c[1], c[6]) for c in lab.a("costs")["costs"]}
    spots = [(x, y) for y in range(280, 385, 7) for x in range(170, 300, 7)
             if not (183 <= x <= 230 and 312 <= y <= 350)]
    lab.game([], until=20)
    spots = [s for s in spots if lab.raw(f"check 65 {s[0]} {s[1]}").get("can_build")]
    steps = [(2, "pending 1 gold 60000")]
    plan = []
    for i, t in enumerate(CANDIDATES):
        tick = 400 + 10 * i
        x, y = spots[i]
        steps.append((tick, f"build {t} {x} {y}"))
        plan.append((t, tick, (x, y)))
    end = 400 + 10 * len(CANDIDATES) + 10
    run = rgame(lab, steps, until=end, every=10, buildings_every=10)
    out = {}
    for t, tick, spot in plan:
        a, b = run.at(tick), run.at(tick + 10)
        new = [x for x in b["buildings"] if x[1] == 1 and x not in a["buildings"]]
        res = next((r for r in run.results if r["tick"] == tick and r["cmd"].startswith("build")), None)
        d = dict(spot=spot, kinds=sorted({n[2] for n in new}), n_records=len(new),
                 gold=a["state"]["gold"] - b["state"]["gold"],
                 good=b["popularity"]["good_things"] - a["popularity"]["good_things"],
                 bad=b["popularity"]["bad_things"] - a["popularity"]["bad_things"],
                 ok=res["ok"] if res else None, error=(res or {}).get("error"))
        d["names"] = [names.get(k, ("?",))[0] for k in d["kinds"]]
        out[t] = d
        print(t, d, flush=True)
    os.makedirs(os.path.join(HERE, "data"), exist_ok=True)
    json.dump(out, open(os.path.join(HERE, "data", "fear_types.json"), "w"), indent=1)
