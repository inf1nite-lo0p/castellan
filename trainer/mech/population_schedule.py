"""When and by how much popularity changes: baseline game (no food: -8, no tax: +1 => -7/month).
Polls the real popularity (block+0xCE4, x100) per tick in windows after several start ticks.
Run: python3 mech/population_schedule.py"""
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    T0 = [int(a) for a in sys.argv[1:]] or [100, 800, 1600]
    for T in T0:
        rows, run = window(lab, [], T, 300, names=("pop", "pop990", "people", "housing"))
        ts = sorted(rows)
        print("window", T, "ticks", ts[0], ts[-1], "n", len(ts))
        for n in ("pop", "pop990", "people"):
            print(" ", n, rows[ts[0]][n], steps_of(rows, n))
