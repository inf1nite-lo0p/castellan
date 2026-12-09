"""How far woodcutters walk to their trees, whether a hut on the unreachable plateau gets a worker,
and how the tree table changes as trees are felled (atlas/mechanics/map_data.md).

    python3 -m mech.map_woodcut PID [UNTIL]

Huts (type 51): A beside the west grove, B at the map's south tip (~114 tiles from any tree),
C in the middle (~70 from the groves), P on the west plateau (another region of the game).
Snapshots `workers` every 40 ticks; the tree table is read at the end (deterministic games, so
running to several UNTILs gives a time series). Writes DIR/woodcut_UNTIL.json.
"""
import json
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_dump import read, DIR, TREES, TREE_LEN  # noqa: E402

HUTS = {"A": (112, 275), "B": (200, 385), "C": (200, 250), "P": (50, 200)}


def trees(lab):
    raw = read(lab, TREES, TREE_LEN)
    out = []
    for i in range(1, 2001):
        o = i * 0x9C
        if struct.unpack_from("<h", raw, o + 0x60)[0] == 0:
            continue
        out.append([i] + [struct.unpack_from("<h", raw, o + k)[0] for k in range(0, 0x9C, 2)])
    return out


def main(pid, until):
    lab = Lab(pid)
    steps = [(10 + 5 * i, f"build 51 {x} {y}") for i, (x, y) in enumerate(HUTS.values())]
    plan = steps + [(t, "snapshot workers") for t in range(40, until + 1, 40)]
    run = lab.game(plan, until=until)
    lab.a("speed 20")
    snaps = [{"tick": r["tick"], "workers": r["reply"].get("workers", [])}
             for r in run.results if r["cmd"].startswith("snapshot") and r["ok"]]
    out = {"huts": HUTS, "failed": run.failed, "snaps": snaps, "trees": trees(lab),
           "buildings": lab.a("buildings")["buildings"]}
    json.dump(out, open(os.path.join(DIR, f"woodcut_{until}.json"), "w"))
    return out


if __name__ == "__main__":
    o = main(int(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 24000)
    print(len(o["snaps"]), "snapshots", len(o["trees"]), "trees", o["failed"][:3])
