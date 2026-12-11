"""Record chosen econ8 games (by id) for the phase-table check (econ9 step 4), with v4_stage_rec's
planned `snapshot detail workers` every 8 ticks at full speed.

    python3 -m mech.v4_phasecheck_rec PID UNTIL ID [ID...]     -> SCRATCH/v4_pc_<id>.pkl.gz
"""
import json
import os
import subprocess
import sys

from mech.lab import Lab
from mech.v4_stage_rec import record


def main():
    from shctrain import genome as G
    lab = Lab(int(sys.argv[1]))
    until = int(sys.argv[2])
    ids = set(int(a) for a in sys.argv[3:])
    d = os.environ.get("SHC_DATA", "/home/inf1nite-lo0p/inf1nite-lo0p/shc")
    tail = subprocess.run(["tail", "-n", "4000", f"{d}/runs/train/econ8/games.jsonl"], capture_output=True, text=True).stdout.splitlines()
    rows = {}
    for l in tail:
        r = json.loads(l)
        if r["id"] in ids:
            rows[r["id"]] = r
    for i in sorted(ids):
        r = rows[i]
        steps = [(t, G.command(s)) for t, s in r["genome"]["timed"] if t <= until]
        record(lab, steps, r["seed"], until, f"pc_{i}")


if __name__ == "__main__":
    main()
