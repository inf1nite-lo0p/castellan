"""Do the three peasant counts say what a staffing check will do? Recorded games are played again
as plans; one tick before each check (tick % 200 == 95) the campfire's `ready` count and the open
jobs of awake buildings are read, and three ticks later how many jobs got a worker. The check
should fill min(ready, open jobs), where a job a check left open although peasants stayed ready
(a workplace no peasant can walk to) no longer counts as open.

    python3 -m mech.staff_check PID RUN_DIR [GAMES=20]
"""
import collections
import json
import subprocess
import sys

from mech.lab import Lab, Run
from shctrain import genome as G


def games(run_dir, n):
    tail = subprocess.run(["tail", "-n", str(n * 12), f"{run_dir}/games.jsonl"], capture_output=True, text=True).stdout.splitlines()
    rows = [json.loads(l) for l in tail]
    rows = [r for r in rows if not r.get("branch")]
    step = max(1, len(rows) // n)
    return rows[::step][:n]


def main():
    lab, run_dir, n = Lab(int(sys.argv[1])), sys.argv[2], int(sys.argv[3]) if len(sys.argv) > 3 else 20
    off = collections.Counter()
    checks = exact = near = 0
    worst = []
    for r in games(run_dir, n):
        steps = [(t, G.command(s)) for t, s in r["genome"]["timed"]]
        steps += [(t, "snapshot detail campfire") for c in range(296, 24000, 200) for t in (c - 1, c + 2)]
        lab.game(steps, until=24000, every=100_000, seed=r["seed"], wait=True)
        run = Run(lab.a("results 0 10000000")["results"])
        at = {s["tick"]: s for s in run.snaps}
        g_checks = g_exact = 0
        stuck = {}                     # building -> its jobs a check left open though peasants stayed ready
        for c in range(296, 24000, 200):
            a, b = at.get(c - 1), at.get(c + 2)
            if not a or not b:
                continue
            before = {(d[0], d[1], d[2]): d for d in a["detail"]}
            opened = sum(max(0, d[4] - stuck.get((d[0], d[1], d[2]), 0)) for d in a["detail"] if not d[7])
            left = b["campfire"]["ready"] > 0
            stuck = {(d[0], d[1], d[2]): d[4] for d in b["detail"] if left and d[4] and not d[7] and (d[0], d[1], d[2]) in before}
            filled = sum(max(0, d[3] - before[(d[0], d[1], d[2])][3]) for d in b["detail"] if (d[0], d[1], d[2]) in before)
            ready = a["campfire"]["ready"]
            if opened == 0:
                continue
            want = min(ready, opened)
            g_checks += 1
            g_exact += filled == want
            near += abs(filled - want) <= 1
            off[filled - want] += 1
            if abs(filled - want) > 1:
                worst.append((r["id"], c, "ready", ready, "open", opened, "filled", filled, "coming", a["campfire"]["coming"], "taken", a["campfire"]["taken"]))
        checks += g_checks
        exact += g_exact
        print(f"game {r['id']}: people at the end {r['score'][-1] if isinstance(r.get('score'), list) else '?'}, checks with open jobs {g_checks}, exact {g_exact}, refused steps {len(run.failed)}", flush=True)
    print(f"{checks} checks with open jobs: filled = min(ready, open) exactly in {exact} ({100 * exact / max(1, checks):.1f}%), within one in {near} ({100 * near / max(1, checks):.1f}%)")
    print("filled minus expected:", sorted(off.items()))
    for w in worst[:12]:
        print(" ", *w)


if __name__ == "__main__":
    main()
