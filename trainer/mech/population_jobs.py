"""Idle cap and jobs: 8 hovels (74 places) + granary, J woodcutters (1 worker each). People stop
at J + 24? Also: how long after a woodcutter is placed does a worker (unit kind 3) exist.
Run: python3 mech/population_jobs.py"""
import sys, json
from collections import Counter
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    spots = [(x, y) for y in (339, 343) for x in range(209, 245, 4)]
    for J in (0, 4, 10):
        st = [(299, "build 80 194 346")] + [(300 + i, f"build 54 {209 + 4 * i} 325") for i in range(8)]
        st += [(400 + i, f"build 51 {x} {y}") for i, (x, y) in enumerate(spots[:J])]
        run = lab.game(st, until=4000, every=10, units_every=10)
        s = run.at(4000)
        kinds = Counter(u[2] for u in s["units"] if u[1] == 1)
        first3 = next((x["tick"] for x in run.snaps if any(u[1] == 1 and u[2] == 3 for u in x.get("units", []))), None)
        print("J", J, "people", s["state"]["people"], "housing", s["state"]["housing"], "unit kinds", dict(kinds),
              "first woodcutter unit at", first3, "people changes tail", run.changes("people")[-3:],
              [f["error"] for f in run.failed], flush=True)
