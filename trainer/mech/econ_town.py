"""Checks of the agent's economy tables in one town: eating at each ration level, ale (an inn fed
from the market), market prices before and after trading, taxes at every level, popularity history.

Town: a granary (the start's 200 bread go into it), 2 hovels (housing 26), a marketplace, an inn.
  * rations: 1 (months 2-4), 2 (5-7), 3 (8-10), 4 (11-13), 0 (14-15), set on the tick after a
    month starts;
  * ale: 4 lots (20 ale) bought at tick 400, the inn placed at 300;
  * trades: wood, iron, bread bought and sold in lots from tick 500 to 700; prices snapshot at 450
    and 800;
  * taxes (second game, `tax`): level L in month k for L in TAX_ORDER, set on the tick after the
    pay tick, so each month's payment is one level's.
Snapshots `economy prices taxes campfire` on every month's tick + 1.

    python3 mech/econ_town.py PID food|tax OUT.json
"""
import json
import sys

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.econ_lib import game  # noqa: E402

BASE = [(50, "build 80 194 346"), (60, "build 54 212 300"), (70, "build 54 217 300"), (100, "build 77 212 334")]
RATIONS = [(1, 2, 4), (2, 5, 7), (3, 8, 10), (4, 11, 13), (0, 14, 15)]
TAX_ORDER = [4, 0, 5, 0, 6, 1, 7, 1, 8, 2, 9, 2, 10, 3, 11, 3]


def food_steps():
    st = BASE + [(300, "build 92 230 300"), (400, "market buy ale 4")]
    for r, a, _ in RATIONS:
        st.append((a * 800 + 1, f"rations {r}"))
    st += [(500 + 10 * i, c) for i, c in enumerate(
        ["market buy wood 5", "market sell wood 3", "market buy iron 2", "market sell iron 1",
         "market sell bread 2", "market buy bread 1", "market buy wood 10", "market sell wood 10"])]
    return st


def tax_steps():
    st = list(BASE)
    for k, lv in enumerate(TAX_ORDER):
        st.append(((k + 1) * 800 + 1, f"tax {lv}"))
    return st


if __name__ == "__main__":
    pid, what, out = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    if what == "food":
        until = 16 * 800 + 1
        snaps = {800 * k + 1: "economy campfire" for k in range(1, 17)}
        snaps[450] = "prices"
        snaps[800] = "prices taxes"
        res = game(pid, food_steps(), until=until, snaps=snaps)
    else:
        until = (len(TAX_ORDER) + 2) * 800 + 1
        snaps = {800 * k + 1: "economy" for k in range(1, len(TAX_ORDER) + 3)}
        snaps[2] = "taxes"
        res = game(pid, tax_steps(), until=until, snaps=snaps)
    json.dump(res.results, open(out, "w"))
    print("secs", round(res.secs, 1), "failed", [r for r in res.results if not r["ok"]][:5])
