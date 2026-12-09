"""Generic producer probe: build TYPE at X,Y (plus optional extra builds), track GOOD in the store every
10 ticks and units every 20; prints delivery bursts, gaps, unit kinds and worker stops.

    python3 -m mech.raw_materials_producer TYPE X Y GOOD [--until N] [--extra "build 55 180 335"]
"""
import sys
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks
from mech.raw_materials_quarry_explore import bursts
from mech.raw_materials_wc_long import stops

if __name__ == "__main__":
    ty, x, y = map(int, sys.argv[1:4])
    good = sys.argv[4]
    until = int(sys.argv[sys.argv.index("--until") + 1]) if "--until" in sys.argv else 9000
    extra = [sys.argv[i + 1] for i, a in enumerate(sys.argv) if a == "--extra"]
    steps = zero_pending(wood=120) + [(150, f"build {ty} {x} {y}")] + [(160 + 2 * i, e) for i, e in enumerate(extra)]
    lab = Lab(PID)
    run = game(lab, steps, until=until, every=10, units_every=20, speed=3000, name=f"prod_{ty}_{x}_{y}")
    b = bursts(run, good, gap=30)
    print("failed", run.failed)
    print(good, [(s, a) for s, _, a in b], "gaps", [q[0] - p[0] for p, q in zip(b, b[1:])])
    for uid, tr in tracks(run).items():
        if uid in (3, 4) or all(p[1] == 1 for p in tr):
            continue
        print(uid, "kinds", sorted({p[1] for p in tr}), "first", [p for p in tr if p[1] != 1][:1], "stops", stops(tr, 40)[:25])
