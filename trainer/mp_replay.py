"""Turn a local multiplayer recording (mp_record.py) into one replay, and play it offline.

    python3 mp_replay.py runs/mp-1                  # summary: seed, players, commands per player
    python3 mp_replay.py runs/mp-1 --plan out.json  # write the replay plan
    python3 mp_replay.py runs/mp-1 --play PID [--speed 50]   # replay it in a game window

Each window recorded the commands its own player issued, with the frame each would run on.
Merged, they are every player's commands; with the game's seed they give the same game. The
replay queues each command one tick before its frame, as its player (`commandas`), in a
skirmish on the same map with the same start positions.
"""
import argparse
import glob
import json
import sys
import time


SKIP = {12, 117}   # 12: the sync check sent every 200 frames; 117: network text, not the simulation


def load(prefix):
    windows = {}
    for path in sorted(glob.glob(prefix + "-*.jsonl")):
        pid = int(path.rsplit("-", 1)[1].split(".")[0])
        windows[pid] = [json.loads(l) for l in open(path)]
    if not windows:
        sys.exit(f"no recordings {prefix}-*.jsonl")
    return windows


def game_of(lines):
    """The last game in a recording: its seed, local player, settings, commands and states.
    A game is a run of states with a local player whose tick keeps rising."""
    t0 = None           # line time where the last game began
    prev = None
    for l in lines:
        st = l.get("state")
        if not st:
            continue
        playing = bool(st.get("ok"))
        if playing and (prev is None or st["tick"] < prev):
            t0 = l["t"]
        prev = st["tick"] if playing else None
    if t0 is None:
        return None
    game = [l for l in lines if l["t"] >= t0 - 1.0]
    states = [l["state"] for l in lines if l["t"] >= t0 and "state" in l and l["state"].get("ok")]
    seeds = [l["seed"] for l in lines if "seed" in l]
    setups = [l["setup"] for l in lines if "setup" in l and l["setup"].get("ok")]
    issued, ran = [], []
    for l in game:
        for c in l.get("commands", []):
            (ran if c["run"] else issued).append(c)
    return {"player": states[-1]["player"], "seed": seeds[-1] if seeds else None,
            "setup": setups[-1] if setups else None, "issued": issued, "ran": ran,
            "states": states, "start_tick": states[0]["tick"]}


def merge(windows):
    games = {pid: game_of(lines) for pid, lines in windows.items()}
    games = {p: g for p, g in games.items() if g}
    seeds = {g["seed"] for g in games.values()}
    plan, players = [], {}
    for pid, g in games.items():
        players[g["player"]] = pid
        for c in g["issued"]:
            if c["frame"] <= 0 or c["run_frame"] <= 0:
                continue
            # Commands issued in the lobby or before the map ran are not part of the game; 12 is
            # the multiplayer sync check the game itself sends every 200 frames.
            if c["tick"] < 0 or c["id"] in SKIP or not 0 <= c["run_frame"] - c["frame"] <= 200:
                continue
            if c["tick"] > g["states"][-1]["tick"] or c["tick"] < 0:
                continue
            params = " ".join(str(p) for p in c["params"])
            plan.append({"tick": c["run_frame"] - 1, "cmd": f"commandas {g['player']} {c['id']} {params}",
                         "player": g["player"], "issued_tick": c["tick"]})
    plan.sort(key=lambda s: (s["tick"], s["player"]))
    return games, seeds, players, plan


def summary(games, seeds, players, plan):
    print("seeds:", seeds, "(must be one)")
    for pid, g in games.items():
        s = g["setup"] or {}
        print(f"window {pid}: player {g['player']}, map {s.get('map')}, issued {len(g['issued'])}, "
              f"ran {len(g['ran'])}, ticks {g['states'][0]['tick']}..{g['states'][-1]['tick']}")
    delays = [s["tick"] + 1 - s["issued_tick"] for s in plan]
    if delays:
        print("network delay (frames):", min(delays), "..", max(delays))
    for s in plan[:40]:
        print(f"  tick {s['tick']:>6}  {s['cmd']}")


def play(pid, games, seeds, plan, speed):
    from shcbot.agent import Agent
    g = next(iter(games.values()))
    setup = g["setup"]
    with Agent(pid) as a:
        a(f"setup map {setup['map']}")
        for p in setup["players"]:
            a(f"setup position {p['player']} {p['position']}")
        a(f"seed {next(iter(seeds))}")
        a("plan clear")
        a(f"at 1 speed {speed}")
        for s in plan:
            r = a.raw(f"at {s['tick']} {s['cmd']}")
            if not r.get("ok"):
                print("cannot plan", s, r.get("error"))
        checks = sorted({st["tick"] for gg in games.values() for st in gg["states"]})[::10]
        for t in checks:
            if t > 1:
                a(f"at {t} snapshot")
        a("restart nowait")
        while a("plan")["pending"]:
            time.sleep(0.5)
        res = a("results 0 100000")["results"]
    bad = [r for r in res if not r["ok"]]
    print(f"{len(res)} results, {len(bad)} failed")
    for r in bad[:20]:
        print("  failed", r["tick"], r["cmd"], r.get("error"))
    # Compare each window's own recorded town with the same player in the replay, at the same
    # tick. The recorder read state about 4 times a second while the game ran, so a reading can
    # straddle a tick; compare the simulation's values (not the screen's tax and popularity).
    snaps = {r["tick"]: r["reply"] for r in res if r["cmd"] == "snapshot" and r["ok"]}
    keys = ("gold", "people", "housing")
    for gg in games.values():
        same = diff = 0
        for st in gg["states"]:
            snap = snaps.get(st["tick"])
            if not snap:
                continue
            mine = next((p for p in snap["players"] if p["player"] == gg["player"]), None)
            if mine is None:
                continue
            want = {**{k: st.get(k) for k in keys}, **st["stock"]}
            have = {**{k: mine.get(k) for k in keys}, **mine["stock"]}
            d = {k: (want[k], have[k]) for k in want if want[k] != have[k]}
            if not d:
                same += 1
            else:
                diff += 1
                if diff <= 5:
                    print(f"  player {gg['player']} differs at tick {st['tick']}: {d}")
        print(f"player {gg['player']}: {same} checkpoints match, {diff} differ")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("prefix")
    ap.add_argument("--plan")
    ap.add_argument("--play", type=int)
    ap.add_argument("--speed", type=int, default=50)
    a = ap.parse_args()
    games, seeds, players, plan = merge(load(a.prefix))
    summary(games, seeds, players, plan)
    if a.plan:
        json.dump(plan, open(a.plan, "w"), indent=1)
    if a.play:
        play(a.play, games, seeds, plan, a.speed)


if __name__ == "__main__":
    main()
