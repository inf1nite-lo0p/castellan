"""Record a game for the goods-at-each-stage study (econ9 step 4): every EVERY ticks a snapshot with
`detail` (each workplace's held goods, waiting output) and `workers` (every unit's kind, target,
hand, task step, workplace), plus `buildings` (to map workplace -> record id) now and then.

    python3 -m mech.v4_stage_rec PID lab NAME [UNTIL]          # the lab town (units_game's chain + 2nd tether)
    python3 -m mech.v4_stage_rec PID econ8 N [UNTIL] [SKIP]    # N recorded econ8 games (replayed as plans)

Writes SCRATCH/v4_<name>.pkl.gz: {"seed", "steps", "snaps": [...]}.
"""
import gzip
import json
import os
import pickle
import subprocess
import sys
import time

from mech.lab import Lab
from mech import units_game

SCRATCH = os.environ.get("V4_SCRATCH", "/tmp/claude-1000/s/882669978045/scratchpad")
EVERY = 8


def record(lab, steps, seed, until, name, every=EVERY):
    snaps = [(t, "snapshot detail workers" + (" buildings" if t % 400 == 0 else "")) for t in range(every, until + 1, every)]
    t0 = time.time()
    lab.game(steps + snaps, until=until, every=None, seed=seed, wait=True)
    res = []
    i = 0
    while True:
        r = lab.a(f"results {i} 300")["results"]
        if not r:
            break
        res += r
        i += len(r)
        if len(r) < 300:
            break
    planned = [r for r in res if not r["cmd"].startswith("snapshot")]
    snaps = [{"tick": r["tick"], **r["reply"]} for r in res if r["cmd"].startswith("snapshot") and r["ok"]]
    out = {"seed": seed, "steps": steps, "planned": planned, "snaps": snaps}
    with gzip.open(f"{SCRATCH}/v4_{name}.pkl.gz", "wb") as f:
        pickle.dump(out, f)
    print(f"{name}: {len(snaps)} snaps, {len(planned)} planned ({sum(not r['ok'] for r in planned)} failed), {time.time() - t0:.0f}s", flush=True)
    return out


def lab_steps():
    st = units_game.steps("chain")
    # a second tether and quarry so two oxen share piles
    st += [(800, "build 56 171 339"), (830, "build 55 185 345")]
    return st


def econ8_games(n, skip=0):
    d = os.environ.get("SHC_DATA", "/home/inf1nite-lo0p/inf1nite-lo0p/shc")
    tail = subprocess.run(["tail", "-n", str((n + skip) * 12), f"{d}/runs/train/econ8/games.jsonl"], capture_output=True, text=True).stdout.splitlines()
    rows = [json.loads(l) for l in tail]
    rows = [r for r in rows if not r.get("branch")]
    step = max(1, len(rows) // (n + skip))
    return rows[::step][skip:skip + n]


def main():
    lab = Lab(int(sys.argv[1]))
    what = sys.argv[2]
    if what == "lab":
        name, until = sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 12000
        record(lab, lab_steps(), 1181, until, name)
    else:
        from shctrain import genome as G
        n = int(sys.argv[3])
        until = int(sys.argv[4]) if len(sys.argv) > 4 else 12000
        skip = int(sys.argv[5]) if len(sys.argv) > 5 else 0
        for r in econ8_games(n, skip):
            steps = [(t, G.command(s)) for t, s in r["genome"]["timed"] if t <= until]
            record(lab, steps, r["seed"], until, f"e8_{r['id']}")


if __name__ == "__main__":
    main()
