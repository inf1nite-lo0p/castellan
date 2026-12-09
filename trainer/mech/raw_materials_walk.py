"""Walking speed to the tick: the woodcutter of a hut at (266,266) walking loaded (hut -> stockpile,
ticks 4700..6240) and unloaded (stockpile -> hut, 6330..7850). Per-tick positions; for each tile
step: ticks taken and the direction (straight = one coordinate changes, diagonal = both).

    python3 -m mech.raw_materials_walk loaded|unloaded|campfire
"""
import sys
from collections import defaultdict
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks

WIN = {"loaded": (4700, 6240), "unloaded": (6330, 7850), "campfire": (320, 2080)}


def steps_of(tr):
    out = []
    for a, b in zip(tr, tr[1:]):
        dx, dy = b[2] - a[2], b[3] - a[3]
        out.append((a[0], b[0] - a[0], (dx, dy)))
    return out


if __name__ == "__main__":
    which = sys.argv[1]
    a, b = WIN[which]
    lab = Lab(PID)
    tr = []
    for c in range(a, b, 400):   # short per-tick windows, one game each (long ones stall)
        run = game(lab, zero_pending() + [(150, "build 51 266 266")], until=min(b, c + 400), every=None,
                   windows=[(c, min(b, c + 400))])
        part = [p for p in tracks(run, kinds={1, 3})[1] if c <= p[0] <= min(b, c + 400)]
        tr += [p for p in part if not tr or p[0] > tr[-1][0]]
    # keep only changes
    tr = [p for i, p in enumerate(tr) if i == 0 or p[1:] != tr[i - 1][1:]]
    st = steps_of(tr)
    by = defaultdict(list)
    for t, d, v in st:
        by[v].append(d)
    print("elapsed", run.elapsed)
    for v, ds in sorted(by.items()):
        print(v, len(ds), "mean %.2f" % (sum(ds) / len(ds)), sorted(set(ds)))
    print("first/last", tr[0], tr[-1])
    print("sequence", [(t, d) for t, d, v in st][:80])
