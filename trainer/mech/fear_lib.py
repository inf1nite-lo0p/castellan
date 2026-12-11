"""Shared helpers for the fear-factor measurements (mech/fear_*.py).

Popularity fields (player block = 0xD60000 + player*0x39F4), read by the agent's `popularity`:
  +0x2A5C bad things, +0x2A60 good things, +0x2A64 fear level, +0x2A4C work speed (%).
The real popularity is block+0x990 in 1/100 points (population.md).
"""
import os
import sys

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import Lab, Run, LabError, rgame, block, TICK  # noqa: E402,F401

PID = 28596
HERE = os.path.dirname(os.path.abspath(__file__))
B1 = block(1)
POP = B1 + 0x990
FEAR_FIELDS = {"bad": 0x2A5C, "good": 0x2A60, "fear": 0x2A64, "work_speed": 0x2A4C}

# free spots for 3x3-ish decorations, far from the keep's workers' paths (checked with type 60, size 7)
DECO_SPOTS = [(x, y) for y in (300, 308) for x in range(212, 284, 8)] + \
             [(x, y) for y in (316,) for x in range(212, 268, 8)]


def popf(snap):
    return snap["popularity"]


def find_spots(lab, typ, xs, ys, avoid=(), n=None):
    """Spots (x, y) on the grid xs*ys where `check typ` says yes in the current (fresh) game,
    skipping any spot within the boxes in `avoid` [(x0, y0, x1, y1)]."""
    out = []
    for y in ys:
        for x in xs:
            if any(x0 <= x <= x1 and y0 <= y <= y1 for x0, y0, x1, y1 in avoid):
                continue
            if lab.raw(f"check {typ} {x} {y}").get("can_build"):
                out.append((x, y))
                if n and len(out) >= n:
                    return out
    return out


def layout(lab, refresh=False):
    """Fixed spots for the fear experiments (cached in mech/data/fear_layout.json):
    hovels (type 54) north-east of the keep, woodcutter huts (51) south-west, decorations (3x3) north."""
    import json
    path = os.path.join(HERE, "data", "fear_layout.json")
    if os.path.exists(path) and not refresh:
        return json.load(open(path))
    lab.game([], until=20)
    lay = dict(
        granary=[194, 346],
        hovels=find_spots(lab, 54, range(212, 270, 5), range(300, 313, 5)),
        huts=find_spots(lab, 51, range(160, 216, 4), range(332, 380, 4), avoid=[(186, 318, 216, 352)]),
        deco=find_spots(lab, 65, range(170, 300, 7), range(280, 296, 7)),
    )
    json.dump(lay, open(path, "w"))
    return lay
