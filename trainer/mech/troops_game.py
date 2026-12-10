"""The knights-and-horse-archers game (atlas/mechanics/troops.md), in window PID.

    python3 -m mech.troops_game PID OUT.pkl

Phase A: the benchmark's rules (a 24,000-tick no-rush at tick 1, no families, seed bench.SEED), goods
given at tick 1: 60,000 gold, 140 wood and 20 stone (wood counts in before stone, and the start's
stockpile has 4 piles of 48: more wood leaves stone no pile), 3,000 bread, 20 swords and 20 metal
armour. Run to tick 1500, then the base is placed by searching sites near the keep: granary,
armoury, mercenary post, 3 stables, 5 hovels, then the barracks (some sites `check` accepts are
not placed by the build command: the search goes on until one is).
Phase B (planned into the same game, run flat out to 25,300):
  - tick 20000, during the no-rush: one horse archer and one knight;
  - tick 24010, after it: 12 knights and 12 horse archers on the one tick;
  - then one knight and one horse archer try every 10 ticks to 25,200;
  - a snapshot with units every 5 ticks over 19,990-20,400 and 23,990-25,300.
The results go to OUT.pkl for mech.troops_analyse.
"""
import json
import pickle
import sys
import time

from bench import SEED
from mech.lab import Lab
from mech.troops_lib import agent


def main():
    pid, out = int(sys.argv[1]), sys.argv[2]
    a = agent(pid)
    steps = [(1, "norush 24000"), (1, "pending 1 gold 60000"), (1, "pending 1 stone 20"),
             (1, "pending 1 wood 140"), (1, "pending 1 bread 3000"),
             (1, "pending 1 swords 20"), (1, "pending 1 metal_armor 20"), (1500, "speed 20")]
    Lab(pid).game(steps, until=1500, seed=SEED, norush=False)
    a("speed 20")
    pts = sorted(((x, y) for x in range(150, 250, 2) for y in range(285, 385, 2)),
                 key=lambda p: (p[0] - 200) ** 2 + (p[1] - 331) ** 2)

    def place(typ):
        for x, y in pts:
            if a(f"check {typ} {x} {y}").get("can_build"):
                r = man_raw(a, f"build {typ} {x} {y}")
                print(typ, x, y, json.dumps(r)[:160], flush=True)
                if r.get("placed"):
                    return r
                if "afford" in r.get("error", ""):
                    return None

    for t in [80, 81, 86, 65, 65, 65, 54, 54, 54, 54, 54, 87]:
        a("speed 90")
        place(t)
        a("speed 20")

    steps = [(20000, "command 31 74 0"), (20000, "command 31 28 0")]
    steps += [(24010, "command 31 28 0")] * 12 + [(24010, "command 31 74 0")] * 12
    for t in range(24020, 25210, 10):
        steps += [(t, "command 31 28 0"), (t, "command 31 74 0")]
    snaps = list(range(19990, 20400, 5)) + list(range(23990, 25300, 5))
    plan = [f"at {t} {c}" for t, c in steps] + [f"at {t} snapshot units buildings" for t in snaps]
    plan.append("at 25301 speed 20")
    a("plan clear")
    for c in plan:
        a(c)
    a("plan arm")
    a("speed 100000")
    while a("plan")["pending"]:
        time.sleep(0.5)
    a("speed 20")
    pickle.dump(a("results 0 10000000", 600)["results"], open(out, "wb"))


def man_raw(a, cmd):
    try:
        return a(cmd)
    except RuntimeError as e:
        return {"ok": False, "error": str(e)}


if __name__ == "__main__":
    main()
