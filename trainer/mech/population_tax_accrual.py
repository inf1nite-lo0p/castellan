"""How the monthly tax is computed from people over the month: per-tick people and the payment
at ticks 1600 and 2400, for several levels and growth patterns. Compares hypotheses.
Run: python3 mech/population_tax_accrual.py"""
import sys, json, math
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

RATE = {0: -1.0, 1: -0.8, 2: -0.6, 3: 0, 4: 0.6, 5: 0.8, 6: 1.0, 7: 1.2, 8: 1.4, 9: 1.6, 10: 1.8, 11: 2.0}


def tg(s):
    return s["state"]["stock"]["gold"] + s["state"]["pending"]["gold"]


if __name__ == "__main__":
    lab = Lab(PID)
    cases = []
    for level in (1, 4, 7, 9, 11):
        for b in (1050, 1450):
            st = [(801, f"tax {level}")] + [(b + i, f"build 54 {209 + 4 * i} 325") for i in range(2)]
            run = lab.game(st, until=2410, every=1)
            ppl = {s["tick"]: s["state"]["people"] for s in run.snaps}
            for m in (1600, 2400):
                pay = tg(run.at(m)) - tg(run.at(m - 1))
                months = range(m - 799, m + 1)
                mean = sum(ppl[t] for t in months) / 800
                q = [ppl[m - 800 + k * 200] for k in range(1, 5)]
                cases.append(dict(level=level, b=b, m=m, pay=pay, mean=mean, at=ppl[m], quarters=q,
                                  months_people=sorted(set(ppl[t] for t in months))))
                print(level, b, m, "pay", pay, "mean", round(mean, 3), "rate*mean", round(RATE[level] * mean, 2), "at", ppl[m], "q", q, flush=True)
    json.dump(cases, open("/tmp/claude-1000/s/882669978045/scratchpad/tax_accrual.json", "w"))
