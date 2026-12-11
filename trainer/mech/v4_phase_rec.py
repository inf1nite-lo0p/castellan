"""v4_phase_rec: record the processing workplaces and their workers live (econ9 step 4, worker phases).

Plays a lab game (a plan of timed commands) flat out to T_SLOW, slows it to SPEED, then reads about
5-10 times a second, each batch with the tick:
  - the stores (`state` stock) of player 1;
  - the full building record (0x1A49AD8 + id*0x32C, 812 bytes) of each tracked processing building
    (mill 34, bakery 17, brewery 18, fletcher 12, poleturner 14, blacksmith 13, armorer 15, tanner 16;
    at most CAP per kind);
  - bytes +0x2C8..+0x660 of each of their workers' unit records (0x177F5A8 + id*0x490), the worker
    being any unit whose workplace +0x658 is a tracked building.
Identical consecutive reads are dropped. Saved as SCR/v4_<name>.pkl.gz.

    from mech.v4_phase_rec import record
    rec = record(PID, steps, t_slow, until, speed=90, seconds=240, seed=..., name="x")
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
U0, ULEN = 0x2C8, 0x660 - 0x2C8
SCR = "/tmp/claude-1000/s/882669978045/scratchpad"
PROC = {34: "mill", 17: "bakery", 18: "brewery", 12: "fletcher", 14: "poleturner", 13: "blacksmith",
        15: "armorer", 16: "tanner"}
STORES = {10: "pile", 19: "granary", 11: "armory"}
SKIP_UNIT_KINDS = {1, 55, 57, 62, 63, 64, 3, 8}


def call(pid, cmds):
    out = []
    for i in range(0, len(cmds), 200):
        out += man.send([f"agent {pid} {c}" for c in cmds[i:i + 200]])
    return out


def record(pid, steps, t_slow, until, speed=90, seconds=240, seed=1181, name=None, cap=6, norush=True,
           families=False, poll_sleep=0.0):
    lab = Lab(pid)
    lab.stop()
    lab.game(list(steps) + [(t_slow, f"speed {speed}")], until, seed=seed, norush=norush,
             families=families, wait=False)
    # wait for t_slow
    t0 = time.time()
    while True:
        r = call(pid, ["state"])[0]
        if r.get("ok") and r.get("tick", 0) >= t_slow - 1500:
            call(pid, [f"speed {speed}"])
        if r.get("ok") and r.get("tick", 0) >= t_slow:
            break
        if time.time() - t0 > 600:
            raise RuntimeError("never reached t_slow")
        time.sleep(0.05)
    rec = {"bld": {}, "unit": {}, "stock": [], "meta": {"seed": seed, "t_slow": t_slow, "until": until,
                                                         "speed": speed, "blds": {}, "units": {}, "clock": []}}
    tracked, workers, n, tick = [], [], 0, 0
    t_end = time.time() + seconds
    while time.time() < t_end:
        if n % 15 == 0:
            call(pid, [f"speed {speed}"])   # keep the speed (games have raced ahead of it)
            bl = call(pid, ["buildings 1"])[0].get("buildings", [])
            for b in bl:
                rec["meta"]["blds"][b["id"]] = (b["kind"], b["x"], b["y"], b.get("stamp"))
            per = {}
            tracked = []
            for b in sorted(bl, key=lambda b: b["id"]):
                if b["kind"] in PROC and per.get(b["kind"], 0) < cap:
                    per[b["kind"]] = per.get(b["kind"], 0) + 1
                    tracked.append(b["id"])
            us = call(pid, ["units 1"])[0].get("units", [])
            cand = [u for u in us if u["kind"] not in SKIP_UNIT_KINDS]
            wps = []
            for i in range(0, len(cand), 100):
                part = cand[i:i + 100]
                r = call(pid, ["peek i16 " + " ".join(hex(UBASE + u["id"] * USTRIDE + 0x658) for u in part)])[0]
                wps += r.get("values", [0] * len(part))
            ts = set(tracked)
            workers = [u["id"] for u, w in zip(cand, wps) if w in ts]
            for u in cand:
                rec["meta"]["units"].setdefault(u["id"], set()).add(u["kind"])
        cmds = ["state"] + [f"read {hex(BBASE + b * BSTRIDE)} {BSTRIDE}" for b in tracked] + \
               [f"read {hex(UBASE + u * USTRIDE + U0)} {ULEN}" for u in workers]
        r = call(pid, cmds)
        if not r[0].get("ok"):
            break
        tick = r[0]["tick"]
        rec["meta"]["clock"].append((time.time(), tick))
        st = r[0]
        stock = dict(st.get("stock", {}))
        if not rec["stock"] or rec["stock"][-1][1] != stock:
            rec["stock"].append((tick, stock))
        else:
            rec["stock"].append((tick, None))   # a poll with the same stock: keeps the poll ticks
        for b, x in zip(tracked, r[1:1 + len(tracked)]):
            if not x.get("ok", True) or "hex" not in x:
                continue
            raw = bytes.fromhex(x["hex"])
            lst = rec["bld"].setdefault(b, [])
            if not lst or lst[-1][1] != raw:
                lst.append((tick, raw))
        for u, x in zip(workers, r[1 + len(tracked):]):
            if "hex" not in x:
                continue
            raw = bytes.fromhex(x["hex"])
            lst = rec["unit"].setdefault(u, [])
            if not lst or lst[-1][1] != raw:
                lst.append((tick, raw))
        if tick >= until:
            break
        n += 1
        if poll_sleep:
            time.sleep(poll_sleep)
    rec["meta"]["last_tick"] = tick
    lab.stop()
    if name:
        path = os.path.join(SCR, f"v4ph_{name}.pkl.gz")
        with gzip.open(path, "wb") as f:
            pickle.dump(rec, f)
        rec["meta"]["path"] = path
    return rec


def load(name):
    with gzip.open(os.path.join(SCR, (name if name.startswith("v4") else f"v4_{name}") + ".pkl.gz"), "rb") as f:
        return pickle.load(f)


def uf(raw, off, fmt="<h"):
    """A unit field at its record offset (raw starts at +0x2C8)."""
    return struct.unpack_from(fmt, raw, off - U0)[0]


def bf(raw, off, fmt="<h"):
    return struct.unpack_from(fmt, raw, off)[0]
