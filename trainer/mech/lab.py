"""Lab harness for measuring game mechanics in controlled, repeatable games.

    from mech.lab import Lab
    lab = Lab(PID)                      # a game window managed by shcman (see mech/README.md)
    run = lab.game([(10, "build 51 112 264")], until=6000, every=20, units_every=200)
    for s in run.snaps: print(s["tick"], s["state"]["stock"]["wood"])

A game is: the 3k deathmatch preset on Aw-Lub (you are player 1, the Sultan player 2), a fixed
seed, then a plan of timed actions, run flat out (about 8,000 ticks a second). The game is
deterministic: the same plan and seed give the same game every time, at any speed. So an
experiment changes one thing between two games and compares.
"""
import json
import os
import time

from bench import PRESET
from shcbot import man

HERE = os.path.dirname(os.path.abspath(__file__))
SEED = 1181
BATCH = 200

# Build menu types (what `build`/`check` take) -> building kinds (what `buildings`/`costs` list).
# Confirmed by building each one. `types` lists every placeable type; add to this as you confirm.
TYPE_OF = {"hovel": 54, "woodcutter": 51, "stockpile": 52, "ox_tether": 55, "quarry": 56, "marketplace": 77,
           "granary": 80, "armory": 81, "inn": 92, "apple_orchard": 72, "mill": 74, "bakery": 75,
           "brewery": 76, "fletcher": 50, "poleturner": 82, "blacksmith": 83, "armorer": 84,
           "iron_mine": 90, "pitch_rig": 91}
KIND_OF_TYPE = {54: 1, 51: 3, 52: 10, 55: 4, 56: 20, 77: 26, 80: 19, 81: 11, 92: 22, 72: 32, 74: 34, 75: 17,
                76: 18, 50: 12, 82: 14, 83: 13, 84: 15, 90: 5, 91: 6}
# food area (mech/food_*.py): farms need an oasis patch; type 57 builds kind 50 (not the hunter's post)
TYPE_OF.update({"wheat_farm": 70, "hops_farm": 71, "dairy_farm": 73, "hunters_post": 78})
KIND_OF_TYPE.update({70: 30, 71: 31, 73: 33, 78: 7, 57: 50})


class LabError(RuntimeError):
    pass


class Run:
    """What a game did. snaps: [{"tick", "state", "popularity", "players", "units"?, "buildings"?}];
    results: every planned action's {"tick", "cmd", "ok", "reply"|"error"}; failed: those not ok."""

    def __init__(self, results):
        self.results = results
        self.failed = [r for r in results if not r["ok"]]
        self.snaps = [{"tick": r["tick"], **r["reply"]} for r in results if r["cmd"].startswith("snapshot") and r["ok"]]

    def at(self, tick):
        """The snapshot at `tick` (exactly)."""
        return next(s for s in self.snaps if s["tick"] == tick)

    def series(self, good):
        """[(tick, amount in store)] of a good ("wood", "gold", ...), "people", "housing" or "popularity"."""
        def v(s):
            st = s["state"]
            return st["stock"][good] if good in st["stock"] else st[good]
        return [(s["tick"], v(s)) for s in self.snaps]

    def changes(self, good):
        """[(tick, new amount, change)] at each snapshot where the good's amount changed."""
        out, prev = [], None
        for t, v in self.series(good):
            if prev is not None and v != prev:
                out.append((t, v, v - prev))
            prev = v
        return out


