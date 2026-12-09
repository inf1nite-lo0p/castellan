"""work_shops: the weapon workshops, their building and worker records read live.

Town: trade layout (mech/trade_setup.SETUP: 2 stockpile builds, market (212,334), granary (200,316),
armory (212,316)), then fletcher (216,322), poleturner (221,322), blacksmith (226,322),
armorer (231,322) at tick 1100. No iron at first (blacksmith and armorer wait), wood from the start.
Planned actions (ACTIONS): iron given at 3500; the wood is all sold and its arrivals stopped at 6000
(fletcher and poleturner run dry), wood given again at 8000; the fletchers slept 9500-11000; more iron at 11500.
shops1 was an earlier run (its `pending` failed and the game raced ahead; not used).

    python3 mech/work_shops.py PID NAME [SECONDS] [SPEED]
"""
import sys
from mech.work_lib import start, sample, save_rec
from mech.trade_setup import SETUP

BUILDS = [(50, 216, 322), (82, 221, 322), (83, 226, 322), (84, 231, 322)]
T0 = 1150
ACTIONS = {3500: "pending 1 iron 4", 6000: "pending 1 wood 0", 6001: "market sell wood 50",
           6002: "market sell wood 50", 6003: "market sell wood 50", 6004: "market sell wood 50",
           6005: "market sell wood 50", 6006: "market sell wood 50", 8000: "market buy wood 4",
           9500: "sleep 12 on", 11000: "sleep 12 off", 11500: "pending 1 iron 6"}


def steps():
    s = SETUP(1000)
    s += [(1100 + i, f"build {T} {x} {y}") for i, (T, x, y) in enumerate(BUILDS)]
    return s


if __name__ == "__main__":
    pid, name = int(sys.argv[1]), sys.argv[2]
    secs = float(sys.argv[3]) if len(sys.argv) > 3 else 300
    speed = int(sys.argv[4]) if len(sys.argv) > 4 else 50
    info = start(pid, steps(), T0)
    print("failed", info["failed"])
    print("buildings", [b for b in info["buildings"] if b[2] not in (10, 1)])
    rec = sample(pid, secs, speed, ACTIONS)
    print("last tick", rec["meta"]["last_tick"], "log", rec["meta"]["log"])
    print(save_rec(rec, name))
