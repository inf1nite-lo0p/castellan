"""v4_phase_lab: controlled lab towns for the worker phases (econ9 step 4).

  shops  : mech/work_shops town (fletcher, poleturner, blacksmith, armorer; default products), iron at 3500,
           all wood sold at 6000 (wood workshops run dry), wood bought at 8000, iron again at 9500.
  shops2 : the same town making crossbows, pikes and maces (`make` at 1100).
  food   : mech/work_food town (mill, bakery, brewery, tanner, inn, farms); flour/hops/wheat given at known ticks.

    python3 -m mech.v4_phase_lab PID VARIANT [SECONDS] [SPEED]
"""
import sys
from mech.v4_phase_rec import record
from mech import work_shops, work_food

SHOP_ACTIONS = [(3500, "pending 1 iron 4"), (6000, "pending 1 wood 0")] + \
    [(6001 + i, "market sell wood 50") for i in range(6)] + \
    [(8000, "market buy wood 5"), (8001, "market buy wood 5"), (8002, "market buy wood 5"), (9500, "pending 1 iron 6")]


def variant(v):
    if v == "shops":
        return work_shops.steps() + SHOP_ACTIONS, 1150, 12500
    if v == "shops2":
        return work_shops.steps() + SHOP_ACTIONS + [(1110, "make 50 18"), (1111, "make 82 20"), (1112, "make 83 21")], 1150, 12500
    if v == "food":
        acts = [(2700, "pending 1 wheat 4"), (3000, "pending 1 flour 2"), (3001, "pending 1 hops 2"),
                (5000, "pending 1 wheat 3"), (6500, "pending 1 flour 2"), (7000, "pending 1 hops 2")]
        return work_food.steps() + acts, 700, 11000
    raise SystemExit(f"unknown variant {v}")


if __name__ == "__main__":
    pid, v = int(sys.argv[1]), sys.argv[2]
    secs = float(sys.argv[3]) if len(sys.argv) > 3 else 300
    speed = int(sys.argv[4]) if len(sys.argv) > 4 else 90
    steps, t_slow, until = variant(v)
    rec = record(pid, steps, t_slow, until, speed=speed, seconds=secs, name=v)
    c = rec["meta"]["clock"]
    print(v, "polls", len(c), "ticks", c[0][1], "->", c[-1][1], "rate", (c[-1][1] - c[0][1]) / max(1e-9, c[-1][0] - c[0][0]),
          "max gap", max(b[1] - a[1] for a, b in zip(c, c[1:])), rec["meta"]["path"], flush=True)
