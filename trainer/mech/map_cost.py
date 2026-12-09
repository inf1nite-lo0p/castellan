"""Build the types the first pass could not (no goods yet) and measure what each type costs.

    python3 -m mech.map_cost [TYPE ...]

A game with extra goods given at tick 1 (`pending 1 wood 300`, stone 300, iron 100, pitch 100,
gold 3000; all of it has arrived by tick ~1,300), tax 3 (no tax, no bribes); at tick 1500 the type is
built at the anchor found by map_build's spiral search (a fresh game at tick 1500). Cost = goods owned (in
store + pending) at tick 2999 minus at tick 3010 (nothing else moves goods then: checked with a control game
without the build). Footprint read as in map_build. Writes mech/data/cost_TYPE.json.
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_build import DATA, PROBE, bid_tiles, find_spot, spiral  # noqa: E402
from mech.map_mem import rows  # noqa: E402

PID = 28012
T0 = 1500
GIFT = [(1, "pending 1 wood 300"), (1, "pending 1 stone 300"), (1, "pending 1 iron 100"),
        (1, "pending 1 pitch 100"), (1, "pending 1 gold 3000"), (1, "tax 3")]
GOODS = ("wood", "stone", "iron", "pitch", "gold")


def goods(s):
    # stock + pending: a full stockpile refills from pending as soon as goods are spent
    return {g: s["state"]["stock"][g] + s["state"]["pending"][g] for g in GOODS}


def spots(lab, types):
    """One fresh game at tick 1500: the first anchor the game accepts for each type (spiral)."""
    lab.game(GIFT, until=T0)
    lab.a("speed 20")
    return {ty: find_spot(lab, ty, spiral(200, 318, 45)) for ty in types}


def control(lab):
    ctl = lab.game(GIFT, until=T0 + 10, snapshots=[T0 - 1, T0 + 10])
    return goods(ctl.at(T0 - 1)), goods(ctl.at(T0 + 10))


def one(lab, ty, size, spot, ctl):
    res = {"type": ty, "size_types": size}
    if spot is None:
        res["error"] = f"no anchor accepted near the keep at tick 1500: {lab.raw(f'check {ty} 200 318')}"
        return res
    x, y = spot[0], spot[1]
    res["anchor"] = [x, y]
    run = lab.game(GIFT + [(T0, f"build {ty} {x} {y}")], until=T0 + 10, snapshots=[T0 - 1, T0 + 1, T0 + 10])
    if run.failed:
        res["error"] = run.failed[0].get("error")
        return res
    lab.a("speed 20")
    g0, g1 = goods(run.at(T0 - 1)), goods(run.at(T0 + 10))
    c0, c1 = ctl
    res["cost"] = {g: (g0[g] - g1[g]) - (c0[g] - c1[g]) for g in GOODS}
    before = {b[0] for b in run.at(T0 - 1)["buildings"]}
    new = [b for b in run.at(T0 + 10)["buildings"] if b[0] not in before]
    res["new_records"] = new
    rws = rows(lab)
    m = 4 + max(size, 1)
    ids = bid_tiles(lab, rws, x - m, x + m + max(size, 1), y - m, y + m + max(size, 1))
    newids = {b[0] for b in new}
    res["tiles_by_id"] = {str(i): sorted([px - x, py - y] for (px, py), v in ids.items() if v == i) for i in newids}
    box = [(px, py) for py in range(y - 4, y + max(size, 1) + 4) for px in range(x - 4, x + max(size, 1) + 4)]
    reps = lab.many([f"check {PROBE} {px} {py}" for px, py in box])
    res["probe_refused"] = sorted([px - x, py - y, r.get("reason")] for (px, py), r in zip(box, reps)
                                  if r.get("ok") and not r.get("can_build"))
    return res


if __name__ == "__main__":
    lab = Lab(PID)
    types = dict(lab.a("types")["types"])
    want = [int(t) for t in sys.argv[1:]]
    sp = spots(lab, want)
    ctl = control(lab)
    print("control", ctl, flush=True)
    for ty in want:
        try:
            r = one(lab, ty, types[ty], sp[ty], ctl)
        except Exception as e:
            r = {"type": ty, "error": repr(e)}
        json.dump(r, open(os.path.join(DATA, f"cost_{ty}.json"), "w"))
        print(ty, r.get("anchor"), r.get("cost"), [b[2] for b in r.get("new_records", [])], r.get("error"), flush=True)
