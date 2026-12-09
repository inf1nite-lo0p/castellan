"""A small town whose buildings each show one state, read with the agent's building readouts.

Player 1, Aw-Lub 3k, the benchmark seed: the food town of mech/work_food.py (granary, wheat and hops
farms, orchard, dairy, mill, bakery, brewery, inn) plus a quarry with no ox tether, an iron mine and a
woodcutter's hut. The mill gets 4 wheat at 2700 and the inn 5 ale at 3500 (`pending`); the bakery is put
to sleep 6000-7500. `snapshot detail` every 100 ticks, and waits on the buildings' fields in lanes 0-7
(each wait holds its lane until true and is recorded with its tick and what it saw).

    python3 -m mech.bld_town PID OUT.json
    python3 -m mech.bld_town PID OUT.json bare      # the town alone: no waits, no detail (any agent)
"""
import json
import sys
import time

sys.path.insert(0, __file__.rsplit("/mech/", 1)[0])
from shctrain import evaluator as E, genome as G  # noqa: E402
from mech.food_common import clean_start, base  # noqa: E402

BUILDS = [(80, 212, 336), (70, 211, 351), (71, 223, 351), (72, 199, 351), (73, 187, 351), (74, 218, 322),
          (75, 222, 322), (76, 226, 322), (92, 218, 314), (56, 173, 340), (90, 172, 323), (51, 166, 260)]
ACTIONS = {2700: "pending 1 wheat 4", 3500: "pending 1 ale 5", 6000: "sleep 17 on", 7500: "sleep 17 off"}
WAITS = [
    ["wait at:20:173:340:waiting 1", "wait at:20:173:340:waiting 48"],          # quarry, no ox
    ["wait at:34:218:322:working 1", "wait at:34:218:322:progress 200", "wait at:34:218:322:working below 1"],
    ["wait at:22:218:314:drink 1", "wait at:22:218:314:drink down 5"],          # inn
    ["wait at:17:222:322:asleep 1", "wait at:17:222:322:asleep below 1",       # bakery asleep 6000-7500
     "wait at:17:222:322:working 1", "wait at:17:222:322:working below 1"],
    ["wait at:30:211:351:crop 2", "wait at:30:211:351:phase 2", "wait at:30:211:351:delivered 2"],
    ["wait at:5:172:323:waiting 1", "wait at:5:172:323:waiting below 1"],      # iron mine
    ["wait at:3:166:260:held:logs 2", "wait at:3:166:260:waiting 3", "wait at:3:166:260:held:wood below 1"],
    ["wait built:20 1", "wait at:20:173:340:missing below 1", "wait at:18:226:322:working still 3000"],
]
END = 20_000


BARE = len(sys.argv) > 3 and sys.argv[3] == "bare"


def commands(_):
    s = clean_start() + base() + [(3, "pending 1 wood 300"), (4, "pending 1 stone 100")]
    s += [(602 + i, f"build {T} {x} {y}") for i, (T, x, y) in enumerate(BUILDS)]
    s += sorted(ACTIONS.items())
    if not BARE:
        s += [(t, "snapshot detail") for t in range(100, END, 100)]
    out = [f"at {t} {c}" for t, c in s]
    for lane, ws in enumerate([] if BARE else WAITS):
        out += [f"queue #{lane} {w}" for w in ws]
    return out


def main():
    pid, path = int(sys.argv[1]), sys.argv[2]
    w = E.Window(pid)
    orig = G.commands
    G.commands = commands
    try:
        t = time.time()
        r = w.play({"lanes": [], "timed": []})
    finally:
        G.commands = orig
    res = w.a("results 0 10000000")["results"]
    out = {
        "secs": round(time.time() - t, 1), "works": r.works, "gold": r.gold, "people": r.people,
        "failed": [x for x in res if not x["ok"]][:20],
        "detail": {x["tick"]: x["reply"]["detail"] for x in res if x["cmd"] == "snapshot detail" and x["ok"]},
        "waits": [x for x in res if x["cmd"].startswith("wait")],
        "queued": w.a("plan")["queued"],
    }
    json.dump(out, open(path, "w"))
    print("gold", r.gold, "people", r.people, out["secs"], "s;", len(out["detail"]), "snapshots; failed", out["failed"])
    for x in out["waits"]:
        print(x["lane"], x["tick"], x["cmd"], x["reply"]["saw"])
    print("still queued", out["queued"])


if __name__ == "__main__":
    main()
