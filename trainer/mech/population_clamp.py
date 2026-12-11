"""Popularity limits and the exact update tick. (1) bribe +5 and food: does P stay at 100.00?
(2) per-tick window around tick 2000 in a falling game: on which tick does P change?
Run: python3 mech/population_clamp.py"""
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    run = lab.game([(5, "tax 1"), (300, "build 80 194 346")], until=2000, every=200)
    v = lab.a(peek_cmd(["pop", "pop990", "people"]))["values"]
    print("bribe+food: tick, 0xCE4, 0x990, people =", v, "totals", sorted(set(s["popularity"]["total"] for s in run.snaps)))
    for T in (1960, 1970, 1975):
        rows, run = window(lab, [], T, 30, names=("pop", "pop990"))
        print("window from", T, sorted(rows.items())[:3], steps_of(rows, "pop990"), steps_of(rows, "pop"))
