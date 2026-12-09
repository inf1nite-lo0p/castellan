"""Check the agent's building readouts (`queue wait at:KIND:X:Y:FIELD`, `built:KIND`, `snapshot detail`)
on a known plan.

    python3 -m mech.bld_check PID plain [N]      # the plan N times as it is: gold, people, seconds
    python3 -m mech.bld_check PID detail OUT     # + `snapshot detail` every 200 ticks and waits in spare lanes
    python3 -m mech.bld_check PID cost [N]       # N rounds of: plain, a wait on one building that never comes
                                                 # true, built:KIND, unstaffed:KIND (seconds a game)

The waits go into lanes the plan does not use, hold nothing up and act on nothing: a wait that comes true
is recorded with its tick and what it saw, so it can be lined up with the detail table.
"""
import json
import sys
import time

sys.path.insert(0, __file__.rsplit("/mech/", 1)[0])
from shctrain import evaluator as E, genome as G  # noqa: E402

PLAN = json.load(open("runs/train/econ2/best.json"))["genome"]


def play(w, extra):
    orig = G.commands
    G.commands = lambda g: orig(g) + extra
    try:
        t = time.time()
        r = w.play(PLAN)
        return r, round(time.time() - t, 1)
    finally:
        G.commands = orig


def main():
    pid, mode = int(sys.argv[1]), sys.argv[2]
    w = E.Window(pid)
    if mode == "plain":
        for _ in range(int(sys.argv[3]) if len(sys.argv) > 3 else 2):
            r, secs = play(w, [])
            print("plain", r.gold, r.people, secs, "s", flush=True)
    elif mode == "cost":
        kinds = {"plain": [], "at": ["queue #7 wait at:20:173:340:waiting 1000"], "built": ["queue #7 wait built:30 50"],
                 "unstaffed": ["queue #7 wait unstaffed:30 50"]}
        times = {k: [] for k in kinds}
        play(w, [])                         # (the first game of a window also plays an empty one first)
        for _ in range(int(sys.argv[3]) if len(sys.argv) > 3 else 1):
            for k, extra in kinds.items():
                r, secs = play(w, extra)
                times[k].append(secs)
                print(k, r.gold, r.people, secs, "s", flush=True)
        print({k: round(sum(v) / len(v), 2) for k, v in times.items()})
    elif mode == "detail":
        waits = [
            # lane 4: the quarry at (173, 340): its first block, then a full pile
            "queue #4 wait at:20:173:340:waiting 1", "queue #4 wait at:20:173:340:waiting 48",
            # lane 5: the wheat farm (201, 363): growing, then its first delivery
            "queue #5 wait at:30:201:363:crop 5", "queue #5 wait at:30:201:363:delivered 1",
            "queue #5 wait at:30:201:363:trips 3",
            # lane 6: counts by kind and a mill: two huts, the first mill working, its job under way
            "queue #6 wait built:3 2", "queue #6 wait built:34 1", "queue #6 wait at:34:139:320:working 1",
            "queue #6 wait at:34:139:320:progress 100", "queue #6 wait at:34:139:320:working 1 below",
            # lane 7: a building that never stands holds its lane; nothing after it may run
            "queue #7 wait at:20:1:1:waiting 0", "queue #7 wait tick 10",
        ]
        snaps = [f"at {t} snapshot detail" for t in range(100, E.END, 200)]
        r, secs = play(w, waits + snaps)
        res = w.a("results 0 10000000")["results"]
        out = {
            "gold": r.gold, "people": r.people, "secs": secs, "works": r.works,
            "detail": {x["tick"]: x["reply"]["detail"] for x in res if x["cmd"] == "snapshot detail" and x["ok"]},
            "waits": [x for x in res if x["cmd"].startswith("wait") and x.get("lane", 0) >= 4],
            "pending": w.a("plan")["queued"],
        }
        json.dump(out, open(sys.argv[3], "w"))
        print("detail", r.gold, r.people, secs, "s;", len(out["detail"]), "snapshots;", out["waits"], out["pending"])


if __name__ == "__main__":
    main()
