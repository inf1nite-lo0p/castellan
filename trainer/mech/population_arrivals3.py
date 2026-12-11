"""Arrival interval as a function of popularity. Popularity is driven from 100 to a target P with
no food and stepwise taxes (each 200-tick step moves it by total/4 points), then held (tax none +
granary: +0.25 per step) while 3 hovels are built, and the arrivals are timed per tick.
Every arrival interval is reported with the popularity over it (popularity is reconstructed exactly
from the per-tick factor snapshots). Run: python3 mech/population_arrivals3.py P [P ...]"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

DEC = {3: 7, 4: 10, 5: 12, 6: 14, 7: 16, 8: 20, 9: 24, 10: 28, 11: 32}  # -(tax factor + no food) per month


def pop_track(run, until, start=10000):
    """Real popularity x100 per tick (0x990): at every tick t%200==0, P += 25 * total(t), people>0."""
    tot = {s["tick"]: (s["popularity"]["total"], s["state"]["people"]) for s in run.snaps}
    p, out = start, {}
    for t in range(0, until + 1):
        if t % 200 == 0 and t in tot and tot[t][1] > 0:
            p = max(0, min(10000, p + 25 * tot[t][0]))
        out[t] = p
    return out


def drive(P):
    """Plan taxes so popularity reaches about P*100; returns (steps, hold tick)."""
    p, t, st = 10000, 200, []
    while True:
        need = p - P * 100
        opts = [k for k, d in DEC.items() if 25 * d <= need]
        if not opts:
            break
        k = max(opts, key=lambda k: DEC[k])
        st.append((t - 199, f"tax {k}"))
        p -= 25 * DEC[k]
        t += 200
    return st, t - 199


def held(lab, P, dur=1600, hovels=3):
    st, T = drive(P)
    st += [(T, "tax 3"), (T + 1, "build 80 194 346")] + [(T + 2 + i, f"build 54 {209 + 4 * i} 325") for i in range(hovels)]
    st = [s for s in st if s[0] >= 1] if st else st
    run = lab.game(st, until=T + dur, every=1)
    pt = pop_track(run, T + dur)
    ch = run.changes("people")
    rows, prev = [], None
    for t, v, d in ch:
        if prev is not None:
            ps = sorted(set(pt[u] for u in range(prev, t + 1)))
            rows.append((prev, t, v, d, t - prev, ps))
        prev = t
    return run, rows, T


if __name__ == "__main__":
    lab = Lab(PID)
    out = {}
    for P in [int(a) for a in sys.argv[1:]]:
        run, rows, T = held(lab, P)
        print("P", P, "T", T, run.failed, flush=True)
        for r in rows:
            if r[0] >= T:
                print("  ", r, flush=True)
        out[P] = {"T": T, "rows": rows}
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/arr3_%s.json" % "_".join(sys.argv[1:]), "w"))
