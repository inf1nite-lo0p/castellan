"""Quarry + ox tether exploration: quarry at QX,QY, tethers at given sites; stone every 20 ticks,
units every 50. Prints unit kinds that appear, stone deliveries, and tracks of non-peasant units.

    python3 -m mech.raw_materials_quarry_explore QX,QY [TX,TY ...] [--until N]
"""
import sys
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks
from mech.raw_materials_wc_long import stops


def bursts(run, good, t0=150, gap=90):
    out = []
    for t, v, d in run.changes(good):
        if t <= t0 or d <= 0:
            continue
        if out and t - out[-1][1] <= gap:
            out[-1] = (out[-1][0], t, out[-1][2] + d)
        else:
            out.append((t, t, d))
    return out


if __name__ == "__main__":
    until = int(sys.argv[sys.argv.index("--until") + 1]) if "--until" in sys.argv else 10000
    sites = [tuple(map(int, a.split(","))) for a in sys.argv[1:] if "," in a]
    (qx, qy), tethers = sites[0], sites[1:]
    steps = zero_pending(wood=100) + [(150, f"build 56 {qx} {qy}")]
    steps += [(160 + 10 * i, f"build 55 {x} {y}") for i, (x, y) in enumerate(tethers)]
    lab = Lab(PID)
    run = game(lab, steps, until=until, every=20, units_every=int(sys.argv[sys.argv.index("--ue") + 1]) if "--ue" in sys.argv else 50, name=f"quarry_{qx}_{qy}_{len(tethers)}")
    print("elapsed", run.elapsed, run.failed)
    print("buildings", [b for b in run.snaps[-1].get("buildings", []) if b[1] == 1] if run.snaps[-1].get("buildings") else "")
    print("stone", bursts(run, "stone"))
    print("wood", run.changes("wood")[-5:])
    for uid, tr in tracks(run).items():
        if any(p[1] not in (1,) for p in tr) and uid not in (3, 4):
            print(uid, "kinds", sorted({p[1] for p in tr}), "start", tr[0], "stops", stops(tr, 30)[:40])
