"""Do buildings make workers walk around them? A woodcutter's trips with and without a wall of hovels.

    python3 -m mech.map_detour

Control: one woodcutter at WC (the west grove, 100 tiles from the stockpile), built at tick 10.
Test: the same, plus a row of touching hovels (4x4 each) built at tick 450 across the
woodcutter's straight path (a row at y=ROW_Y from x ROW_X0 on, every 4 tiles). Units are
snapshotted every 8 ticks from tick 400 to 4400; the woodcutter (kind 3) is followed. Reports
per game: the woodcutter's positions, the ticks it arrives at / leaves the stockpile, trip times,
whether it ever stood on a hovel tile, and wood deliveries. Writes mech/data/detour.json.
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402

PID = 28012
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")
WC = (120, 264)
ROW_Y, ROW_X0, ROW_N = 300, 140, 12
T0, T1 = 400, 4400


def follow(run):
    track = []
    for s in run.snaps:
        if "units" not in s:
            continue
        w = [u for u in s["units"] if u[1] == 1 and u[2] == 3]
        if w:
            track.append([s["tick"], w[0][3], w[0][4]])
    return track


def main():
    lab = Lab(PID)
    out = {"woodcutter": WC, "row": {"y": ROW_Y, "x0": ROW_X0, "n": ROW_N}}
    base = [(10, f"build 51 {WC[0]} {WC[1]}"), (1, "pending 1 wood 400")]
    row = [(450, f"build 54 {ROW_X0 + 4 * i} {ROW_Y}") for i in range(ROW_N)]
    for name, steps in (("control", base), ("row", base + row)):
        run = lab.game(steps, until=T1, every=10, snapshots=list(range(T0, T1 + 1, 8)))
        out[name] = {"failed": run.failed, "track": follow(run), "wood": run.changes("wood"),
                     "buildings": run.at(T1)["buildings"]}
        print(name, "failed", run.failed[:3], "track points", len(out[name]["track"]))
    lab.a("speed 20")
    json.dump(out, open(os.path.join(DATA, "detour.json"), "w"))


if __name__ == "__main__":
    main()
