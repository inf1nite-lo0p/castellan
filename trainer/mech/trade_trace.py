"""Trace one workshop: its worker's path, input pick-ups and output deliveries, per 10 ticks (snapshots are slow: ~1 per 0.1 s).

    python3 mech/trade_trace.py TYPE X Y [GOODID] [UNTIL]
Builds the trade layout (mech/trade_setup.SETUP), a workshop TYPE at X,Y at tick 1100, optionally
switches its product with `command 33 ID GOODID STAMP` (id/stamp read from a first, identical game),
gives 200 iron, and prints stationary periods of the worker and each goods change.
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.trade_common import *
from mech.lab import LabError
from mech.trade_setup import SETUP

BASE_KINDS = {1, 55, 57, 62}
WATCH = ["wood", "iron", "bows", "crossbows", "spears", "pikes", "maces", "swords", "metal_armor", "leather_armor"]


def find_stamp(T, x, y, t_build=1100, extra=()):
    st = SETUP(1000) + [(1010, "pending 1 iron 200"), (t_build, f"build {T} {x} {y}")] + list(extra)
    run = lab.game(st, until=t_build + 5, snapshots=[t_build + 5])
    b = [b for b in blds(run.at(t_build + 5)) if b[3] == x and b[4] == y][0]
    return b[0], b[5], b[2]


def switch_game(steps, until, switches, **kw):
    """lab.game plus `switches` [(tick, x, y, good)]: `command 33 ID GOOD STAMP` for the building at x,y.
    Building stamps are NOT reproducible between games (same plan, different stamp), so the stamp
    is read in the running game: the plan slows the game to speed 20 at the switch tick; we poll
    only `plan` while it runs flat out (polling `state`/`results` from WSL while a game runs at
    speed 100000 has hung the game twice), then read `buildings`, plan the command 20 ticks later
    and the speed back up."""
    import time
    from mech.lab import Run
    steps = list(steps) + [(t, "speed 20") for t, *_ in switches]
    lab.game(steps, until, wait=False, **kw)
    info = []
    for t, x, y, good in sorted(switches):
        t0 = time.time()
        while True:
            p = lab.a("plan")
            if not p["next"] or p["next"][0][0] > t:
                break
            if time.time() - t0 > 600:
                raise LabError("stuck before switch")
            time.sleep(0.2)
        now = lab.a("state")["tick"]
        b = [b for b in lab.a("buildings")["buildings"] if b["owner"] == 1 and b["x"] == x and b["y"] == y][0]
        lab.a(f"at {now + 20} command 33 {b['id']} {good} {b['stamp']}")
        lab.a(f"at {now + 21} speed 100000")
        info.append((now + 20, b["id"], b["stamp"], b["kind"]))
    t0 = time.time()
    while lab.a("plan")["pending"]:
        if time.time() - t0 > 900:
            raise LabError("plan not finished in 15 min")
        time.sleep(0.2)
    return Run(lab.a("results 0 10000000")["results"]), info


def trace(T, x, y, good=None, until=9000, t_build=1100, step=20, extra=(), cmd_at=None, units=True):
    st = SETUP(1000) + [(1010, "pending 1 iron 200"), (t_build, f"build {T} {x} {y}")] + list(extra)
    sw = [(cmd_at or t_build + 100, x, y, good)] if good is not None else [(t_build + 100, x, y, 0)][:0]
    run, info = switch_game(st, until, sw, every=step, units_every=step if units else None,
                            snapshots=[t_build + 5])
    b = [b for b in blds(run.at(t_build + 5)) if b[3] == x and b[4] == y][0]
    return run, b[0], b[5], b[2]


def worker_path(run, t0, kinds=None):
    """[(tick, kind, (x,y))] whenever a new-kind unit of player 1 moves."""
    out, prev = [], {}
    for s in run.snaps:
        if "units" not in s or s["tick"] < t0:
            continue
        for u in s["units"]:
            if u[1] != 1 or u[2] in BASE_KINDS or (kinds and u[2] not in kinds):
                continue
            p = (u[3], u[4])
            if prev.get(u[0]) != p:
                out.append((s["tick"], u[0], u[2], p))
                prev[u[0]] = p
    return out


def stays(path, min_ticks=60):
    """Stationary periods: (uid, pos, arrive, leave)."""
    res, by = [], {}
    for t, uid, k, p in path:
        by.setdefault(uid, []).append((t, p, k))
    for uid, l in by.items():
        for (t, p, k), (t2, p2, k2) in zip(l, l[1:]):
            if t2 - t >= min_ticks:
                res.append((uid, k, p, t, t2))
    return sorted(res, key=lambda r: r[3])


if __name__ == "__main__":
    a = sys.argv[1:]
    T, x, y = int(a[0]), int(a[1]), int(a[2])
    good = int(a[3]) if len(a) > 3 and a[3] != "-" else None
    until = int(a[4]) if len(a) > 4 else 9000
    run, bid, stamp, kind = trace(T, x, y, good, until)
    print("building", bid, "kind", kind, "stamp", stamp)
    for r in acts(run):
        if not r["ok"]:
            print("FAILED", r)
    for g in WATCH:
        ch = [c for c in run.changes(g) if c[0] > 1102]
        if ch:
            print(g, ch[:60])
    for s in stays(worker_path(run, 1100)):
        print("stay", s)
