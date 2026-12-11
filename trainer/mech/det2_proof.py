"""Round two's proof: play a set of plans many times, shuffled, in one window, part of the time
with a busy loop on the game's own core, and log every play's fingerprints.

    python3 mech/det2_proof.py PID CORE REPEATS OUT [LOAD_BLOCK]

Plans: econ3 games (ids below; logged plan and fingerprints), replay_46667 (mech/data/det_plans.json,
156 people) and the 300-person human play (runs/bot/human-play-2-13017g.json, read from where it is).
Plays run in blocks of LOAD_BLOCK (default 6): every other block with a spinning process pinned to
CORE (the window's own core), so the game gets about half of it.
One JSON line per play: plan, k, load, gold, people, prints, vs_log (first_diff against the logged
prints, econ3 plans only), secs."""
import json
import os
import random
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from shctrain import evaluator as E                                 # noqa: E402
from shctrain import genome as G                                    # noqa: E402
from mech.det2_lib import logged, first_diff_core                    # noqa: E402

IDS = [2236, 2274, 3159, 2372, 2736, 2419, 2759, 2900, 2947, 2205, 2918, 3014, 2664,
       4228, 4077, 431, 742, 4423]   # (the last five: a build at tick 0)
RUN = "runs/train/econ3"
_cmds = G.commands
G.commands = lambda g: [f"at {t} {c}" for t, c in g["steps"]] if "steps" in g else _cmds(g)


def plans():
    L = logged(RUN, IDS)
    out = {f"econ3_{i}": {"genome": L[i]["genome"], "prints": L[i]["prints"], "log": [L[i]["gold"], L[i]["people"]]} for i in IDS}
    dp = json.load(open(os.path.join(os.path.dirname(__file__), "data", "det_plans.json")))
    out["replay_46667"] = {"genome": dp["replay_46667"]["genome"], "prints": None, "log": None}
    h = json.load(open(__import__("shcbot.local", fromlist=["x"]).data() / "runs/bot/human-play-2-13017g.json"))
    steps = [[s["tick"], s["cmd"]] for s in h["plan"] if s["cmd"] not in E.RULES]
    out["human_13017"] = {"genome": {"steps": steps}, "prints": None, "log": h["score"]}
    return out


def spin(core):
    # (The games run at BelowNormal: a spinner at Normal would take the whole core, so it runs at
    # BelowNormal too and the two share the core, as two games on one core would.)
    ps = (f"$p=[System.Diagnostics.Process]::GetCurrentProcess(); $p.ProcessorAffinity=[IntPtr]{1 << core}; "
          "$p.PriorityClass='BelowNormal'; [Console]::Out.WriteLine($p.Id); [Console]::Out.Flush(); while($true){}")
    h = subprocess.Popen(["powershell.exe", "-NoProfile", "-Command", ps], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    h.winpid = int(h.stdout.readline().strip())
    spin.last = h
    return h


spin.last = None


def stop(hog):
    hog.kill()
    subprocess.run(["taskkill.exe", "/PID", str(hog.winpid), "/F"], capture_output=True)


def main():
    pid, core, reps, out = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
    block = int(sys.argv[5]) if len(sys.argv) > 5 else 6
    P = plans()
    w = E.Window(pid)
    order = [n for n in P for _ in range(reps)]
    random.Random(pid * 7 + int(time.time())).shuffle(order)
    hog = None
    try:
        run(w, P, order, pid, core, block, out)
    finally:
        if spin.last is not None:
            stop(spin.last)


def run(w, P, order, pid, core, block, out):
    hog = None
    with open(out, "a") as f:
        for k, n in enumerate(order):
            load = (k // block) % 2 == 1
            if load and hog is None:
                try:        # (the manager may move a game to another core when it restarts)
                    core = next(g["core"] for g in E.man.call("games", 30)["games"] if g["pid"] == pid)
                except Exception:
                    pass
                hog = spin(core)
                hog.core = core
                time.sleep(1)
            elif not load and hog is not None:
                stop(hog)
                hog = spin.last = None
            t = time.time()
            try:
                r = w.play(P[n]["genome"])
            except Exception as e:     # (a window error, or the manager restarting: the play is thrown away)
                print("ERROR", n, type(e).__name__, e, flush=True)
                if getattr(w, "dead", False):
                    break
                w.clean = False
                time.sleep(20)
                continue
            d = first_diff_core(r.prints, P[n]["prints"]) if P[n]["prints"] else None
            rec = {"plan": n, "pid": pid, "k": k, "load": load, "core": hog.core if hog else None, "gold": r.gold, "people": r.people, "log": P[n]["log"],
                   "vs_log": d, "prints": r.prints, "secs": round(time.time() - t, 2), "win": r.win, "at": round(t)}
            f.write(json.dumps(rec) + "\n")
            f.flush()
            print(k, n, "load" if load else "free", r.gold, r.people, "log", P[n]["log"], "vs_log", d, rec["secs"], flush=True)


if __name__ == "__main__":
    main()
