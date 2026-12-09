"""Placement rules that need a game: units on the ground, enclosed buildings, granary adjacency, enemy.

    python3 -m mech.map_rules units|enclosed|granary|enemy|touch

units:    a fresh game run to tick 400; every live unit's tile gets a size-1 `check` (type 58) and a
          hovel `check` anchored on it; compared with the empty-ground scan (scan_58, tick ~280).
enclosed: a woodcutter's hut at C=(185,300) alone (control) vs the same hut with 8 woodcutter's huts
          around it touching on every side and corner (a 9x9 block), built 20 ticks before the
          centre one (a first try put the 8 to sleep with `sleep 3 on`: then no hut got a worker,
          not even ones built later, so `sleep` holds for the kind). Follows kind-3 units every 8 ticks to tick 3000.
granary:  a granary built at (194,346); then `check 80` over x 180..215, y 335..365 (where may the
          second one go?). Same for the armory (81) at (214,332) and its neighbourhood.
enemy:    the Sultan's buildings and the reason-17 tiles of scan_58: the distance rule.
touch:    a hovel at (200,318), then hovels checked at every anchor touching it (edge, corner, gap 1).
Writes mech/data/rules_NAME.json.
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_scan import load  # noqa: E402

PID = 28012
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")


def units(lab):
    _, one = load(os.path.join(DATA, "scan_58_20-380_200-399_s1.json"))
    run = lab.game([], until=400, snapshots=[400])
    lab.a("speed 20")
    us = [[u["id"], u["owner"], u["kind"], u["x"], u["y"]] for u in lab.a("units 1")["units"]]
    pts = [(u[3], u[4]) for u in us]
    r1 = lab.many([f"check 58 {x} {y}" for x, y in pts])
    r4 = lab.many([f"check 54 {x - 1} {y - 1}" for x, y in pts])
    rows = []
    for (x, y), a, b, u in zip(pts, r1, r4, us):
        rows.append({"unit": u, "empty_ground_free": one.get((x, y)) == 255, "size1_ok": a.get("can_build"),
                     "size1_reason": a.get("reason"), "hovel_over_ok": b.get("can_build"), "hovel_reason": b.get("reason")})
    return {"tick": lab.a("state")["tick"], "units": rows, "snap_units_400": run.at(400)["units"]}


def follow(run, kind=3):
    out = {}
    for s in run.snaps:
        for u in s.get("units", []):
            if u[1] == 1 and u[2] == kind:
                out.setdefault(u[0], []).append([s["tick"], u[3], u[4]])
    return out


def enclosed(lab):
    cx, cy = 185, 300
    ring = [(cx + 3 * i, cy + 3 * j) for i in (-1, 0, 1) for j in (-1, 0, 1) if (i, j) != (0, 0)]
    res = {"centre": [cx, cy], "ring": ring}
    snaps = list(range(8, 3001, 8))
    ctl = lab.game([(30, f"build 51 {cx} {cy}")], until=3000, every=50, snapshots=snaps)
    steps = [(10, f"build 51 {x} {y}") for x, y in ring] + [(30, f"build 51 {cx} {cy}")]
    run = lab.game(steps, until=3000, every=50, snapshots=snaps)
    lab.a("speed 20")
    for name, r in (("control", ctl), ("enclosed", run)):
        res[name] = {"failed": r.failed, "woodcutters": follow(r), "buildings": r.at(3000)["buildings"],
                     "wood_owned": [(s["tick"], s["state"]["stock"]["wood"] + s["state"]["pending"]["wood"])
                                    for s in r.snaps if s["tick"] % 50 == 0]}
    return res


def granary(lab):
    res = {}
    for ty, (x, y), box in ((80, (194, 346), (180, 215, 335, 365)), (81, (214, 332), (200, 235, 320, 350))):
        run = lab.game([(500, f"build {ty} {x} {y}")], until=510)
        lab.a("speed 20")
        pts = [(px, py) for py in range(box[2], box[3] + 1) for px in range(box[0], box[1] + 1)]
        reps = lab.many([f"check {ty} {px} {py}" for px, py in pts])
        res[str(ty)] = {"first": [x, y], "failed": run.failed,
                        "ok": [[px, py] for (px, py), r in zip(pts, reps) if r.get("can_build")],
                        "reasons": sorted({r.get("reason") for r in reps if not r.get("can_build")}, key=str)}
    return res


def enemy(lab):
    lab.game([], until=20)
    lab.a("speed 20")
    return {"sultan_buildings": lab.a("buildings 2")["buildings"], "player1_buildings": lab.a("buildings 1")["buildings"]}


def touch(lab):
    lab.game([(500, "build 54 200 318")], until=510)
    lab.a("speed 20")
    pts = [(200 + dx, 318 + dy) for dx in range(-6, 7) for dy in range(-6, 7)]
    reps = lab.many([f"check 54 {x} {y}" for x, y in pts])
    return {"first": [200, 318], "ok": [[x - 200, y - 318] for (x, y), r in zip(pts, reps) if r.get("can_build")],
            "refused": [[x - 200, y - 318, r.get("reason")] for (x, y), r in zip(pts, reps) if not r.get("can_build")]}


if __name__ == "__main__":
    lab = Lab(PID)
    name = sys.argv[1]
    out = globals()[name](lab)
    path = os.path.join(DATA, f"rules_{name}.json")
    json.dump(out, open(path, "w"))
    print(path)
