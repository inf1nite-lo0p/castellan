"""Watch the records of newly built buildings (and their workers) over a stretch of a game.

    python3 -m mech.site_watch PID NAME T0 UNTIL SPEED "build 56 171 331" "build 55 180 335" ...

Starts a fresh game (seed 1181, starting goods other than 60 wood (env SITE_WOOD) removed), places the buildings from
tick 150 (SITE_GAP ticks apart, default 4), runs flat out to T0, then samples at game speed SPEED until UNTIL: every watched building's
whole 0x32C-byte record, every worker unit of player 1 (not peasants, not the lord's kinds 55/57) that exists at T0 (whole 0x490-byte
record), and the four starting stockpile piles. Saves SCRATCH/NAME.pkl = {"buildings", "units",
"samples"} and prints the 16-bit fields that change with at most 40 distinct changes.
"""
import pickle
import os
import sys
from mech.site_lib import setup, sample, units, changing, SCRATCH

if __name__ == "__main__":
    pid, name, t0, until, speed = int(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
    builds = sys.argv[6:]
    lab, bs = setup(pid, builds, t0, wood=int(os.environ.get("SITE_WOOD", 60)),
                    gap=int(os.environ.get("SITE_GAP", 4)))
    us = [u for u in units(lab) if u["kind"] not in (1, 55, 57)]
    print("buildings", bs)
    print("units", us)
    bids = [b["id"] for b in bs if b["id"] >= 6]
    uids = [u["id"] for u in us]
    s = sample(lab, bids, uids, until_tick=until, speed=speed)
    pickle.dump({"buildings": bs, "units": us, "samples": s}, open(os.path.join(SCRATCH, name + ".pkl"), "wb"))
    lab.a("speed 50")
    print("samples", len(s), s[0][0], s[-1][0])
    for b in bids:
        ch = changing(s, b, maxdistinct=40)
        print("building", b, {hex(o): v for o, v in ch.items()})
    for u in uids:
        ch = changing(s, u, which="u", maxdistinct=40)
        print("unit", u, {hex(o): v for o, v in ch.items()})
