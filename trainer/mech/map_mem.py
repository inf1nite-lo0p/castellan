"""Read Aw-Lub's per-tile arrays from game memory (read-only).

The game keeps the map as a diamond inside the 400x400 grid: 80,400 real tiles. Tile (x, y) is
valid when the byte VALID[y*400 + x] is non-zero (0x9A9CD8), and its index in every per-tile
array is ROWS[y].start + x (ROWS: 0xB32340, 12 bytes per row: start, first x, cumulative count).
Per-tile arrays live in the map object (0xFBB5E8) at fixed offsets: found as `[map + index + OFF]`
in the placement check (0x4F9590, 0x4F96A0) and by counting such operands in re/text.lst.

    python3 -m mech.map_mem            # dump everything to mech/data/mem_*.bin (+ rows.json)
"""
import json
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402

PID = 28012
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")
MAP = 0xFBB5E8
VALID = 0x9A9CD8
ROWS = 0xB32340
N = 80400
# offset in the map object -> element size (bytes)
ARRAYS = {0x165160: 4, 0x2029B0: 2, 0x1B3FE0: 1, 0x1C7B80: 1, 0x229DD0: 1, 0x28C020: 1, 0x29FA30: 1,
          0x2B3440: 1, 0x2C6E50: 1, 0x2DA860: 1, 0x2EE270: 1, 0x3290A0: 1, 0x39ED00: 1}


def read(lab, addr, n):
    out = b""
    while len(out) < n:
        k = min(65536, n - len(out))
        out += bytes.fromhex(lab.a(f"read {hex(addr + len(out))} {k}")["hex"])
    return out


def rows(lab):
    raw = read(lab, ROWS, 400 * 12)
    return [struct.unpack_from("<iii", raw, 12 * y) for y in range(400)]


def dump(lab, tag=""):
    os.makedirs(DATA, exist_ok=True)
    json.dump(rows(lab), open(os.path.join(DATA, "rows.json"), "w"))
    open(os.path.join(DATA, "mem_valid.bin"), "wb").write(read(lab, VALID, 160000))
    for off, size in ARRAYS.items():
        open(os.path.join(DATA, f"mem_{off:06x}{tag}.bin"), "wb").write(read(lab, MAP + off, N * size))


class Tiles:
    """Per-tile values by (x, y) from the dumped arrays."""

    def __init__(self, tag=""):
        self.rows = json.load(open(os.path.join(DATA, "rows.json")))
        self.valid = open(os.path.join(DATA, "mem_valid.bin"), "rb").read()
        self.arr = {}
        for off, size in ARRAYS.items():
            p = os.path.join(DATA, f"mem_{off:06x}{tag}.bin")
            if os.path.exists(p):
                self.arr[off] = (open(p, "rb").read(), size)

    def ok(self, x, y):
        return 0 <= x < 400 and 0 <= y < 400 and self.valid[y * 400 + x] != 0

    def get(self, off, x, y):
        if not self.ok(x, y):
            return None
        b, size = self.arr[off]
        i = self.rows[y][0] + x
        return int.from_bytes(b[i * size:(i + 1) * size], "little", signed=(size == 2))


if __name__ == "__main__":
    lab = Lab(PID)
    dump(lab, sys.argv[1] if len(sys.argv) > 1 else "")
    print("dumped to", DATA)
