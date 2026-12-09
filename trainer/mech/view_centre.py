"""Centre the view on tiles by poking and take a screenshot of each (view.md).

Screenshots: PrintWindow of this window only (works off-screen), PNGs in the directory given.
Usage: python3 mech/view_centre.py PID OUTDIR   (a fresh lab game: keep at 197,323)
"""
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.view_lib import View  # noqa: E402

TARGETS = [("keep", 199, 325), ("stockpile", 206, 327), ("west", 150, 300), ("north", 200, 200),
           ("sultan_clamped", 381, 194)]


def main(pid, outdir):
    lab = Lab(pid)
    v = View(lab)
    v.edge(False)
    os.makedirs(outdir, exist_ok=True)
    for name, x, y in TARGETS:
        xy = v.centre(x, y)
        time.sleep(0.3)
        v.shot(os.path.join(outdir, f"centre_{name}.png"))
        print(name, (x, y), "view", xy, "reads back", v.get(), "centre tile", v.centre_tile())
    v.edge(True)


if __name__ == "__main__":
    main(int(sys.argv[1]), sys.argv[2])
