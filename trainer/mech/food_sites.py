"""food_sites: find where farms (types 70, 71, 72, 73) can be placed near player 1 on Aw-Lub.

Runs `check TYPE X Y` on every tile of a box south of the keep (in the running game of the window)
and writes mech/food_sites.json: {type: [[x, y], ...]} of placeable anchor tiles.
Usage: python3 mech/food_sites.py PID
"""
import json, os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab

def main(pid):
    lab = Lab(pid)
    pts = [(x, y) for y in range(335, 390) for x in range(150, 260)]
    out = {}
    for T in (70, 71, 72, 73, 57):
        rs = lab.many([f"check {T} {x} {y}" for x, y in pts])
        out[T] = [[x, y] for (x, y), r in zip(pts, rs) if r.get("can_build")]
        print(T, len(out[T]))
    json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "food_sites.json"), "w"))

if __name__ == "__main__":
    main(int(sys.argv[1]))
