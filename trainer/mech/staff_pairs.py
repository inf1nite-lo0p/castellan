"""Which of two open jobs gets the only ready peasant? At the first staffing check (tick 296) one
peasant stands at the campfire. Two workplaces are placed before it; the one with a worker at 298
is the one the game fills first. Each pair is played twice, placed in either order.

    python3 -m mech.staff_pairs PID same          two woodcutter's huts: far and near, older and newer
    python3 -m mech.staff_pairs PID kinds T T...  every pair of these types (round robin)
"""
import itertools
import sys
from mech.lab import Lab, Run

SITE = [(215, 348), (176, 300)]


def pair(lab, first, second):
    """first, second: (type, x, y), placed in this order. Returns [(kind, x, y, workers, missing)] of both at 298."""
    steps = [(50, "build 52 204 330"), (60, "market buy wood 50")] if False else [(50, "build 52 204 330")]
    steps += [(200, f"build {first[0]} {first[1]} {first[2]} near 30"), (230, f"build {second[0]} {second[1]} {second[2]} near 30")]
    steps += [(t, "snapshot detail campfire timeline") for t in (295, 298)]
    lab.game(steps, until=300, every=10_000, wait=True)
    run = Run(lab.a("results 0 10000000")["results"])
    bad = [r["cmd"] + ": " + str(r.get("error"))[:50] for r in run.failed]
    rows = {(r[0], r[5]): r[1] for r in run.at(298)["timeline"]["rows"]}          # (type, placed tick) -> kind
    det = [d[:5] for d in run.at(298)["detail"] if d[3] + d[4] > 0]
    return det, run.at(295)["campfire"]["ready"], bad, rows


def main():
    lab = Lab(int(sys.argv[1]))
    if sys.argv[2] == "same":
        far, near = (51, 128, 264), (51, 192, 318)
        for a, b, label in ((far, near, "far placed first, near second"), (near, far, "near placed first, far second")):
            det, ready, bad, _ = pair(lab, a, b)
            print(f"{label}: ready {ready}; [kind, x, y, workers, missing] {det} {bad}", flush=True)
        return
    types = [int(t) for t in sys.argv[3:]]
    wins = {t: 0 for t in types}
    for a, b in itertools.combinations(types, 2):
        got = []
        for first, second in ((a, b), (b, a)):
            det, ready, bad, rows = pair(lab, (first, *SITE[0]), (second, *SITE[1]))
            kind = {t: k for (t, _), k in rows.items()}
            taken = [t for t in (a, b) if any(d[0] == kind.get(t) and d[3] > 0 for d in det)]
            jobs = {t: sum(d[3] + d[4] for d in det if d[0] == kind.get(t)) for t in (a, b)}
            got.append((taken, jobs, ready, bad))
        w = [g[0] for g in got]
        if w[0] == w[1] and len(w[0]) == 1:
            wins[w[0][0]] += 1
        print(f"{a} v {b}: filled {w[0]} (first at site 1), {w[1]} (swapped); jobs {got[0][1]} ready {got[0][2]} {got[0][3] or ''}{got[1][3] or ''}", flush=True)
    print("pairs won:", sorted(wins.items(), key=lambda x: -x[1]))


if __name__ == "__main__":
    main()
