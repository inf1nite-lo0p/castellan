"""Religion: one chapel (95) / church (96) / cathedral (97) placed at tick 400 next to a town of
4 hovels (24 idle + the priest). Religion factor over time, coverage field (block+0x2B70, percent),
priest units. Optional argv: extra hovels+woodcutters for more people.
Run: python3 mech/population_religion.py"""
import sys, json
from collections import Counter
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

B = block(1)


def town(n_hovels=4, n_wood=0):
    st = [(299, "build 80 194 346")] + [(300 + i, f"build 54 {209 + 4 * i} 325") for i in range(n_hovels)]
    spots = [(x, y) for y in (339, 343) for x in range(209, 245, 4)]
    st += [(320 + i, f"build 51 {x} {y}") for i, (x, y) in enumerate(spots[:n_wood])]
    return st


if __name__ == "__main__":
    lab = Lab(PID)
    res = {}
    for typ, name in ((None, "none"), (95, "chapel"), (96, "church"), (97, "cathedral")):
        st = town() + ([(400, f"build {typ} 217 347")] if typ else [])
        run = lab.game(st, until=6000, every=50, units_every=500)
        cov = lab.a(f"peek i32 {B + 0x2B70} {B + 0x2BBC} {B + 0x2BC0} {B + 0x2B6C}")["values"]
        rel = [(s["tick"], s["popularity"]["religion"]) for s in run.snaps]
        chg = [(t, v) for (t, v), (t0, v0) in zip(rel[1:], rel) if v != v0]
        kinds = Counter(u[2] for u in run.at(6000)["units"] if u[1] == 1)
        gold = run.at(6000)["state"]["gold"]
        res[name] = dict(religion_changes=chg, coverage_fields=cov, units=dict(kinds), people=run.at(6000)["state"]["people"],
                         failed=[f["error"] for f in run.failed])
        print(name, res[name], "gold", gold, flush=True)
    json.dump(res, open("/tmp/claude-1000/s/882669978045/scratchpad/religion.json", "w"))
