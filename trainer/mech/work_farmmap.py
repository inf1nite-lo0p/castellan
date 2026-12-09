"""work_farmmap: find where a farm's field (crop growth) is kept: in the per-tile map arrays.

A farm game (wheat (211,351), hops (223,351), orchard (199,351), dairy (187,351), granary, hovels,
2 stockpile builds; starting goods other than wood/gold zeroed) is played to T0, then the whole map
object (0xFBB5E8, 0x3C0000 bytes, which holds every per-tile array) is dumped a few times while the
game runs at speed 50. For each dump pair the changed bytes are mapped back to (array offset, tile x, y)
with the row table (mech/map_mem.py), and the ones inside the farm plots are kept.

    python3 mech/work_farmmap.py PID find          # dumps and lists the changing arrays inside plots
    python3 mech/work_farmmap.py PID track OFF...  # then reads those arrays over the plots ~4 times a second
Writes SCR/work_farmmap_*.json.
"""
import json
import os
import struct
import sys
import time

from mech.work_lib import start, SCR, _call
from mech.food_common import clean_start, base

MAP, SIZE, ROWS, N = 0xFBB5E8, 0x3C0000, 0xB32340, 80400
FARMS = {"wheat": (70, 211, 351, 9), "hops": (71, 223, 351, 9), "orchard": (72, 199, 351, 10),
         "dairy": (73, 187, 351, 10)}
T0 = 700


def steps():
    s = clean_start() + base() + [(3, "pending 1 wood 300"), (602, "build 80 212 336")]
    s += [(603 + i, f"build {T} {x} {y}") for i, (T, x, y, _) in enumerate(FARMS.values())]
    return s


def read(pid, addr, n):
    cmds, chunks = [], []
    for o in range(0, n, 65536):
        cmds.append(f"read {hex(addr + o)} {min(65536, n - o)}")
    for r in _call(pid, cmds):
        chunks.append(bytes.fromhex(r["hex"]))
    return b"".join(chunks)


def rows(pid):
    raw = read(pid, ROWS, 400 * 12)
    return [struct.unpack_from("<iii", raw, 12 * y) for y in range(400)]


def tile_of(idx, rw):
    """tile index -> (x, y) using rows (start, first x, cum)."""
    for y, (st, fx, cum) in enumerate(rw):
        if st <= idx < st + 400 and fx <= idx - st:
            return idx - st, y
    return None


def plots():
    out = {}
    for name, (_, x, y, sz) in FARMS.items():
        for dx in range(sz):
            for dy in range(sz):
                out[(x + dx, y + dy)] = name
    return out


def tick(pid):
    return _call(pid, ["state"])[0]["tick"]


if __name__ == "__main__":
    pid, mode = int(sys.argv[1]), sys.argv[2]
    if mode == "find":
        info = start(pid, steps(), T0)
        print("failed", info["failed"])
        rw = rows(pid)
        # index of plot tiles
        pl = plots()
        idx_of = {rw[y][0] + x: (x, y) for (x, y) in pl}
        dumps = []
        for i in range(8):
            t = tick(pid)
            dumps.append((t, read(pid, MAP, SIZE)))
            print("dump at", t, flush=True)
            time.sleep(25)
        found = {}
        for (t0, a), (t1, b) in zip(dumps, dumps[1:]):
            for blk in range(0, SIZE, 4096):
                if a[blk:blk + 4096] != b[blk:blk + 4096]:
                    for o in range(blk, min(blk + 4096, SIZE)):
                        if a[o] != b[o]:
                            found.setdefault(o, []).append((t1, a[o], b[o]))
        # changed bytes that fall on a plot tile of a known per-tile array (mech/map_mem.ARRAYS)
        from mech.map_mem import ARRAYS
        for base_, es in sorted(ARRAYS.items()):
            per = {}
            for idx, xy in idx_of.items():
                for k in range(es):
                    if base_ + idx * es + k in found:
                        per.setdefault(pl[xy], set()).add(xy)
            print(hex(base_), es, {k: len(v) for k, v in per.items()})
        # clusters of changed offsets (gaps < 64)
        offs = sorted(found)
        cl, start_ = [], None
        for i, o in enumerate(offs):
            if start_ is None:
                start_, prev = o, o
            elif o - prev > 64:
                cl.append((start_, prev)); start_ = o
            prev = o
        if start_ is not None:
            cl.append((start_, prev))
        print("changed bytes", len(found), "clusters", len(cl))
        for c in cl[:80]:
            print(hex(c[0]), hex(c[1]), c[1] - c[0] + 1)
        # keep the dumps for later inspection
        import gzip, pickle
        with gzip.open(os.path.join(SCR, "work_farmmap_dumps.pkl.gz"), "wb") as f:
            pickle.dump({"dumps": dumps, "rows": rw}, f)

    if mode == "track":
        secs = float(sys.argv[3]) if len(sys.argv) > 3 else 300
        speed = int(sys.argv[4]) if len(sys.argv) > 4 else 50
        offs = [int(o, 16) for o in sys.argv[5:]] or [0x3290A0]
        info = start(pid, steps(), T0)
        print("failed", info["failed"])
        blds = {b[2]: b[0] for b in info["buildings"]}
        fid = {name: blds[{70: 30, 71: 31, 72: 32, 73: 33}[T]] for name, (T, *_r) in FARMS.items()}
        rw = rows(pid)
        cmds, keys = ["state"], []
        for off in offs:
            for name, (_, x, y, sz) in FARMS.items():
                for yy in range(y, y + sz):
                    cmds.append(f"read {hex(MAP + off + rw[yy][0] + x)} {sz}")
                    keys.append(("tile", off, name, yy))
        for name, bid in fid.items():
            cmds.append(f"read {hex(0x1A49AD8 + bid * 0x32C)} 812")
            keys.append(("bld", name, bid))
        _call(pid, [f"speed {speed}"])
        out, end, n = [], time.time() + secs, 0
        while time.time() < end:
            if n % 50 == 0:
                _call(pid, [f"speed {speed}"])
            r = _call(pid, cmds)
            t = r[0]["tick"]
            row = {"tick": t}
            for k, x in zip(keys, r[1:]):
                row[repr(k)] = x["hex"]
            if not out or any(out[-1][k] != v for k, v in row.items() if k != "tick"):
                out.append(row)
            n += 1
        path = os.path.join(SCR, f"work_farmmap_track_{sys.argv[2]}.json")
        json.dump({"farm_ids": fid, "rows": rw, "offs": offs, "samples": out}, open(path, "w"))
        print("samples", len(out), "last tick", out[-1]["tick"], path)
