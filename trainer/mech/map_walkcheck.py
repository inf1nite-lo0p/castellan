"""Check the agent's walking steps (`map`, land.rs) against a real walk: a woodcutter's hut far
from the trees (200,385); its worker's trip from the door to its tree, read every 8 ticks.

    python3 -m mech.map_walkcheck PID
Prints the steps the BFS over the game's walk bits predicts (door -> tree's work tile) and the
ticks the walk took (a woodcutter walks 24 ticks a step: raw_materials.md).
"""
import json, os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_dump import DIR  # noqa: E402

HUT = (200, 385)


def main(pid):
    lab = Lab(pid)
    plan = [(10, f"build 51 {HUT[0]} {HUT[1]}")] + [(t, "snapshot workers") for t in range(400, 6001, 8)]
    run = lab.game(plan, until=6000)
    lab.a("speed 20")
    track = []
    for r in run.results:
        if r["cmd"].startswith("snapshot") and r["ok"]:
            for w in r["reply"].get("workers", []):
                if w[1] == 3:
                    track.append((r["tick"], w[2], w[3], w[4], w[5], w[11], w[6]))
    m = lab.a("map")
    json.dump({"track": track, "walk": m["walk"]}, open(os.path.join(DIR, "walkcheck.json"), "w"))
    return track, m


def legs(track):
    """Walks: (start tick, from, end tick, to) between standing spells."""
    out, cur = [], None
    for t, x, y, tx, ty, mv, tk in track:
        if mv == 2 and cur is None:
            cur = (t, (x, y), (tx, ty))
        if mv != 2 and cur is not None:
            out.append((cur[0], cur[1], t, (x, y), cur[2]))
            cur = None
    return out


if __name__ == "__main__":
    tr, m = main(int(sys.argv[1]))
    for leg in legs(tr):
        print(leg)
