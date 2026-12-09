"""Does the view affect the simulation? (atlas/mechanics/view.md, item 4)

Plays the same short game (seed 1181, a few builds, until tick 3000, snapshots with units and
buildings at 1000/2000/3000) three times at speed 150:
  A  edge scrolling on (the game as shipped), view untouched by us
  B  edge scrolling off, view untouched
  C  edge scrolling off, while the view is poked around (centre on random tiles, raw pokes of
     x/y, arrow keys posted to the window) as fast as the agent allows
and compares every snapshot (state, popularity, players, units, buildings with stamps).
Usage: python3 mech/view_sim.py PID
"""
import json
import os
import random
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab, Run  # noqa: E402
from mech.view_lib import View  # noqa: E402

STEPS = [(300, "build 54 185 315"), (320, "build 51 112 264"), (340, "build 80 212 325"),
         (600, "build 54 185 320"), (700, "rations 3"), (900, "tax 5")]
UNTIL = 3000
SPEED = 150


def play(lab, v, edge, poke):
    v.edge(edge)
    lab.game(STEPS, until=UNTIL, snapshots=(1000, 2000, 3000), speed=SPEED, wait=False)
    rng = random.Random(7)
    pokes = 0
    t0 = time.time()
    while lab.a("plan")["pending"]:
        if time.time() - t0 > 300:
            raise RuntimeError("plan did not finish")
        if poke:
            k = pokes % 20
            if k == 10:
                v.key("down", rng.choice([0x25, 0x26, 0x27, 0x28]))   # arrow key held ~1 s
            elif k == 19:
                for vk in (0x25, 0x26, 0x27, 0x28):
                    v.key("up", vk)
            else:
                v.centre(rng.randint(120, 280), rng.randint(120, 380))
                v.set(rng.randint(32, 5344), rng.randint(16, 2536))
            pokes += 1
        else:
            time.sleep(0.1)
    run = Run(lab.a("results 0 10000000")["results"])
    return run, pokes


def main(pid):
    lab = Lab(pid)
    v = View(lab)
    out = {}
    for name, edge, poke in (("A", True, False), ("B", False, False), ("C", False, True)):
        run, pokes = play(lab, v, edge, poke)
        out[name] = {"snaps": run.snaps, "failed": run.failed, "pokes": pokes}
        print(name, "pokes", pokes, "failed", len(run.failed),
              "buildings@3000", len(run.at(3000).get("buildings", [])), "units@3000", len(run.at(3000).get("units", [])))
    v.edge(True)
    same = {k: json.dumps(out[k]["snaps"], sort_keys=True) == json.dumps(out["A"]["snaps"], sort_keys=True) for k in out}
    print("identical to A:", same)
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data", "view_sim.json")
    json.dump({"same_as_A": same, "pokes": {k: out[k]["pokes"] for k in out}, "steps": STEPS, "until": UNTIL,
               "speed": SPEED, "A": out["A"]["snaps"]}, open(path, "w"))
    return same


if __name__ == "__main__":
    main(int(sys.argv[1]))