class Lab:
    def __init__(self, pid):
        self.pid = pid

    def a(self, cmd, timeout=600):
        """One agent command now (see `help`); raises unless ok."""
        r = man.call(f"agent {self.pid} {cmd}", timeout)
        if not r.get("ok"):
            raise LabError(f"{cmd!r}: {r.get('error', r)}")
        return r

    def raw(self, cmd):
        return man.call(f"agent {self.pid} {cmd}")

    def many(self, cmds):
        """Many agent commands, fast (batched); returns their replies, ok or not."""
        out = []
        for i in range(0, len(cmds), BATCH):
            out += man.send([f"agent {self.pid} {c}" for c in cmds[i:i + BATCH]])
        return out

    def game(self, steps, until, every=None, units_every=None, buildings_every=None, snapshots=(),
             seed=SEED, norush=True, families=False, ai=True, raw=None, speed=100_000, wait=True):
        """Play a game from the start and return its Run.

        steps:           [(tick, "action ...")]: build TYPE X Y, delete ID, tax N, rations N, market buy|sell
                         GOOD [N], sleep KIND on|off, command ID PARAMS..., pending PLAYER GOOD N, speed N
        until:           the last tick; the game then goes on at speed 50 (use `stop()` to leave it)
        every:           snapshot the town every N ticks (None: only `snapshots`)
        units_every:     snapshots that also list every live unit [id, owner, kind, x, y]
        buildings_every: snapshots that also list every building [id, owner, kind, x, y, stamp]
        snapshots:       extra ticks to snapshot (with units and buildings)
        norush:          no troops and no AI army for the whole game (clean towns)
        families:        False = no women and children out of hovels (they are not workers)
        ai:              False = the Sultan's AI is switched off (his town stays, idle). WARNING: with the AI
                         off the game ends by itself (stats screen, tick frozen) somewhere after tick
                         ~2,000-17,000: measured 3 of 3 games, against 0 of 3 with the AI on. Keep it on.
        """
        a = self.a
        a("quit")
        a("lobby")
        raw = raw or PRESET["raw"]
        if a(f"setup raw {raw}")["raw"] != raw:
            raise LabError("the preset did not load")
        a(f"seed {seed}")
        a("plan clear")
        plan = [f"at 1 speed {speed}"]
        if norush:
            plan.append(f"at 1 norush {until + 1000}")
        if not families:
            plan.append("at 1 families off")
        if not ai:
            plan.append("at 1 aioff 2")
        plan += [f"at {t} {cmd}" for t, cmd in sorted(steps, key=lambda s: s[0])]
        want = {}
        def add(ticks, kind):
            for t in ticks:
                if 2 <= t <= until:
                    want.setdefault(t, set()).add(kind)
        if every:
            add(range(every, until + 1, every), "")
        if units_every:
            add(range(units_every, until + 1, units_every), "units")
        if buildings_every:
            add(range(buildings_every, until + 1, buildings_every), "buildings")
        add(snapshots, "units")
        add(snapshots, "buildings")
        add([until], "")
        for t in sorted(want):
            plan.append(f"at {t} snapshot " + " ".join(sorted(k for k in want[t] if k)))
        plan.append(f"at {until + 1} speed 50")
        for cmd, r in zip(plan, self.many(plan)):
            if not r.get("ok"):
                raise LabError(f"cannot plan {cmd!r}: {r.get('error', r)}")
        a("restart nowait")
        if not wait:
            return None
        t0 = time.time()
        while a("plan")["pending"]:
            if time.time() - t0 > 900:
                raise LabError("the game did not finish its plan in 15 minutes (is its window minimised?)")
            time.sleep(0.1)
        return Run(a("results 0 10000000")["results"])

    def stop(self):
        """Back to the main menu (stops the game running on)."""
        self.raw("plan clear")
        self.raw("quit")


def new_window():
    """Open one more game window; returns its pid. Close it with close_window(pid) when done."""
    return man.call("launch 1", timeout=300)["launched"][0]["pid"]


def close_window(pid):
    man.call(f"kill {pid}")


def save(name, data):
    """Write atlas/mechanics/NAME.json (the results file of one area)."""
    path = os.path.join(HERE, "..", "atlas", "mechanics", name + ".json")
    json.dump(data, open(path, "w"), indent=1)
    return os.path.abspath(path)


def restore(pid):
    """A minimised game window does not run: restore it (if a game seems frozen, call this)."""
    import subprocess
    ps = ("Add-Type 'using System;using System.Runtime.InteropServices;public class W{"
          "[DllImport(\"user32.dll\")]public static extern bool ShowWindow(IntPtr h,int c);}';"
          f"[W]::ShowWindow((Get-Process -Id {pid}).MainWindowHandle,9)")
    subprocess.run(["powershell.exe", "-NoProfile", "-Command", ps], capture_output=True, timeout=60)
