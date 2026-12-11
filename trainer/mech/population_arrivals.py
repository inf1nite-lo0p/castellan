"""SUPERSEDED by population_arrivals3.py (this pop_track is the 200-tick-lagged copy, block+0xCE4).
Arrivals: exact ticks at which people go up, with the real popularity at each tick reconstructed
from the 200-tick popularity rule (see population.md). Housing: 4 hovels (42 places); no food
(-8) and a chosen tax (argv[1], default none) set the popularity slope.
Run: python3 mech/population_arrivals.py [TAX] [UNTIL]"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa


def pop_track(run, until, start=10000):
    """Real popularity (x100) per tick from snapshots taken every tick (factor total, people)."""
    tot = {s["tick"]: (s["popularity"]["total"], s["state"]["people"]) for s in run.snaps}
    pop, nxt, out = start, start, {}
    for t in range(1, until + 1):
        if t % 200 == 0:
            pop = nxt
            tt, pp = tot.get(t, (0, 0))
            nxt = max(0, min(10000, pop + 25 * tt))
        out[t] = pop
    return out


if __name__ == "__main__":
    lab = Lab(PID)
    tax = sys.argv[1] if len(sys.argv) > 1 else None
    until = int(sys.argv[2]) if len(sys.argv) > 2 else 2000
    st = [(300 + i, f"build 54 {209 + 4 * i} 325") for i in range(4)]
    if tax is not None:
        st.append((5, f"tax {tax}"))
    run = lab.game(st, until=until, every=1)
    print(run.failed)
    pt = pop_track(run, until)
    ch = run.changes("people")
    prev = 0
    rows = []
    for t, v, d in ch:
        rows.append((t, v, d, t - prev, pt[t]))
        prev = t
    for r in rows:
        print(r)
    json.dump(rows, open(f"/tmp/claude-1000/s/882669978045/scratchpad/arr_{tax}.json", "w"))
