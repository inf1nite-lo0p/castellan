"""Dump the map object, the tree (map object) table and the unit table of a running game, for
finding the map data (atlas/mechanics/map_data.md).

    python3 -m mech.map_dump PID TAG        # writes DIR/TAG_{map,trees,units}.bin + TAG_meta.json
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402

DIR = os.environ.get("MAPDUMP", "/tmp/claude-1000/s/882669978045/scratchpad/mapdata")
MAP, MAP_LEN = 0xFBB5E8, 0x401000
TREES, TREE_LEN = 0x161BEE0, 0x10 + 2001 * 0x9C
UNITS, UNIT_LEN = 0x177F5A8, 2500 * 0x490
BLD, BLD_LEN = 0x1A49AD8, 2000 * 0x32C
EXTRA = {"rows": (0xB32340, 400 * 12), "valid": (0x9A9CD8, 160000)}


def read(lab, addr, n):
    out = bytearray()
    while len(out) < n:
        k = min(65536, n - len(out))
        out += bytes.fromhex(lab.a(f"read {hex(addr + len(out))} {k}")["hex"])
    return bytes(out)


def dump(lab, tag, parts=("map", "trees", "units", "bld", "rows", "valid")):
    os.makedirs(DIR, exist_ok=True)
    spans = {"map": (MAP, MAP_LEN), "trees": (TREES, TREE_LEN), "units": (UNITS, UNIT_LEN),
             "bld": (BLD, BLD_LEN), **EXTRA}
    for p in parts:
        a, n = spans[p]
        open(os.path.join(DIR, f"{tag}_{p}.bin"), "wb").write(read(lab, a, n))
    st = lab.a("state")
    json.dump({"state": st}, open(os.path.join(DIR, f"{tag}_meta.json"), "w"))
    return st


if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]))
    parts = sys.argv[3].split(",") if len(sys.argv) > 3 else ("map", "trees", "units", "bld", "rows", "valid")
    print(dump(lab, sys.argv[2], parts).get("tick"))
