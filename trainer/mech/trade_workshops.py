"""Long runs of each weapon workshop at a short distance: inputs used and items made over time.

    python3 mech/trade_workshops.py [NAME ...]
Each config: trade layout (mech/trade_setup.SETUP), 200 iron given, a workshop built at tick 1100
next to the stockpile/armory, its product set with command 33 (middle param = good id), run to
UNTIL with snapshots every 50 ticks (no units: unit snapshots slow late games down a lot). Writes OUT/ws_NAME.json with the goods changes and
the worker's stationary periods. A control (no workshop) gives the baseline wood/iron.
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.trade_common import *
from mech.trade_trace import trace, worker_path, stays, WATCH

POS = (216, 322)
CONFIGS = {
    "bows": (50, 17), "crossbows": (50, 18), "fletcher_default": (50, None),
    "spears": (82, 19), "pikes": (82, 20), "poleturner_default": (82, None),
    "maces": (83, 21), "swords": (83, 22), "blacksmith_default": (83, None),
    "metal_armor": (84, 24),
}
UNTIL = 16000

if __name__ == "__main__":
    names = sys.argv[1:] or list(CONFIGS)
    for n in names:
        T, good = CONFIGS[n]
        run, bid, stamp, kind = trace(T, POS[0], POS[1], good, UNTIL, step=50, units=False)
        res = {"type": T, "good": good, "kind": kind, "id": bid, "stamp": stamp,
               "failed": [r for r in run.failed],
               "changes": {g: [c for c in run.changes(g) if c[0] > 1102] for g in WATCH},
               "stays": stays(worker_path(run, 1100), 100)}
        json.dump(res, open(f"{OUT}/ws_{n}.json", "w"))
        made = {g: v[-1][1] for g, v in res["changes"].items() if v and g not in ("wood", "iron")}
        print(n, "kind", kind, "made", made, "wood", [c[0] for c in res["changes"]["wood"]][:30],
              "iron-", [c[0] for c in res["changes"]["iron"] if c[2] < 0][:30], flush=True)
