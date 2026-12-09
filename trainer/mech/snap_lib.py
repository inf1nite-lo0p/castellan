"""Starting every game from one in-memory save (the agent's `save` / `load`), with sound off.

See atlas/mechanics/speed.md, "Snapshot starts made stable (2026-12-09, second try)".

    from mech.snap_lib import SnapWindow0, inject
    inject(pid)                  # this build, as the window's only agent (once per window)
    w = SnapWindow0(pid)
    r = w.play(genome)           # an evaluator.Result, like evaluator.Window.play

The order of commands a game window gets (what the trainer's Window.play should do; SnapWindow0,
the tick-0 save; SnapWindow with AT = 1 is the older, less faithful variant):

  once per window (again after every crash/replacement, and whenever `saved` lacks [0, 0, ...]):
    quit; lobby; setup raw PRESET; peek/poke i32 0x479D58 1000 (ticks per frame, in the lobby);
    sound off  (reply must be "sound": false, "videos": false);
    seed SEED; plan clear;
    at 0 save 0; at 1 speed 100000; at 3000 snapshot; at 3001 speed 20; restart nowait;
    wait until `plan` has nothing pending; check `saved` holds [0, 0, ...]
  every game:
    plan clear;
    at 1 speed 100000; at 1 RULE for each bench.RULES (norush 24000, families off, ...);
    the plan's commands (genome.commands); at T snapshot buildings works detail ...;
    at 24001 speed 20;
    load 0;                      (the game restarts from the save as it goes into tick 0)
    wait until `plan` has nothing due up to 24001; results 0 10000000
  a fresh start save every 500 games (back through the lobby) is what the soak did; not shown needed.
"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from bench import RULES                                             # noqa: E402
from shcbot import man                                              # noqa: E402
from shctrain import evaluator as E                                 # noqa: E402
from shctrain import genome as G                                    # noqa: E402

WT = "/mnt/c/Users/Mohammad/dev/shc-bridge-snap"
SHC = f"{WT}/target/i686-pc-windows-msvc/release/shc.exe"
DLL = r"C:\Users\Mohammad\dev\shc-bridge-snap\target\i686-pc-windows-msvc\release\shc_agent.dll"
SLOT = 0


def shc(pid, *args, timeout=60):
    p = subprocess.run([SHC, "--game", str(pid), *args], capture_output=True, text=True, timeout=timeout)
    return p.returncode, (p.stdout + p.stderr).strip()


PS32 = "/mnt/c/Windows/SysWOW64/WindowsPowerShell/v1.0/powershell.exe"   # sees a 32-bit game's DLLs


def agents_in(pid):
    """The agent DLLs the game process holds now (each load is a copy named shc-agent-PID-N.dll).
    Two agents serve one pipe name, and unloading one of two window-subclassing agents can leave
    a dangling window procedure (window 23268 crashed so)."""
    p = subprocess.run([PS32, "-NoProfile", "-Command",
                        f"(Get-Process -Id {pid}).Modules | ? ModuleName -like 'shc-agent*' | % FileName"],
                       capture_output=True, text=True, timeout=60)
    return [l.strip() for l in p.stdout.splitlines() if l.strip()]


def wsl(path):
    return "/mnt/" + path[0].lower() + path[2:].replace("\\", "/")


def same_file(a, b):
    import hashlib
    return hashlib.md5(open(wsl(a), "rb").read()).digest() == hashlib.md5(open(wsl(b), "rb").read()).digest()


def inject(pid, dll=DLL, tries=10):
    """Load this build into window `pid` as its only agent (checked through the manager: its
    health check keeps a connection to each window's agent, so shc.exe straight to the pipe is
    often refused as busy). Only this build answers `sound` with "videos"."""
    for _ in range(tries):
        held = agents_in(pid)
        if len(held) == 1 and same_file(held[0], dll) and "videos" in man.call(f"agent {pid} sound", 30):
            return True
        for _ in range(30):                 # unload every agent the process holds
            if not agents_in(pid):
                break
            man.call(f"agent {pid} unload", 30)
            man.call(f"release {pid}", 30)
            shc(pid, "unload", timeout=10)
            time.sleep(1.5)
        man.call(f"release {pid}", 30)
        for _ in range(10):
            code, out = shc(pid, "inject", "--dll", dll)
            if code == 0:
                break
            time.sleep(1)
        time.sleep(1)
    raise RuntimeError(f"window {pid}: could not load the snap-start agent alone: {agents_in(pid)}")


class SnapWindow(E.Window):
    """evaluator.Window, every game loaded from the end of tick 1 of one saved game
    (AT = 0: from the game as it goes into its first tick, before any rule or plan step)."""
    AT = 1

    def __init__(self, pid, **kw):
        super().__init__(pid, **kw)
        self.ready = False

    def has_start(self):
        return [SLOT, self.AT] in [x[:2] for x in self.a("saved")["saved"]]

    def start(self):
        """Save the game at the end of tick 1 (rules applied), sound off; every game starts there."""
        self.prepare()
        now = self.a(f"peek i32 {E.FRAME_TICKS_AT}")["values"][0]
        if now not in (E.FRAME_TICKS_GAME, E.FRAME_TICKS):
            raise E.WindowError(f"window {self.pid}: unexpected ticks-per-frame value {now}")
        if now != E.FRAME_TICKS:
            self.a(f"poke i32 {E.FRAME_TICKS_AT} {E.FRAME_TICKS}")
        r = self.a("sound off")
        if r["sound"] or r.get("videos", True):
            raise E.WindowError(f"window {self.pid}: the sound did not go off: {r}")
        self.a(f"seed {self.seed}")
        self.a("plan clear")
        if self.AT == 0:
            self.many([f"at 0 save {SLOT}", "at 1 speed 100000", "at 3000 snapshot", "at 3001 speed 20"])
        else:
            self.many(["at 1 speed 100000"] + [f"at 1 {r}" for r in RULES]
                      + ["at 1 tax 3", f"at 1 save {SLOT}", "at 3000 snapshot", "at 3001 speed 20"])
        self.a("restart nowait")
        end = time.time() + 60
        while self.a("plan", timeout=30)["pending"]:
            if time.time() > end:
                raise E.WindowError(f"window {self.pid}: the start game did not get through its plan")
            time.sleep(0.1)
        if not self.has_start():
            raise E.WindowError(f"window {self.pid}: the game was not saved at tick {self.AT}")

    def play(self, genome, dense=False, speed=100_000):
        t0 = time.time()
        try:
            if not self.ready:
                self.start()
                self.ready = True
            self.a("plan clear")
            every = 200 if dense else E.CHECK_EVERY
            if self.AT == 0:
                cmds = [f"at 1 speed {speed}"] + [f"at 1 {r}" for r in RULES] + G.commands(genome)
            else:
                cmds = [f"at 2 speed {speed}"] + G.commands(genome)
            cmds += [f"at {t} snapshot buildings works detail" for t in range(every, E.END, every)]
            cmds += [f"at {E.END} snapshot buildings works detail prints", f"at {E.END + 1} speed 20"]
            self.many(cmds)
            self.a(f"load {SLOT}")
            end = time.time() + 600
            while (lambda st: st["pending"] and (not st.get("next") or st["next"][0][0] <= E.END + 1))(self.a("plan", timeout=30)):
                if time.time() > end:
                    raise E.WindowError(f"window {self.pid}: the game did not reach tick {E.END} in 10 minutes")
                time.sleep(0.05)
            results = self.a("results 0 10000000")["results"]
        except E.WindowError:
            raise
        return E.Result(genome, results, round(time.time() - t0, 2), self.pid, self.seed)


class SnapWindow0(SnapWindow):
    AT = 0


class LobbyWindow(E.Window):
    """The usual start (lobby, restart), as evaluator.Window.play did on 2026-12-09, with the
    same snapshots as SnapWindow (the agent build here may lack newer snapshot kinds)."""

    def play(self, genome, dense=False, speed=100_000):
        t0 = time.time()
        self.prepare()
        now = self.a(f"peek i32 {E.FRAME_TICKS_AT}")["values"][0]
        if now != E.FRAME_TICKS:
            self.a(f"poke i32 {E.FRAME_TICKS_AT} {E.FRAME_TICKS}")
        self.a(f"seed {self.seed}")
        self.a("plan clear")
        every = 200 if dense else E.CHECK_EVERY
        cmds = [f"at 1 speed {speed}"] + [f"at 1 {r}" for r in RULES] + G.commands(genome)
        cmds += [f"at {t} snapshot buildings works detail" for t in range(every, E.END, every)]
        cmds += [f"at {E.END} snapshot buildings works detail prints", f"at {E.END + 1} speed 20"]
        self.many(cmds)
        self.a("restart nowait")
        end = time.time() + 600
        while (lambda st: st["pending"] and (not st.get("next") or st["next"][0][0] <= E.END + 1))(self.a("plan", timeout=30)):
            if time.time() > end:
                raise E.WindowError(f"window {self.pid}: the game did not reach tick {E.END} in 10 minutes")
            time.sleep(0.05)
        results = self.a("results 0 10000000")["results"]
        return E.Result(genome, results, round(time.time() - t0, 2), self.pid, self.seed)
