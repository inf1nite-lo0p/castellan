"""units_sampling: how often must the unit fields be read for the delivery count to stay exact?

    python3 -m mech.units_sampling REC.pkl [STEP ...]

Replays a dense recording (mech/units_record.py) using only every STEP-th reading and prints, per good,
the counted deliveries (mech/units_count.py) against the full-rate count, with the largest tick gap used.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.units_count import count  # noqa: E402
from mech.units_record import load  # noqa: E402


def per_good(c):
    out = {}
    for (w, g), v in c.items():
        out[g] = out.get(g, 0) + v
    return out


def per_building(c):
    return {k: v for k, v in c.items() if v}


if __name__ == "__main__":
    S = load(sys.argv[1])
    steps = [int(x) for x in sys.argv[2:]] or [1, 2, 4, 8, 16, 24, 32, 48, 64]
    base, _, _ = count(S, 1)
    bg = per_good(base)
    print("full rate:", dict(sorted(bg.items())))
    for k in steps:
        d, _, ticks = count(S, k)
        gaps = [b - a for a, b in zip(ticks, ticks[1:])]
        g = per_good(d)
        diff = {x: g.get(x, 0) - bg.get(x, 0) for x in bg if g.get(x, 0) != bg.get(x, 0)}
        bdiff = {k2: d.get(k2, 0) - base.get(k2, 0) for k2 in set(base) | set(d) if d.get(k2, 0) != base.get(k2, 0)}
        print(f"step {k:3d}: mean gap {sum(gaps) / len(gaps):5.1f} ticks, max gap {max(gaps):4d} | "
              f"{'exact' if not bdiff else 'off: ' + str(diff) + ' by building ' + str(bdiff)}")
