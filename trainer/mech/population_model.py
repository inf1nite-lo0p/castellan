"""The population model (rules found by population_arrivals3 / population_departures) and its
check against held-out games. Run: python3 mech/population_model.py

Rules (per player, per tick):
  popularity P (x100, block+0x990): at every tick t with t % 200 == 0 and people > 0:
      P = clamp(P + 25 * total_factor(t), 0, 10000)      (total in points per month)
  band b = P // 500 (0..20)
  growth counter C += RATE[b] each tick; RATE = -4,-3,-2.5,-2,-1.5,-1.5,-1,-1,-.5,-.5 (b 0..9),
      +5,+6,+7,+8,+10,+12,+14,+16,+18,+20,+20 (b 10..20)
  C >= 1000 and room -> one peasant arrives, C = 0; no room -> C stays at 1000
  C <= -1000 and people > 4 -> one person leaves (removed 33 ticks later), C = 0
  people never fall below 4 by leaving.
"""
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

RATE = [-4, -3, -2.5, -2, -1.5, -1.5, -1, -1, -.5, -.5, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 20]


DEPART_DELAY = 33
MIN_PEOPLE = 4


def simulate(run, until, room_of=None, start_people=0):
    """Predict people per tick from the run's per-tick factor totals and housing.
    room_of(tick, people, snap) -> True if a newcomer has room (default: people < min(housing, 24 + 0))."""
    snaps = {s["tick"]: s for s in run.snaps}
    P, C, n = 10000, 0.0, start_people
    pred = {}
    leaving = []
    for t in range(1, until + 1):
        while leaving and leaving[0] <= t:
            leaving.pop(0)
            n -= 1
        s = snaps.get(t)
        if t % 200 == 0 and s and s["state"]["people"] > 0:
            P = max(0, min(10000, P + 25 * s["popularity"]["total"]))
        C += RATE[P // 500]
        if C >= 1000:
            housing = (s or snaps.get(t - 1) or {"state": {"housing": 10}})["state"]["housing"]
            room = room_of(t, n, s) if room_of else n < min(housing, 24)
            if room:
                n += 1
                C = 0
            else:
                C = 1000
        elif C <= -1000:
            if n - len(leaving) > MIN_PEOPLE:
                leaving.append(t + DEPART_DELAY)
                C = 0
            else:
                C = -1000
        pred[t] = (n, P)
    return pred


def compare(run, until, **kw):
    pred = simulate(run, until, **kw)
    actual = {s["tick"]: s["state"]["people"] for s in run.snaps}
    act_ch = [(t, v) for t, v, d in run.changes("people")]
    pch, prev = [], None
    for t in sorted(pred):
        if prev is not None and pred[t][0] != prev:
            pch.append((t, pred[t][0]))
        prev = pred[t][0]
    return act_ch, pch


if __name__ == "__main__":
    lab = Lab(PID)
    hov = [(300 + i, f"build 54 {209 + 4 * i} 325") for i in range(4)]
    games = {
        "4 hovels, tax 11 from tick 5": hov + [(5, "tax 11")],
        "keep only, tax 7, granary": [(5, "tax 7"), (300, "build 80 194 346")],
        "4 hovels+granary, tax 9 until 2401 then tax 1 (bribe)": hov + [(5, "tax 9"), (299, "build 80 194 346"), (2401, "tax 1")],
        # held out (not used to fit the departure constants):
        "2 hovels, tax 10 to 2601, then tax 2 + granary": hov[:2] + [(5, "tax 10"), (2601, "tax 2"), (2602, "build 80 194 346")],
        "4 hovels, tax 6 (slow fall) to 5000": hov + [(5, "tax 6")],
    }
    for name, st in games.items():
        run = rgame(lab, st, until=int(sys.argv[1]) if len(sys.argv) > 1 else 6000, every=1)
        a, p = compare(run, run.snaps[-1]["tick"])
        sa, sp = set(a), set(p)
        # match events within +-2 ticks
        hit = sum(1 for e in a if any(abs(e[0] - q[0]) <= 2 and e[1] == q[1] for q in p))
        print(name, "failed", run.failed)
        print("  actual   ", a)
        print("  predicted", p)
        print("  events", len(a), "predicted", len(p), "matched(+-2 ticks)", hit, flush=True)
