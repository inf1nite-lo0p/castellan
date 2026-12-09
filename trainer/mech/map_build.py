"""Build every placeable type once: its kind, its exact footprint, and the tiles it blocks.

    python3 -m mech.map_build [TYPE ...]      # default: every type in `types` except the unsupported

Per type:
  1. a fresh game to tick 500 (starting goods mostly in; gold 2,320), then `check` anchors near the
     keep (a spiral over x 130..270, y 280..360, step 1) until the game accepts one;
  2. a fresh game that builds it there at tick 500 (planned `build`), snapshot of buildings at 510;
  3. after the plan: the new record's kind (from the snapshot), the tiles carrying its building id
     in the map's per-tile building array (map + 0x2029B0, i16), and a size-1 `check` (type 58,
     size 1) of every tile from anchor-4 to anchor+size+4: refused tiles = what the building blocks.
Writes mech/data/build_TYPE.json.
"""
import json
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_mem import MAP, rows  # noqa: E402

PID = 28012
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")
UNSUPPORTED = {101} | set(range(140, 148))
PROBE = 58   # a size-1 type
T0 = 500


def spiral(cx, cy, r):
    pts = [(x, y) for x in range(cx - r, cx + r + 1) for y in range(cy - r, cy + r + 1)]
    return sorted(pts, key=lambda p: (abs(p[0] - cx) + abs(p[1] - cy), p))


def find_spot(lab, ty, cands):
    for i in range(0, len(cands), 400):
        part = cands[i:i + 400]
        reps = lab.many([f"check {ty} {x} {y}" for x, y in part])
        for (x, y), r in zip(part, reps):
            if r.get("ok") and r.get("can_build"):
                return x, y, r["size"]
    return None


def bid_tiles(lab, rws, x0, x1, y0, y1):
    """{(x, y): building id} over the box from the per-tile i16 array."""
    out = {}
    for y in range(max(0, y0), min(400, y1 + 1)):
        start = rws[y][0]
        a = MAP + 0x2029B0 + 2 * (start + x0)
        raw = bytes.fromhex(lab.a(f"read {hex(a)} {2 * (x1 - x0 + 1)}")["hex"])
        for i in range(x1 - x0 + 1):
            v = struct.unpack_from("<h", raw, 2 * i)[0]
            if v:
                out[(x0 + i, y)] = v
    return out


def one(lab, ty, size, spot=None):
    res = {"type": ty, "size_types": size}
    if spot is None:
        lab.game([], until=T0)
        lab.a("speed 20")
        spot = find_spot(lab, ty, spiral(200, 318, 45))
        if spot is None:
            r = lab.raw(f"check {ty} 190 300")
            res["error"] = f"no anchor accepted near the keep; check 190 300 says {r}"
            return res
    x, y = spot[0], spot[1]
    res["anchor"] = [x, y]
    run = lab.game([(T0, f"build {ty} {x} {y}")], until=T0 + 10, snapshots=[T0 - 1, T0 + 10])
    if run.failed:
        res["error"] = run.failed[0].get("error")
        return res
    lab.a("speed 20")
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
    want = [int(t) for t in sys.argv[1:]] or [t for t in types if t not in UNSUPPORTED]
    os.makedirs(DATA, exist_ok=True)
    for ty in want:
        try:
            r = one(lab, ty, types[ty])
        except Exception as e:  # keep going: report it
            r = {"type": ty, "error": repr(e)}
        json.dump(r, open(os.path.join(DATA, f"build_{ty}.json"), "w"))
        print(ty, r.get("anchor"), r.get("new_records"), r.get("error"), flush=True)
