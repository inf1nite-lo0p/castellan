"""work_food: one food town, its building and worker records read live (~10 reads a second).

Town (player 1, Aw-Lub 3k, seed 1181): starting hops/wheat/ale/bread etc. zeroed, 2 hovels, 2 extra
stockpile builds, granary (212,336), armory (212,316), wheat farm (211,351), hops farm (223,351),
orchard (199,351), dairy (187,351), mill (218,322), bakery (222,322), brewery (226,322),
inn (218,314), tanner (230,322). The processing buildings start with no input; inputs are given live
(`pending`) at the ticks in ACTIONS so each building is seen waiting, then working; then the
bakery, inn and mill are put to sleep and woken (ACTIONS). food1 was an earlier run whose live
`pending` actions failed (inputs then came only from the farms).

    python3 mech/work_food.py PID NAME [SECONDS] [SPEED]
Writes SCR/work_NAME.pkl.gz (see work_lib). A NAME starting with inn1 plays ACTIONS_INN1 instead.
"""
import sys
from mech.work_lib import start, sample, save_rec
from mech.food_common import clean_start, base

BUILDS = [(80, 212, 336), (81, 212, 316), (70, 211, 351), (71, 223, 351), (72, 199, 351), (73, 187, 351),
          (74, 218, 322), (75, 222, 322), (76, 226, 322), (92, 218, 314), (85, 230, 322)]
ACTIONS = {2700: "pending 1 wheat 4", 3000: "pending 1 flour 2", 3001: "pending 1 hops 2",
           3500: "pending 1 ale 5", 6000: "sleep 17 on", 7500: "sleep 17 off", 8000: "sleep 22 on",
           9000: "sleep 22 off", 9500: "sleep 34 on", 10500: "sleep 34 off"}
# variant "inn1": one ale only (the inn runs dry), farms/dairy/tanner put to sleep and woken
ACTIONS_INN1 = {2700: "pending 1 ale 1", 7000: "sleep 30 on", 8000: "sleep 30 off", 9000: "sleep 33 on",
                10000: "sleep 33 off", 11000: "sleep 16 on", 12000: "sleep 16 off"}
T0 = 700


def steps():
    s = clean_start() + base() + [(3, "pending 1 wood 300")]
    s += [(602 + i, f"build {T} {x} {y}") for i, (T, x, y) in enumerate(BUILDS)]
    return s


if __name__ == "__main__":
    pid, name = int(sys.argv[1]), sys.argv[2]
    secs = float(sys.argv[3]) if len(sys.argv) > 3 else 200
    speed = int(sys.argv[4]) if len(sys.argv) > 4 else 50
    info = start(pid, steps(), T0, buildings_every=None)
    print("failed", info["failed"])
    print("buildings", info["buildings"])
    acts = ACTIONS_INN1 if name.startswith("inn1") else ACTIONS
    rec = sample(pid, secs, speed, acts)
    print("last tick", rec["meta"]["last_tick"], "log", rec["meta"]["log"])
    print(save_rec(rec, name))
