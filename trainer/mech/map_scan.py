"""Placement scans of Aw-Lub: ask the game's own placement check (`check TYPE X Y`) at many anchors.

    python3 -m mech.map_scan TYPE X0 X1 Y0 Y1 [STEP]     # one rectangle, saved to mech/data/scan_TYPE_....json

Each scan starts a fresh game (benchmark preset, seed 1181), runs it to tick 20, puts it at the
slowest speed (20) and sends the checks in batches (about 250 a second). The result per anchor is
a code: 255 = can be placed, otherwise the game's reason (0 = no message: ground taken or unusable;
see text group 77 for the others).

`load(path)` gives (meta, codes) with codes[(x, y)].
"""
import json
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402

PID = 28012
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")
OK = 255


def fresh(lab, until=20):
    lab.game([], until=until)
    lab.a("speed 20")


def scan(lab, ty, xs, ys, new_game=True):
    """codes {(x, y): code} for type `ty` over xs x ys (current game unless new_game)."""
    if new_game:
        fresh(lab)
    pts = [(x, y) for y in ys for x in xs]
    out = {}
    t0 = time.time()
    reps = lab.many([f"check {ty} {x} {y}" for x, y in pts])
    for (x, y), r in zip(pts, reps):
        if not r.get("ok"):
            out[(x, y)] = -1
        else:
            out[(x, y)] = OK if r["can_build"] else int(r["reason"])
    tick = lab.a("state")["tick"]
    return out, {"type": ty, "seconds": round(time.time() - t0, 1), "tick_after": tick}


def save_scan(ty, xs, ys, codes, meta):
    os.makedirs(DATA, exist_ok=True)
    name = f"scan_{ty}_{xs[0]}-{xs[-1]}_{ys[0]}-{ys[-1]}_s{xs[1]-xs[0] if len(xs) > 1 else 1}.json"
    path = os.path.join(DATA, name)
    rows = [[codes[(x, y)] for x in xs] for y in ys]
    json.dump({**meta, "xs": list(xs), "ys": list(ys), "rows": rows}, open(path, "w"))
    return path


def load(path):
    d = json.load(open(path))
    codes = {}
    for y, row in zip(d["ys"], d["rows"]):
        for x, c in zip(d["xs"], row):
            codes[(x, y)] = c
    return d, codes


if __name__ == "__main__":
    ty, x0, x1, y0, y1 = map(int, sys.argv[1:6])
    st = int(sys.argv[6]) if len(sys.argv) > 6 else 1
    lab = Lab(PID)
    xs, ys = list(range(x0, x1 + 1, st)), list(range(y0, y1 + 1, st))
    codes, meta = scan(lab, ty, xs, ys)
    print(save_scan(ty, xs, ys, codes, meta), meta)
