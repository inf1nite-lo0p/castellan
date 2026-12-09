"""Which building tiles do units walk on? Replay the human's game and look where units stand.

    python3 -m mech.map_walk [T0 T1]       # default 16000 17000

Plays runs/human-1-plan-bench.json (the human's commands; same preset and seed as the bench) to
T1 with a units snapshot every 4 ticks from T0, then reads, right after the plan, the per-tile
building id array (map + 0x2029B0) and the buildings list. For every building kind: how many of
its footprint tiles ever had a unit on them (units of every kind, both players). Writes
mech/data/walk_T0_T1.json.
"""
import json
import os
import struct
import sys
from collections import Counter, defaultdict

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_mem import MAP, N, read, rows  # noqa: E402

PID = 28012
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")


def main(t0, t1):
    lab = Lab(PID)
    plan = json.load(open(os.path.join(ROOT, "runs", "human-1-plan-bench.json")))
    steps = [(s["tick"], s["cmd"]) for s in plan if s["tick"] <= t1]
    run = lab.game(steps, until=t1, snapshots=list(range(t0, t1 + 1, 4)) + [t1])
    lab.a("speed 20")
    rws = rows(lab)
    bid = read(lab, MAP + 0x2029B0, 2 * N)
    flags = read(lab, MAP + 0x165160, 4 * N)
    blds = {b[0]: b for b in run.at(t1)["buildings"]}

    def at(x, y):
        i = rws[y][0] + x
        return struct.unpack_from("<h", bid, 2 * i)[0], struct.unpack_from("<I", flags, 4 * i)[0]

    tiles_of = defaultdict(set)
    for y in range(400):
        for x in range(400):
            if rws[y][1] <= x < 400 - rws[y][1]:
                b, _ = at(x, y)
                if b in blds:
                    tiles_of[b].add((x, y))
    stood = Counter()
    kinds = defaultdict(Counter)
    for s in run.snaps:
        if s["tick"] < t0 or "units" not in s:
            continue
        for uid, owner, kind, x, y in s["units"]:
            if 0 <= x < 400 and 0 <= y < 400:
                stood[(x, y)] += 1
                kinds[(x, y)][kind] += 1
    per_kind = defaultdict(lambda: {"buildings": 0, "tiles": 0, "tiles_stood_on": 0, "unit_ticks": 0})
    for b, tiles in tiles_of.items():
        k = blds[b][2]
        pk = per_kind[k]
        pk["buildings"] += 1
        pk["tiles"] += len(tiles)
        pk["tiles_stood_on"] += sum(1 for t in tiles if stood[t])
        pk["unit_ticks"] += sum(stood[t] for t in tiles)
    out = {"t0": t0, "t1": t1, "per_kind": per_kind,
           "footprints": {str(b): {"kind": blds[b][2], "anchor": blds[b][3:5],
                                   "tiles": sorted([x - blds[b][3], y - blds[b][4]] for x, y in t)}
                          for b, t in tiles_of.items()},
           "stood": [[x, y, n] for (x, y), n in stood.items()],
           "stood_kinds": [[x, y, dict(c)] for (x, y), c in kinds.items()]}
    path = os.path.join(DATA, f"walk_{t0}_{t1}.json")
    json.dump(out, open(path, "w"))
    for k, v in sorted(per_kind.items()):
        print(k, v)
    return path


if __name__ == "__main__":
    a = [int(v) for v in sys.argv[1:3]] or [16000, 17000]
    print(main(*a))
