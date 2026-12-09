"""Replay a game recorded with play.py, offline, in the same settings, and compare it tick by tick.

    python3 play_replay.py runs/play-2-26368.jsonl PID [--speed 100000]
    python3 play_replay.py runs/play-2-26368.jsonl --export FILE.json [--title "..."]

--export writes the replay as one file (settings, seed, commands, the recorded town) for the
replay player on Windows (shc-bridge/tools/replay_gui.py), and plays nothing.

Offline a command runs on the frame it is issued, so each recorded command is planned at its own
tick with the recorded seed, preset, no-rush and families setting. The town recorded 4 times a
second is compared with snapshots at the same ticks; the recorder's reads can lag the tick by up
to 2, so a field matches when it equals the replay's at t, t+1 or t+2.
"""
import argparse
import json
import time

from bench import PRESET, prepare
from shcbot.agent import Agent

SKIP = {12, 117}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("recording")
    ap.add_argument("pid", type=int, nargs="?")
    ap.add_argument("--export", metavar="FILE")
    ap.add_argument("--title")
    ap.add_argument("--speed", type=int, default=100000)
    ap.add_argument("--norush", type=int, default=24000)
    ap.add_argument("--extra", action="append", default=[], metavar="TICK:CMD",
                    help="a command the recording missed, e.g. 130:'build 80 194 346'")
    a_ = ap.parse_args()
    lines = [json.loads(l) for l in open(a_.recording)]
    seed = next(l["seed"] for l in lines if "seed" in l)
    # A read with no people or housing is a bad read by the recorder, not the game.
    states = [l["state"] for l in lines if l.get("state", {}).get("ok") and l["state"]["housing"] and l["state"]["people"]]
    cmds = [c for l in lines for c in l.get("commands", []) if not c["run"] and c["id"] not in SKIP and c["tick"] > 0]
    want = {}
    for st in states:
        want.setdefault(st["tick"], st)
    ticks = sorted(t for t in want if t > 1)
    if a_.export:
        steps = [{"tick": 1, "cmd": f"norush {a_.norush}"}, {"tick": 1, "cmd": "families off"}]
        for e in a_.extra:
            t, cmd = e.split(":", 1)
            steps.append({"tick": int(t), "cmd": cmd})
        steps += [{"tick": c["tick"], "cmd": f"command {c['id']} " + " ".join(map(str, c["params"]))} for c in cmds]
        steps.sort(key=lambda s_: s_["tick"])       # stable: commands of one tick keep their order
        setup = next(l["setup"] for l in lines if l.get("setup", {}).get("ok"))
        last = want[ticks[-1]]
        json.dump({"format": 1, "title": a_.title or a_.recording, "map": setup["map"],
                   "players": [p["name"] for p in setup["players"]], "raw": PRESET["raw"], "seed": seed,
                   "end": {"tick": ticks[-1], "gold": last["gold"], "people": last["people"], "stock": last["stock"]},
                   "steps": steps,
                   "town": [[t, want[t]["gold"], want[t]["people"]] for t in ticks]},
                  open(a_.export, "w"))
        print(f"{a_.export}: {len(steps)} steps, seed {seed}, ends at tick {ticks[-1]} with {last['gold']} gold, {last['people']} people")
        return
    if a_.pid is None:
        ap.error("PID is needed to play")
    with Agent(a_.pid) as a:
        prepare(a, seed=seed)
        a("plan clear")
        a(f"at 1 speed {a_.speed}")
        a(f"at 1 norush {a_.norush}")
        a("at 1 families off")
        for e in a_.extra:
            t, cmd = e.split(":", 1)
            a(f"at {t} {cmd}")
        for c in cmds:
            a(f"at {c['tick']} command {c['id']} " + " ".join(map(str, c["params"])))
        snap = sorted({t + k for t in ticks for k in range(3)})
        for t in snap:
            a(f"at {t} snapshot")
        a("restart nowait")
        while a("plan")["pending"]:
            time.sleep(0.2)
        res = a("results 0 1000000")["results"]
    bad = [r for r in res if not r["ok"]]
    print(len(cmds), "commands,", len(res), "results,", len(bad), "failed", [(r["tick"], r["cmd"], r.get("error")) for r in bad[:5]])
    town = {}
    for r in res:
        if r["cmd"] == "snapshot" and r["ok"]:
            me = next(p for p in r["reply"]["players"] if p["player"] == 1)
            town[r["tick"]] = {"gold": me["gold"], "people": me["people"], **me["stock"]}
    first, diffs, good, every = None, 0, 0, []
    for t in ticks:
        st = want[t]
        w = {"gold": st["gold"], "people": st["people"], **st["stock"]}
        near = [town[t + k] for k in range(3) if t + k in town]
        if not near:
            continue
        d = {k: (w[k], [n.get(k) for n in near]) for k in w if all(n.get(k) != w[k] for n in near)}
        if d:
            diffs += 1
            first = first or (t, d)
            every.append((t, d))
        elif first is None:
            good = t
    last = ticks[-1]
    got = town.get(last) or town[max(town)]
    print(f"compared {len(ticks)} ticks, {diffs} differ; first difference: {first}; exact through tick {good}")
    for t, d in every[:20]:
        print("  differs at", t, d)
    print(f"end tick {last}: real {want[last]['gold']} g {want[last]['people']} p, replay {got['gold']} g {got['people']} p")


if __name__ == "__main__":
    main()
