"""food_common: shared helpers for the food-area experiments (mech/food_*.py).

clean_start(): plan steps that remove the starting food/drink goods still on their way
(bread 200, hops 20, wheat 25, ale 10, stone, iron, pitch) so stores only show what our buildings make.
deliveries(run, good): [(tick, +n)] increases of a good in store.
"""
import os, sys, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab, save  # noqa

PID = 28596
SCR = "/tmp/claude-1000/s/882669978045/scratchpad"
FOODS = ["bread", "cheese", "meat", "apples"]


START_GOODS = ("bread", "hops", "wheat", "ale", "stone", "iron", "pitch")
STOCKPILES = [(209, 325), (204, 330)]  # each `build 52` there adds 4 more stockpile tiles (the start's 4 fill up)


def clean_start(t=2, keep=()):
    """Zero the starting goods still pending (all but wood and gold) so they do not fill the stores."""
    return [(t, f"pending 1 {g} 0") for g in START_GOODS if g not in keep]


def base(t=600, hovels=((190, 330), (185, 330)), stockpiles=True):
    """Hovels (housing) and two more stockpile builds, at tick t (wood has arrived by 600)."""
    st = [(t, f"build 54 {x} {y}") for x, y in hovels]
    if stockpiles:
        st += [(t + 1, f"build 52 {x} {y}") for x, y in STOCKPILES]
    return st


def deliveries(run, good):
    return [(t, d) for t, v, d in run.changes(good) if d > 0]


def unit_track(run, uid):
    """[(tick, kind, x, y)] of one unit across snapshots that list units."""
    out = []
    for s in run.snaps:
        if "units" in s:
            for u in s["units"]:
                if u[0] == uid:
                    out.append((s["tick"], u[2], u[3], u[4]))
    return out


def dump(name, obj):
    path = os.path.join(SCR, name)
    json.dump(obj, open(path, "w"))
    return path


def play(lab, steps, until, **kw):
    """lab.game(...) that notices a stalled game (seen on this window past ~16,000 ticks: ticks stop
    advancing though the game answers). Returns (Run, finished: bool); a stalled run holds what it got."""
    import time
    from mech.lab import Run
    lab.stop()
    lab.game(steps, until, wait=False, **kw)
    last, same, t0 = -1, 0, time.time()
    while True:
        time.sleep(2)                     # poll gently: fewer agent calls while the game runs
        if lab.a("plan")["pending"] == 0:
            ok = True
            break
        t = lab.a("state")["tick"]
        same = same + 1 if t == last else 0
        last = t
        if same >= 3 or time.time() - t0 > 600:
            ok = False
            break
    return Run(lab.a("results 0 10000000")["results"]), ok
