"""Families on vs off: 4 hovels + granary (+ 2 woodcutters), 6000 ticks. Units 63 (women) / 64
(children), people, housing, bread used, tax gold at tax 5 (set at 801).
(lab.game(families=True) only skips `families off`; a window where it was switched off keeps it
off, so the plan says `families on` at tick 1.) Run: python3 mech/population_families.py"""
import sys, json
from collections import Counter
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_religion import town  # noqa
from mech.population_tax_accrual import tg  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    out = {}
    for fam in (False, True):
        run = rgame(lab, town(4, 2) + [(801, "tax 5")] + ([(1, "families on")] if fam else []), until=6000, every=100, units_every=500, families=fam)
        rows = []
        for s in run.snaps:
            if "units" in s:
                k = Counter(u[2] for u in s["units"] if u[1] == 1)
                rows.append((s["tick"], s["state"]["people"], s["state"]["housing"], k.get(1, 0), k.get(63, 0), k.get(64, 0),
                             k.get(62, 0), s["state"]["stock"]["bread"], s["popularity"]["food"], s["popularity"]["total"]))
        pays = [(m, tg(run.at(m)) - tg(run.at(m - 100))) for m in range(1600, 6001, 800)]
        out[str(fam)] = dict(rows=rows, pays=pays)
        print("families", fam)
        print("  tick, people, housing, peasants(1), women(63), children(64), kind62, bread, food factor, total")
        for r in rows:
            print("  ", r)
        print("  tax paid per month (tax 5, +pending)", pays, flush=True)
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/families.json", "w"))
