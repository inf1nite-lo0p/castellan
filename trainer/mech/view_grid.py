"""Check the tile <-> screen-grid formula against the game's own grid table (view.md).

The view object 0x9A9C18 keeps, at +0x4E5E0 (0x9F81F8), the screen grid used by the game's
centre-on-tile (0x4E38C0) and the F-key bookmarks: 400 rows of 200 (even rows) / 201 (odd rows)
cells, starting at index 8 for rotation 0, each holding a tile index (row table 0xB32340[y].start
+ x). This reads the whole grid and the row table and checks
    row r = x + y - 199,  col c = x - r // 2
on every cell. Usage: python3 mech/view_grid.py PID   (any screen with a 400x400 map loaded)
"""
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.view_lib import cell_to_tile, tile_to_cell  # noqa: E402

GRID = 0x9F81F8
ROWS = 0xB32340


def main(pid):
    lab = Lab(pid)
    n = 8 + 80200
    rs = lab.many([f"read {GRID + 4 * i} 4096" for i in range(0, n, 1024)])
    b = bytes.fromhex("".join(r["hex"] for r in rs))
    grid = struct.unpack("<%di" % (len(b) // 4), b)
    rt = bytes.fromhex(lab.a(f"read {ROWS} 4800")["hex"])
    start = [struct.unpack_from("<i", rt, 12 * y)[0] for y in range(400)]
    i, ok, bad = 8, 0, 0
    for r in range(400):
        for c in range(200 + r % 2):
            x, y = cell_to_tile(r, c)
            good = 0 <= y < 400 and start[y] + x == grid[i] and tile_to_cell(x, y) == (r, c)
            ok += good
            bad += not good
            i += 1
    print({"cells": ok + bad, "agree": ok, "disagree": bad})
    return bad == 0


if __name__ == "__main__":
    main(int(sys.argv[1]))
