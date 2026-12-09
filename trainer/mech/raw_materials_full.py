"""Stockpile full: wood 39 arrives (36 after the hut: one pile with room for 12), stone fills the other
3 piles; the woodcutter of a hut at (266,266) then brings 18. What is stored and what does he do?"""
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks
from mech.raw_materials_wc_long import stops

if __name__ == "__main__":
    lab = Lab(PID)
    steps = zero_pending(keep={"stone": 1000}, wood=39) + [(150, "build 51 266 266")]
    run = game(lab, steps, until=8600, every=10, units_every=20, speed=3000)
    print("failed", run.failed)
    s = run.snaps[-1]["state"]
    print("end stock wood", s["stock"]["wood"], "stone", s["stock"]["stone"], "pending stone", s["pending"]["stone"])
    print("wood changes", [c for c in run.changes("wood") if c[0] > 150])
    tr = tracks(run, kinds={3})[1]
    print("stops", [p for p in stops(tr, 60) if p[0] > 4000])
    print("track after 6000", [p for p in tr if p[0] > 6000][:40])
