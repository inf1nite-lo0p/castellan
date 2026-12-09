"""Quarry output vs number of ox tethers (and seeds): quarry at QX,QY, N tethers from a fixed list;
stone every 10 ticks to UNTIL; prints the delivery bursts (tick, amount) and steady-state period.

    python3 -m mech.raw_materials_quarry_tethers QX QY N [--until U] [--seed S]
"""
import json
import os
import sys
from mech.raw_materials_common import Lab, PID, SCRATCH, game, zero_pending
from mech.raw_materials_quarry_explore import bursts

TETHERS = [(180, 335), (179, 333), (180, 340), (185, 330), (185, 345)]

if __name__ == "__main__":
    qx, qy, n = map(int, sys.argv[1:4])
    until = int(sys.argv[sys.argv.index("--until") + 1]) if "--until" in sys.argv else 11000
    seed = int(sys.argv[sys.argv.index("--seed") + 1]) if "--seed" in sys.argv else None
    tl = [t for t in TETHERS if (t[0] - qx) ** 2 + (t[1] - qy) ** 2 > 4][:n]
    steps = zero_pending(wood=40 + 5 * n) + [(150, f"build 56 {qx} {qy}")]
    steps += [(160 + 2 * i, f"build 55 {x} {y}") for i, (x, y) in enumerate(tl)]
    lab = Lab(PID)
    run = game(lab, steps, until=until, every=10, seed=seed, speed=3000)
    b = bursts(run, "stone", gap=30)
    starts = [x[0] for x in b]
    out = {"quarry": [qx, qy], "tethers": tl, "seed": seed, "until": until, "bursts": b, "failed": run.failed}
    json.dump(out, open(os.path.join(SCRATCH, f"q_{qx}_{qy}_{n}_{seed}.json"), "w"))
    print(qx, qy, "tethers", n, "seed", seed, "failed", run.failed)
    print("   bursts", [(s, a) for s, _, a in b])
    print("   gaps", [y - x for x, y in zip(starts, starts[1:])], "total", sum(a for *_, a in b))
