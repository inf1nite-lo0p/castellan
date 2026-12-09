"""Find a building's internal counters: run a game to tick T0 with the building(s) placed, then read
the building record (base 0x1A49AD8 + id*812, per shc-bridge addresses.rs) live at game speed every
~0.5 s, and print the 16-bit fields that change, with the tick.

    python3 -m mech.raw_materials_bldg_mem T0 SECONDS "build 56 171 331" "build 55 180 335" ...
"""
import json
import os
import struct
import sys
import time
from mech.raw_materials_common import Lab, PID, SCRATCH, game, zero_pending

BASE, STRIDE = 0x1A49AD8, 812

if __name__ == "__main__":
    t0, secs = int(sys.argv[1]), float(sys.argv[2])
    builds = sys.argv[3:]
    lab = Lab(PID)
    steps = zero_pending(wood=150) + [(150 + 2 * i, b) for i, b in enumerate(builds)]
    run = game(lab, steps, until=t0, every=None, windows=[(t0 - 1, t0 - 1)])
    mine = [b for b in next(s for s in run.snaps if "buildings" in s)["buildings"] if b[1] == 1]
    print("buildings", mine)
    lab.a("speed 90")
    rec = {b[0]: [] for b in mine if b[2] not in (41, 71, 72, 73, 55, 10)}
    end = time.time() + secs
    while time.time() < end:
        tk = lab.a("state")["tick"]
        for bid in rec:
            raw = bytes.fromhex(lab.a(f"read {hex(BASE + bid * STRIDE)} {STRIDE}")["hex"])
            rec[bid].append((tk, raw))
        time.sleep(0.4)
    out = {}
    for bid, rows in rec.items():
        n = STRIDE // 2
        vals = [struct.unpack(f"<{n}H", r) for _, r in rows]
        ticks = [t for t, _ in rows]
        ch = {}
        for i in range(n):
            col = [v[i] for v in vals]
            if len(set(col)) > 1:
                ch[hex(i * 2)] = col
        out[bid] = {"ticks": ticks, "changing": ch}
        print("building", bid, "ticks", ticks[0], "..", ticks[-1], "samples", len(ticks))
        for off, col in ch.items():
            if len(set(col)) <= 25:
                print("  ", off, col)
    json.dump(out, open(os.path.join(SCRATCH, "bldg_mem.json"), "w"))
    lab.a("speed 50")
