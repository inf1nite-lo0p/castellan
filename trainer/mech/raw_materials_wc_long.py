"""Woodcutter long run: hut at X Y, wood and units every 40 ticks, to UNTIL ticks.
Prints each delivery (bursts of wood increase) and the woodcutter's stops.

    python3 -m mech.raw_materials_wc_long X Y UNTIL [extra steps...]
"""
import sys
from mech.raw_materials_common import Lab, PID, game, zero_pending, tracks


def deliveries(run, t0=150):
    """Group wood increases into bursts: [(first tick, last tick, amount)]."""
    out = []
    for t, v, d in run.changes("wood"):
        if t <= t0 or d <= 0:
            continue
        if out and t - out[-1][1] <= 90:
            out[-1] = (out[-1][0], t, out[-1][2] + d)
        else:
            out.append((t, t, d))
    return out


def stops(tr, hold=40):
    """Positions held at least `hold` ticks: [(from, to, x, y)]."""
    out = []
    for i, p in enumerate(tr[:-1]):
        if tr[i + 1][0] - p[0] >= hold:
            out.append((p[0], tr[i + 1][0], p[2], p[3]))
    return out


if __name__ == "__main__":
    x, y, until = (int(a) for a in sys.argv[1:4])
    extra = [(int(s.split(":")[0]), s.split(":")[1]) for s in sys.argv[4:]]
    lab = Lab(PID)
    run = game(lab, zero_pending() + [(150, f"build 51 {x} {y}")] + extra, until=until, every=40,
               units_every=40, name=f"wc_long_{x}_{y}")
    print("elapsed", run.elapsed, run.failed)
    print("deliveries", deliveries(run))
    for uid, tr in tracks(run, kinds={3}).items():
        print(uid, stops(tr))
