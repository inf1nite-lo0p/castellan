"""Woodcutter cycle phases to the tick: hut at (266,266), per-tick windows around arrival at the
tree, the chops, the hut stay, and the stockpile unload (positions + wood stock every tick)."""
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks

W = [(2050, 2230), (2700, 2820), (2980, 3100), (3290, 3340), (4690, 4790), (6220, 6400)]

if __name__ == "__main__":
    lab = Lab(PID)
    run = game(lab, zero_pending() + [(150, "build 51 266 266")], until=6500, every=None, windows=W,
               name="wc_detail")
    print("elapsed", run.elapsed)
    print("wood", [c for c in run.changes("wood") if c[0] > 150])
    tr = tracks(run, kinds={3})[1]
    for a, b in W:
        print((a, b), [p for p in tr if a <= p[0] <= b])
