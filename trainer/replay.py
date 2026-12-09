"""Replay a saved bot run in a game window, to watch it, and check it is the same game.

    python3 replay.py PID runs/bot/RUN.json              # watch at speed 50 (the human's speed)
    python3 replay.py PID runs/bot/RUN.json --speed 90   # faster; the game's +/- keys work too
    python3 replay.py runs/bot/RUN.json --timeline       # just print what the bot did, when

The game is deterministic: the same plan on the same ticks gives the same game. While it plays,
the replay prints each action as the game runs it; at the end it compares every checkpoint with
the saved run and says whether the replay matched exactly.
"""
import argparse
import json
import sys
import time

from bench import CHECKS, prepare
from shcbot.agent import Agent


def clock(tick, rate=40):
    """No-rush clock as m:ss: it counts 40 ticks a second, so tick 24,000 is 10:00."""
    s = tick / rate
    return f"{int(s // 60)}:{int(s % 60):02d}"


def timeline(run):
    print(f"score {run['score'][0]} gold, {run['score'][1]} people at the no-rush end (tick 24000)")
    for r in run["results"]:
        mark = "" if r["ok"] else f"   <- refused: {r.get('error')}"
        print(f"{clock(r['tick']):>6}  tick {r['tick']:>6}  {r['cmd']}{mark}")
    for name, c in run["checks"].items():
        print(f"{clock(c['tick']):>6}  {name}: gold {c['gold']}, people {c['people']}, "
              f"popularity {c['popularity']}, fear {c['fear']}")


def replay(pid, run, speed, until=None, end_speed=50):
    if "raw" not in run.get("setup", {}) or "seed" not in run:
        sys.exit("this run did not save its preset and seed, so it cannot be replayed exactly")
    with Agent(pid) as a:
        prepare(a, run["setup"]["raw"], run["seed"])
        a("plan clear")
        a(f"at 1 speed {speed}")
        for step in run["plan"]:
            a(f"at {step['tick']} {step['cmd']}")
        checks = {n: t for n, t in CHECKS.items() if until is None or t <= until}
        for t in checks.values():
            a(f"at {t} snapshot")
        # Back to a watchable speed at the end (or at `until`), instead of racing on.
        a(f"at {until if until is not None else max(checks.values()) + 1} speed {end_speed}")
        a("restart nowait")
        seen = 0
        while True:
            res = a(f"results {seen}")
            for r in res["results"]:
                if r["cmd"].startswith("speed"):
                    continue
                if r["cmd"] == "snapshot":
                    st = r["reply"]["state"]
                    print(f"{clock(r['tick']):>6}  checkpoint: gold {st['gold']}, people {st['people']}")
                else:
                    print(f"{clock(r['tick']):>6}  {r['cmd']}" + ("" if r["ok"] else f"   <- refused: {r.get('error')}"),
                          flush=True)
            seen = res["next"]
            if res["pending"] == 0:
                break
            time.sleep(0.2)
        got = a("results 0 100000")["results"]
    same = True
    for name, t in checks.items():
        snap = next(r for r in got if r["tick"] == t and r["cmd"] == "snapshot")["reply"]
        want = run["checks"][name]
        have = {"gold": snap["state"]["gold"], "people": snap["state"]["people"],
                "popularity": snap["state"]["popularity"], "stock": snap["state"]["stock"]}
        diff = {k: (want[k], have[k]) for k in have if want.get(k) != have[k]}
        print(f"{name}: " + ("matches the saved run" if not diff else f"DIFFERS {diff}"))
        same &= not diff
    acts = [r for r in got if r["cmd"] != "snapshot" and not r["cmd"].startswith("speed")]
    if [(r["tick"], r["cmd"], r["ok"]) for r in acts] != [(r["tick"], r["cmd"], r["ok"]) for r in run["results"]]:
        print("the actions' outcomes differ from the saved run")
        same = False
    print("replay is exact" if same else "replay is NOT exact")
    return same


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("args", nargs="+", help="[PID] RUN.json")
    ap.add_argument("--speed", type=int, default=50)
    ap.add_argument("--timeline", action="store_true")
    ap.add_argument("--until", type=int, help="slow to --end-speed at this tick and stop checking after it")
    ap.add_argument("--end-speed", type=int, default=50)
    a = ap.parse_args()
    run = json.load(open(a.args[-1]))
    if a.timeline:
        timeline(run)
        return
    if len(a.args) != 2:
        sys.exit("usage: replay.py PID RUN.json [--speed N] | replay.py RUN.json --timeline")
    sys.exit(0 if replay(int(a.args[0]), run, a.speed, a.until, a.end_speed) else 1)


if __name__ == "__main__":
    main()
