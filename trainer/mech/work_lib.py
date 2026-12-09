"""work_lib: shared helpers for the building-state research (mech/work_*.py).

Method: play a lab game flat out to tick T0 (mech/lab.Lab.game), then let it run at a slow speed and
read the raw building records (0x1A49AD8 + id*0x32C, 812 bytes) and the worker unit records
(0x177F5A8 + id*0x490, 1168 bytes) about 10 times a second, each batch together with the tick.
`sample()` returns {"bld": {id: [(tick, bytes)]}, "unit": {id: [(tick, bytes)]}, "meta": ...};
consecutive identical reads are dropped. `changes()` lists the 16-bit fields that change.

    from mech.work_lib import *
    info = start(PID, steps, T0)            # buildings/units of player 1 at T0
    rec = sample(PID, seconds=120, speed=50, actions={T: "pending 1 flour 5"})
    save_rec(rec, "name")                   # SCR/work_name.pkl.gz
"""
import gzip
import os
import pickle
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from shcbot import man  # noqa: E402

BBASE, BSTRIDE = 0x1A49AD8, 0x32C
UBASE, USTRIDE = 0x177F5A8, 0x490
SCR = "/tmp/claude-1000/s/882669978045/scratchpad"
NAMES = {30: "wheat", 31: "hops", 32: "orchard", 33: "dairy", 7: "hunter", 34: "mill", 17: "bakery",
         18: "brewery", 22: "inn", 12: "fletcher", 14: "poleturner", 13: "blacksmith", 15: "armorer",
         16: "tanner", 19: "granary", 11: "armory", 10: "pile", 26: "market", 1: "hovel"}
SKIP_UNIT_KINDS = {1, 55, 57, 62, 63, 64}   # peasants, lord, wanderers, women/children


def start(pid, steps, t0, **kw):
    """Play to t0 flat out; return {"buildings": [...], "units": [...]} of player 1 at t0."""
    lab = Lab(pid)
    lab.stop()
    run = lab.game(steps, t0, snapshots=[t0], **kw)
    s = run.at(t0)
    return {"buildings": [b for b in s["buildings"] if b[1] == 1],
            "units": [u for u in s["units"] if u[1] == 1], "failed": run.failed}


def _call(pid, cmds):
    return man.send([f"agent {pid} {c}" for c in cmds])


def sample(pid, seconds, speed=50, actions=None, kinds=None, until_tick=None, unit_every=20):
    """Read player 1's building records (kinds: only these) and worker unit records live.
    actions: {tick: cmd} sent once the game tick reaches tick."""
    actions = dict(actions or {})
    _call(pid, [f"speed {speed}"])
    t_now = _call(pid, ["state"])[0]["tick"]
    plan_log = []
    for t in sorted(actions):   # planned (`at`), so they run at exactly that tick; `pending` works only so
        plan_log.append((t, actions[t], _call(pid, [f"at {t} {actions[t]}"])[0].get("ok"), t > t_now))
    actions = {}
    blds = [[b["id"], b["owner"], b["kind"], b["x"], b["y"], b["stamp"]]
            for b in _call(pid, ["buildings 1"])[0]["buildings"]]
    blds = [b for b in blds if (b[2] in kinds if kinds else b[2] not in (10, 1, 41, 71, 72, 73, 55))]
    bids = [b[0] for b in blds]
    rec = {"bld": {b: [] for b in bids}, "unit": {}, "meta": {"buildings": blds, "units": {}, "log": plan_log, "t_first": t_now}}
    units, n, t_end = [], 0, time.time() + seconds
    while time.time() < t_end:
        if n % unit_every == 0:
            _call(pid, [f"speed {speed}"])     # keep the speed (a run once raced ahead at full speed)
            us = [[u["id"], u["owner"], u["kind"], u["x"], u["y"]] for u in _call(pid, ["units 1"])[0]["units"]]
            units = [u for u in us if u[2] not in SKIP_UNIT_KINDS]
            for u in units:
                rec["meta"]["units"].setdefault(u[0], set()).add(u[2])
        cmds = ["state"] + [f"read {hex(BBASE + b * BSTRIDE)} {BSTRIDE}" for b in bids] + \
               [f"read {hex(UBASE + u[0] * USTRIDE)} {USTRIDE}" for u in units]
        r = _call(pid, cmds)
        if not r[0].get("ok"):
            break
        tick = r[0]["tick"]
        rec["meta"].setdefault("clock", []).append((time.time(), tick, r[0].get("speed")))
        for b, x in zip(bids, r[1:1 + len(bids)]):
            raw = bytes.fromhex(x["hex"])
            if not rec["bld"][b] or rec["bld"][b][-1][1] != raw:
                rec["bld"][b].append((tick, raw))
        for u, x in zip(units, r[1 + len(bids):]):
            raw = bytes.fromhex(x["hex"])
            lst = rec["unit"].setdefault(u[0], [])
            if not lst or lst[-1][1] != raw:
                lst.append((tick, raw))
        for t in sorted(actions):
            if tick >= t:
                cmd = actions.pop(t)
                rec["meta"]["log"].append((tick, cmd, _call(pid, [cmd])[0].get("ok")))
        if until_tick and tick >= until_tick:
            break
        n += 1
    rec["meta"]["last_tick"] = tick
    rec["meta"]["state"] = r[0]
    return rec


def save_rec(rec, name):
    path = os.path.join(SCR, f"work_{name}.pkl.gz")
    with gzip.open(path, "wb") as f:
        pickle.dump(rec, f)
    return path


def load_rec(name):
    with gzip.open(os.path.join(SCR, f"work_{name}.pkl.gz"), "rb") as f:
        return pickle.load(f)


def w16(raw, off, signed=False):
    return struct.unpack_from("<h" if signed else "<H", raw, off)[0]


def changes(series, width=2, max_distinct=40, skip=()):
    """{offset: [(tick, value)] at each change} for fields of `width` bytes that change
    but take at most max_distinct values."""
    if not series:
        return {}
    n = len(series[0][1])
    fmt = {1: "B", 2: "<H", 4: "<I"}[width]
    out = {}
    for off in range(0, n - width + 1, width):
        if off in skip:
            continue
        vals = [(t, struct.unpack_from(fmt, raw, off)[0]) for t, raw in series]
        ev = [vals[0]] + [(t, v) for (t, v), (_, p) in zip(vals[1:], vals) if v != p]
        if len(ev) > 1 and len({v for _, v in ev}) <= max_distinct:
            out[off] = ev
    return out


def field(series, off, width=2, signed=True):
    """[(tick, value)] of one field, at its changes."""
    fmt = {1: "b" if signed else "B", 2: "<h" if signed else "<H", 4: "<i" if signed else "<I"}[width]
    out = []
    for t, raw in series:
        v = struct.unpack_from(fmt, raw, off)[0]
        if not out or out[-1][1] != v:
            out.append((t, v))
    return out
