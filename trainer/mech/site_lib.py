"""Shared helpers for the site_* experiments (what raw-material buildings keep in their records).

A game is set up with mech.lab (Aw-Lub 3k deathmatch, seed 1181, player 1), run flat out to tick T0,
then slowed down and sampled live: each sample is one batch of agent `read`s (the game tick, the whole
0x32C-byte record of each watched building, and optionally the whole 0x490-byte record of units).
At speed 20 a batch comes back every 1-3 ticks, so per-delivery changes are caught.

    from mech.site_lib import setup, sample, words
"""
import os
import pickle
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from shcbot import man  # noqa: E402

B_BASE, B_STRIDE = 0x1A49AD8, 0x32C
U_BASE, U_STRIDE = 0x177F5A8, 0x490
TICK = 0xD81614
SCRATCH = "/tmp/claude-1000/s/882669978045/scratchpad"
OTHER = ["hops", "stone", "iron", "pitch", "wheat", "ale"]


def zero_pending(wood=60):
    return [(1, f"pending 1 {g} 0") for g in OTHER] + [(1, f"pending 1 wood {wood}")]


def setup(pid, builds, t0, wood=60, seed=None, slow_at=None, slow=20, gap=4):
    """Fresh game; builds = ["build T X Y", ...] placed from tick 150; runs to t0 then speed 50.
    gap: ticks between the builds (starting wood arrives 1 per 4 ticks: space costly builds out).
    slow_at: a tick after t0 at which the plan sets game speed `slow` (setup returns at that tick).
    Returns (lab, my buildings [id, owner, kind, x, y, stamp, need, have])."""
    lab = Lab(pid)
    steps = zero_pending(wood) + [(150 + gap * i, b) for i, b in enumerate(builds)]
    if slow_at:  # the plan itself slows the game at this tick (> t0), so nothing is missed
        steps.append((slow_at, f"speed {slow}"))
    kw = {"seed": seed} if seed else {}
    run = lab.game(steps, until=t0, every=None, **kw)
    if run.failed:
        print("failed steps", run.failed)
    return lab, my_buildings(lab)


def my_buildings(lab, player=1):
    r = lab.a(f"buildings {player}")
    return r.get("buildings", r)


def units(lab, player=1):
    r = lab.a(f"units {player}")
    return r.get("units", r)


def read_batch(pid, bids, uids=()):
    cmds = [f"agent {pid} read {hex(TICK)} 4"]
    cmds += [f"agent {pid} read {hex(B_BASE + b * B_STRIDE)} {B_STRIDE}" for b in bids]
    cmds += [f"agent {pid} read {hex(U_BASE + u * U_STRIDE)} {U_STRIDE}" for u in uids]
    cmds.append(f"agent {pid} read {hex(TICK)} 4")
    rs = man.send(cmds, 60)
    raw = [bytes.fromhex(r["hex"]) for r in rs]
    t0, t1 = struct.unpack("<I", raw[0])[0], struct.unpack("<I", raw[-1])[0]
    nb = len(bids)
    return t0, t1, dict(zip(bids, raw[1:1 + nb])), dict(zip(uids, raw[1 + nb:-1]))


def sample(lab, bids, uids=(), until_tick=None, secs=None, speed=20, name=None, every=0.0):
    """Sample until the game tick reaches until_tick (or secs pass). Returns [(t0, {bid: bytes}, {uid: bytes}, t1)]:
    the reads of one batch happen between ticks t0 and t1 (usually 0-3 ticks apart)."""
    lab.a(f"speed {speed}")
    out, end = [], time.time() + (secs or 1e9)
    while time.time() < end:
        t0, t1, b, u = read_batch(lab.pid, bids, uids)
        out.append((t0, b, u, t1))
        if until_tick and t1 >= until_tick:
            break
        if every:
            time.sleep(every)
    if name:
        pickle.dump(out, open(os.path.join(SCRATCH, name + ".pkl"), "wb"))
    return out


def words(raw, fmt="h"):
    n = len(raw) // 2
    return struct.unpack(f"<{n}{fmt}", raw[:n * 2])


def changing(samples, key, which="b", size=2, maxdistinct=None):
    """{offset: [(tick, value) at each change]} for 16-bit (size 2) or 32-bit (size 4) fields."""
    idx = 1 if which == "b" else 2
    fmt = "<h" if size == 2 else "<i"
    out = {}
    prev = None
    for t, b, u, *_ in samples:
        raw = (b if which == "b" else u)[key]
        vals = [struct.unpack_from(fmt, raw, o)[0] for o in range(0, len(raw) - size + 1, size)]
        if prev is not None:
            for i, (p, v) in enumerate(zip(prev, vals)):
                if p != v:
                    out.setdefault(i * size, [(samples[0][0], None)]).append((t, v))
        prev = vals
    first = samples[0][idx][key]
    for o in out:
        out[o][0] = (samples[0][0], struct.unpack_from(fmt, first, o)[0])
    if maxdistinct:
        out = {o: v for o, v in out.items() if len(v) <= maxdistinct}
    return out
