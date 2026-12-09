"""Referee for the economy benchmark: Aw-Lub ("aw lub watchers"), you at start position 0,
Sultan at 2, no fighting. A run is scored on gold at the no-rush end, people breaking ties.

The no-rush end is tick 24,000: the game's 10-minute no-rush counts 40 ticks a second (the
"No Rush" bar in the user's game emptied exactly at the start of Jan 1184, 30 months = 24,000
ticks after the Jul 1181 start, while the game ran at speed 50). The user's 6,377 gold / 342
people was read then. `plus_2` is 2 such minutes later (28,800); there is no exact human number
for it.

A plan is a list of timed actions: [{"tick": T, "cmd": "build 54 190 318"}, ...]. The agent runs
each one inside the game right after tick T (`at`), and the game is deterministic, so a plan
gives the same game every time, at any speed. Every run is saved (plan, what each action did,
the checkpoints) so it can be replayed and watched: see replay.py.

    python3 bench.py PID                     # no actions: the floor
    python3 bench.py PID plan.json           # score a plan (fast)
    python3 bench.py PID plan.json --speed 50   # the same game at the human's speed
"""
import argparse
import json
import os
import sys
import time

from shcbot.agent import Agent, AgentError

MAP = "aw lub watchers"
ME, RIVAL = 1, 2
CHECKS = {"no_rush": 24_000, "plus_2": 28_800}
# The human reference: the user's own game in exactly this setup, seed and rules
# (runs/play-2-26368.jsonl, 8 Dec 2026; it replays exactly: play_replay.py, and scored here as a
# plan, runs/play-2-plan.json, it gives the same): 13,017 gold and 304 people at tick 24,000.
# The benchmark uses that game's seed, so a run is compared with the human on the same game, with
# the same randomness. The same commands on seed 1181 (the benchmark's seed before) give only
# 9,796 / 301: a plan is tuned to its seed, so other seeds are for testing how general a learned
# policy is, not for comparing with this number. An earlier reference was 9,340 / 351 (the user's
# older 2k game's commands replayed here). plus_2 has no human number.
HUMAN = {"no_rush": {"gold": 13017, "people": 304}}
# The rules of the human's game, as multiplayer has them: a 10-minute no-rush (no troops, the AI
# builds no army meanwhile) and no families out of hovels. Every run gets them at tick 1.
RULES = ["norush 24000", "families off"]
FAST = 100_000          # flat out: about 8,000 ticks a second
RUNS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "runs", "bot")


# The benchmark's game: a skirmish preset saved from the game's own skirmish screen (the whole
# settings block, `setup raw`): Aw-Lub, 3k deathmatch, you vs the Sultan with an advantage.
# Every run uses the same seed, so plans are compared on the same game; a run saves its preset
# and seed for its replay.
PRESET = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "presets",
                                     "aw-lub-3k-deathmatch.json")))
SEED = 1087535668      # the human reference game's seed (before 8 Dec 2026: 1181)


def prepare(a, raw=None, seed=None):
    """Set up the game the way a real skirmish starts, with no menu clicks: to the main menu,
    open the offline skirmish lobby as the menu does, load the preset and the seed. `restart`
    then starts it (and can start it again and again). Returns (setup, seed) for the run."""
    raw, seed = raw or PRESET["raw"], SEED if seed is None else seed
    a("quit")
    a("lobby")
    if a(f"setup raw {raw}")["raw"] != raw:
        raise AgentError("the preset did not load")
    got = a("setup")
    a(f"seed {seed}")
    return {"raw": raw, **{k: got[k] for k in ("map", "you", "options", "players")}}, seed


def run(a, plan, speed=FAST, end_speed=50, seed=None, raw=None):
    """Play `plan` from a fresh start; return the scored run (plan, results, checkpoints)."""
    setup, seed = prepare(a, raw=raw, seed=seed)
    a("plan clear")
    a(f"at 1 speed {speed}")
    for rule in RULES:
        if not any(s["tick"] == 1 and s["cmd"] == rule for s in plan):
            a(f"at 1 {rule}")
    for step in sorted(plan, key=lambda s: s["tick"]):
        r = a.raw(f"at {step['tick']} {step['cmd']}")
        if not r.get("ok"):
            raise AgentError(f"plan step {step}: {r.get('error')}")
    for t in CHECKS.values():
        a(f"at {t} snapshot")
    a(f"at {max([*CHECKS.values(), *(s['tick'] for s in plan)]) + 1} speed {end_speed}")
    t0 = time.time()
    a("restart nowait")
    while a("plan")["pending"]:
        time.sleep(0.05 if speed > 1000 else 0.5)
    results = a("results 0 100000")["results"]
    secs = round(time.time() - t0, 1)
    checks = {}
    for name, t in CHECKS.items():
        snap = next((r for r in results if r["tick"] == t and r["cmd"] == "snapshot"), None)
        if snap is None or not snap["ok"]:
            raise AgentError(f"no snapshot at tick {t}")
        st, pop = snap["reply"]["state"], snap["reply"]["popularity"]
        checks[name] = {"tick": t, "gold": st["gold"], "people": st["people"],
                        "popularity": st["popularity"], "fear": pop["fear"],
                        "work_speed": pop["work_speed"], "stock": st["stock"]}
    actions = [r for r in results if r["cmd"] != "snapshot" and not r["cmd"].startswith("speed")
               and r["cmd"] not in RULES]
    s = checks["no_rush"]
    return {"score": [s["gold"], s["people"]], "checks": checks,
            "vs_human": {k: {"gold": checks[k]["gold"] - HUMAN[k]["gold"],
                             "people": checks[k]["people"] - HUMAN[k]["people"]} for k in HUMAN},
            "plan": plan, "results": actions,
            "failed": sum(1 for r in actions if not r["ok"]),
            "seconds": secs, "speed": speed, "setup": setup, "seed": seed}


def save(res, name=None):
    os.makedirs(RUNS, exist_ok=True)
    name = name or time.strftime("%Y%m%d-%H%M%S")
    path = os.path.join(RUNS, f"{name}-{res['score'][0]}g.json")
    with open(path, "w") as f:
        json.dump(res, f, indent=1)
    return path


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("pid", type=int)
    ap.add_argument("plan", nargs="?")
    ap.add_argument("--speed", type=int, default=FAST)
    ap.add_argument("--name")
    ap.add_argument("--seed", type=int, help=f"random seed (default {SEED}, the benchmark's)")
    ap.add_argument("--preset", help="another preset file (presets/*.json) instead of 3k deathmatch")
    args = ap.parse_args()
    plan = json.load(open(args.plan)) if args.plan else []
    if isinstance(plan, dict):          # a saved run: take its plan
        plan = plan["plan"]
    with Agent(args.pid) as a:
        try:
            res = run(a, plan, speed=args.speed, seed=args.seed,
                      raw=json.load(open(args.preset))["raw"] if args.preset else None)
        except AgentError as e:
            sys.exit(f"run failed: {e}")
    path = save(res, args.name)
    print(json.dumps({k: res[k] for k in ("score", "vs_human", "failed", "seconds", "speed")}))
    print("saved", path)


if __name__ == "__main__":
    main()
