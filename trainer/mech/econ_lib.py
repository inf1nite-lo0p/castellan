"""Shared helpers for the economy-data checks (mech/econ_*.py): load an agent build into a game
window, and play a benchmark-style game (Aw-Lub, 3k deathmatch, no-rush, no families) with timed
steps, queued lane steps and snapshots with any options.

    from mech.econ_lib import load, game
    load(PID, DLL)                       # an agent build (Windows path) into the window
    res = game(PID, [(10, "build 51 266 266")], until=6000,
               snaps={6000: "economy campfire things timeline"})
    res.snap(6000)["campfire"]

Offline games only, in the windows named on the command line.
"""
import os
import subprocess
import sys
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from bench import PRESET, SEED  # noqa: E402
from shcbot import man  # noqa: E402

BATCH = 200
SHC = str(__import__("shcbot.local", fromlist=["x"]).REPO / "target/i686-pc-windows-msvc/release/shc.exe")


def a(pid, cmd, timeout=600):
    r = man.call(f"agent {pid} {cmd}", timeout)
    if not r.get("ok"):
        raise RuntimeError(f"{pid} {cmd!r}: {r.get('error', r)}")
    return r


def load(pid, dll, tag=None):
    """Unload the window's agent and inject `dll` (a Windows path); `tag`: text its help must have."""
    man.call(f"agent {pid} unload", 30)
    man.call(f"release {pid}", 30)
    for _ in range(20):
        p = subprocess.run([SHC, "--game", str(pid), "inject", "--dll", dll], capture_output=True, text=True)
        if p.returncode == 0:
            break
        time.sleep(1)
    else:
        raise RuntimeError(f"inject failed: {p.stdout} {p.stderr}")
    for _ in range(30):
        r = man.call(f"agent {pid} help", 10)
        if r.get("ok") and (((tag or "economy") in str(r)) if not (tag or "").startswith("!") else tag[1:] not in str(r) and "help" not in str(r.get("error", ""))):     # (an old agent can answer first)
            return r
        time.sleep(0.5)
        if _ % 10 == 9:
            man.call(f"agent {pid} unload", 30)
            man.call(f"release {pid}", 30)
            subprocess.run([SHC, "--game", str(pid), "inject", "--dll", dll], capture_output=True, text=True)
    raise RuntimeError("the agent does not answer")


class Res:
    def __init__(self, results):
        self.results = results
        self.snaps = {r["tick"]: r["reply"] for r in results if r["cmd"].startswith("snapshot") and r["ok"]}

    def snap(self, t):
        return self.snaps[t]

    def steps(self):
        return [r for r in self.results if not r["cmd"].startswith(("snapshot", "speed"))]


def game(pid, steps, until, queue=(), rules=(), snaps=None, seed=SEED, speed=100_000, rules_at_1=("norush 24000", "families off"),
         wait=True, timeout=900):
    """steps: [(tick, cmd)]; queue: [(lane, cmd)]; rules: ["rule ..."]; snaps: {tick: "options"}."""
    a(pid, "quit")
    a(pid, "lobby")
    if a(pid, f"setup raw {PRESET['raw']}")["raw"] != PRESET["raw"]:
        raise RuntimeError("the preset did not load")
    a(pid, f"seed {seed}")
    a(pid, "plan clear")
    plan = [f"at 1 speed {speed}"] + [f"at 1 {r}" for r in rules_at_1] + ["at 1 tax 3"]
    plan += [f"at {t} {c}" for t, c in sorted(steps, key=lambda s: s[0])]
    plan += [f"queue #{lane} {c}" for lane, c in queue]
    plan += list(rules)
    for t, opts in sorted((snaps or {until: ""}).items()):
        plan.append(f"at {t} snapshot {opts}".strip())
    plan.append(f"at {until + 1} speed 20")
    for i in range(0, len(plan), BATCH):
        part = plan[i:i + BATCH]
        for c, r in zip(part, man.send([f"agent {pid} {c}" for c in part], timeout=180)):
            if not r.get("ok"):
                raise RuntimeError(f"cannot plan {c!r}: {r.get('error', r)}")
    t0 = time.time()
    a(pid, "restart nowait")
    if not wait:
        return None
    while True:
        st = a(pid, "plan", timeout=30)
        if not st["pending"] or (st.get("next") and st["next"][0][0] > until + 1):
            break
        if time.time() - t0 > timeout:
            raise RuntimeError("the game did not finish")
        time.sleep(0.1)
    res = Res(a(pid, "results 0 10000000")["results"])
    res.secs = time.time() - t0
    return res
