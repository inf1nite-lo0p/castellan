"""End-game cash-in: a town of 24 idle people at popularity 100 (4 hovels + granary, no tax) goes to
tax 11 + rations 0 at tick 2401. People and gold per month afterwards, checked against the model
(population_model.simulate). Run: python3 mech/population_cashin.py"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_model import compare  # noqa
from mech.population_tax_accrual import tg  # noqa
from mech.population_religion import town  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    T, U = 2401, 9600
    run = rgame(lab, town() + [(T, "tax 11"), (T, "rations 0")], until=U, every=1)
    a, p = compare(run, U)
    hit = sum(1 for e in a if any(abs(e[0] - q[0]) <= 2 and e[1] == q[1] for q in p))
    print("people events actual", [e for e in a if e[0] > T])
    print("predicted           ", [e for e in p if e[0] > T])
    print("matched", hit, "of", len(a), "predicted", len(p))
    rows = []
    for m in range(3200, U + 1, 800):
        s = run.at(m)
        rows.append((m, s["state"]["people"], tg(s) - tg(run.at(m - 1)), s["popularity"]["total"]))
    print("month tick, people, tax paid, total factor:", rows)
    json.dump(dict(actual=a, predicted=p, months=rows), open("/tmp/claude-1000/s/882669978045/scratchpad/cashin.json", "w"))
