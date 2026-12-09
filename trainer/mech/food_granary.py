"""food_granary: granary capacity. Food is put on its way with `pending 1 GOOD N` (it arrives about
1 per 4 ticks into each granary) and nobody eats (rations 0). The stock plateaus at the capacity and
the rest stays pending. Cases: 1, 2 or 3 granaries (each next one must touch a granary: reason 7), one food or three.
Writes SCR/granary.json: {label: [[tick, {food: stock}, {food: pending}]]}.
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.food_common import *

CASES = {
    "g1_bread": ([(212, 336)], {"bread": 3000}),
    "g2_bread": ([(212, 336), (216, 336)], {"bread": 3000}),
    "g1_mix": ([(212, 336)], {"bread": 1000, "apples": 1000, "cheese": 1000}),
    # a full granary (250 bread arrive first) and an apple orchard delivering to it: what happens to apples
    "full_orchard": ([(166, 344)], {"bread": 260}, [(606, "build 72 163 351")]),
    "g3_bread": ([(212, 336), (216, 336), (220, 336)], {"bread": 3000}),
}

if __name__ == "__main__":
    lab = Lab(PID)
    path = os.path.join(SCR, "granary.json")
    out = json.load(open(path)) if os.path.exists(path) else {}
    for label in (sys.argv[1:] or CASES):
        grans, food, *extra = CASES[label]
        steps = clean_start() + base(stockpiles=False) + [(601 + 100 * i, f"build 80 {x} {y}") for i, (x, y) in enumerate(grans)]
        steps += [(605, f"pending 1 {g} {n}") for g, n in food.items()] + [(605, "rations 0")]
        steps += extra[0] if extra else []
        run, ok = play(lab, steps, 13000, every=50)
        out[label] = [[s["tick"], {g: s["state"]["stock"][g] for g in FOODS}, {g: s["state"]["pending"][g] for g in FOODS}]
                      for s in run.snaps]
        s = out[label]
        print(label, ok, [r for r in run.failed], [(x[0], x[1]) for x in s[::20]], flush=True)
        json.dump(out, open(path, "w"))
