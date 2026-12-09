"""Shared helpers for the raw_materials experiments (stockpile, woodcutter, quarry, mine, pitch, walking).

Games: Aw-Lub 3k deathmatch via mech.lab. NOTE: per-tick snapshots get much slower once a plan holds
more than ~1500 of them, so per-tick windows here are kept short and sparse snapshots elsewhere.
"""
import os
import pickle
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab, Run  # noqa: E402,F401

PID = 28204
SCRATCH = os.environ.get("RM_SCRATCH", "/tmp/claude-1000/s/882669978045/scratchpad")
OTHER = ["hops", "stone", "iron", "pitch", "wheat", "ale"]  # bread kept: without food people leave and the game hangs (~tick 13-18k)


def zero_pending(keep=None, wood=30):
    """Steps at tick 1 that remove the starting goods except `wood` wood (and gold)."""
    keep = keep or {}
    st = [(1, f"pending 1 {g} {keep.get(g, 0)}") for g in OTHER]
    return st + [(1, f"pending 1 wood {wood}")]


def _wait(lab, stall=6.0):
    """Wait for the plan to finish; False if the game tick stops advancing for `stall` seconds
    (seen in this window at random ticks: the game keeps using CPU but the tick freezes)."""
    last, since = -1, time.time()
    while lab.a("plan")["pending"]:
        tk = lab.a("state")["tick"]
        if tk != last:
            last, since = tk, time.time()
        elif time.time() - since > stall:
            return False
        time.sleep(0.3)
    return True


def game(lab, steps, until, every=50, windows=(), units_every=None, name=None, seed=None, speed=None):
    """Run a game; `windows` = [(a, b)] ranges of ticks snapshotted every tick with units+buildings."""
    snaps = []
    for a, b in windows:
        snaps += list(range(a, b + 1))
    kw = {}
    if seed is not None:
        kw["seed"] = seed
    if speed is not None:
        kw["speed"] = speed
    t = time.time()
    for attempt in range(8):
        lab.game(steps, until=until, every=every, units_every=units_every, snapshots=snaps, wait=False, **kw)
        if _wait(lab):
            break
        print(f"  (game stalled at tick {lab.a('state')['tick']}; restarting, attempt {attempt + 2})")
    else:
        raise RuntimeError("game keeps stalling")
    run = Run(lab.a("results 0 10000000")["results"])
    run.elapsed = time.time() - t
    if name:
        pickle.dump(run, open(os.path.join(SCRATCH, name + ".pkl"), "wb"))
    return run


def tracks(run, owner=1, kinds=None):
    """{unit id: [(tick, kind, x, y)]} recording only changes."""
    out = {}
    for s in run.snaps:
        for u in s.get("units", []):
            if u[1] != owner or (kinds and u[2] not in kinds):
                continue
            k = (u[2], u[3], u[4])
            tr = out.setdefault(u[0], [])
            if not tr or tr[-1][1:] != k:
                tr.append((s["tick"],) + k)
    return out
