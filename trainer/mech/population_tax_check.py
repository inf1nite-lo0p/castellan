"""Held-out check of the tax rule: pay at month end (tick % 800 == 0) =
trunc(rate[level] * (people at the month's 4 ticks t % 200 == 0, ending with the pay tick) / 4).
Run: python3 mech/population_tax_check.py"""
import sys, math, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_tax_accrual import RATE, tg  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    ok = n = 0
    rows = []
    for level in (1, 2, 4, 5, 6, 8, 10, 11):
        for b in (950, 1150, 1350, 1560):
            st = [(801, f"tax {level}")] + [(b + i, f"build 54 {209 + 4 * i} 325") for i in range(3)]
            snaps = [t for t in range(1000, 3201, 200)] + [1599, 2399, 3199]
            run = lab.game(st, until=3200, snapshots=snaps)
            for m in (1600, 2400, 3200):
                pay = tg(run.at(m)) - tg(run.at(m - 1))
                q = [run.at(m - 600 + 200 * k)["state"]["people"] for k in range(4)]
                pred = math.trunc(RATE[level] * sum(q) / 4 + 1e-9)
                n += 1
                ok += pred == pay
                rows.append((level, b, m, q, pay, pred))
                print(level, b, m, q, "pay", pay, "pred", pred, "OK" if pred == pay else "MISS", flush=True)
    print("matched", ok, "of", n)
    json.dump(rows, open("/tmp/claude-1000/s/882669978045/scratchpad/tax_check.json", "w"))
