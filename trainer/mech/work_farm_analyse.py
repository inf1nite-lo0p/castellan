"""work_farm_analyse: per-tile crop values from a farm track (mech/work_farmmap.py track).

    python3 mech/work_farm_analyse.py NAME [FARM] [OFF]
Prints, for each field tile of FARM (wheat/hops/orchard/dairy) that ever changes, its value at each change
(tick:value), and a summary of how fast values rise (ticks per +1) and which values come before a drop.
"""
import json
import os
import sys
from mech.work_lib import SCR

if __name__ == "__main__":
    name = sys.argv[1]
    farm = sys.argv[2] if len(sys.argv) > 2 else "wheat"
    off = int(sys.argv[3], 16) if len(sys.argv) > 3 else 0x3290A0
    d = json.load(open(os.path.join(SCR, f"work_farmmap_track_{name}.json")))
    keys = [k for k in d["samples"][0] if k.startswith("('tile', %d, '%s'" % (off, farm))]
    keys.sort(key=lambda k: int(k.rsplit(",", 1)[1].strip(" )")))
    tiles = {}
    for s in d["samples"]:
        for k in keys:
            y = int(k.rsplit(",", 1)[1].strip(" )"))
            row = bytes.fromhex(s[k])
            for x, v in enumerate(row):
                ev = tiles.setdefault((x, y), [])
                if not ev or ev[-1][1] != v:
                    ev.append((s["tick"], v))
    rises, before_drop, after_drop = [], {}, {}
    for (x, y), ev in sorted(tiles.items(), key=lambda kv: (kv[0][1], kv[0][0])):
        if len(ev) < 2:
            continue
        print(f"tile dx={x} y={y}: " + " ".join(f"{t}:{v}" for t, v in ev[:60]))
        for (t0, v0), (t1, v1) in zip(ev, ev[1:]):
            if v1 == v0 + 1:
                rises.append((v0, t1 - t0))
            elif v1 < v0:
                before_drop[v0] = before_drop.get(v0, 0) + 1
                after_drop[v1] = after_drop.get(v1, 0) + 1
    if rises:
        import statistics as st
        by = {}
        for v, dt in rises:
            by.setdefault(v // 10 * 10, []).append(dt)
        print("ticks per +1 by value band:", {k: (len(v), round(st.median(v))) for k, v in sorted(by.items())})
    print("values just before a drop:", dict(sorted(before_drop.items())))
    print("values just after a drop:", dict(sorted(after_drop.items())))
