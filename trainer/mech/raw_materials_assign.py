"""When does a new building get its worker? Huts built at different ticks (and more huts than free
peasants): per worker the tick its unit turns from peasant (kind 1) into a worker kind; units every 5.

    python3 -m mech.raw_materials_assign MODE      # MODE: times | many
"""
import sys
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks

SITES = [(200, 315), (210, 315), (190, 315), (215, 330), (185, 330), (190, 340), (210, 340), (220, 320),
         (180, 320), (220, 340), (195, 305), (205, 305)]

if __name__ == "__main__":
    mode = sys.argv[1]
    if mode == "times":
        builds = [(t, SITES[i]) for i, t in enumerate([150, 260, 333, 420, 610, 777])]
        until = 1300
    else:
        builds = [(150 + i, s) for i, s in enumerate(SITES)]
        until = 3000
    steps = zero_pending(wood=60) + [(t, f"build 51 {x} {y}") for t, (x, y) in builds]
    lab = Lab(PID)
    run = game(lab, steps, until=until, every=50, units_every=5)
    print("failed", run.failed)
    print("people", [(s["tick"], s["state"]["people"]) for s in run.snaps if s["tick"] % 250 == 0])
    for uid, tr in tracks(run, owner=1).items():
        ch = [p for i, p in enumerate(tr) if i and p[1] != tr[i - 1][1]]
        if ch:
            print(uid, "first seen", tr[0], "kind changes", ch)
    print("built", builds)
