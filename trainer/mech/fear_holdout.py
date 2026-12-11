"""Held-out check of the fear-level rule with other decoration types, other counts and a delete:
fear = clamp(trunc((good - bad) / (people // 16 + 1)), -5, 5), recomputed on ticks t % 200 == 0
(people sampled then) and at once when a good/bad thing is placed or deleted.
Town of fear_map.py (people 4 -> 58).
  H1: good = 3 gardens (160, 166, 169) + maypole + 4 shrines (318) + 2 dancing bears (324) + 3 statues
      = 13; bad = cesspit, dungeon, stocks, burning stake = 4 -> net +9
  H2: good = 2 maypoles; bad = 9 (cesspits, dungeons, stretching racks, chopping blocks, dunking
      stools, gallows) -> net -7; at tick 5010 one dungeon is deleted (net -6).
Run: python3 mech/fear_holdout.py; writes mech/data/fear_holdout.json."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa
from mech.fear_map import town, rows_of  # noqa


def pred(n, p):
    q = p // 16 + 1
    v = abs(n) // q
    return max(-5, min(5, v if n >= 0 else -v))


H1 = [160, 166, 169, 175, 318, 318, 318, 318, 324, 324, 313, 313, 313, 301, 307, 177, 305]
H2 = [175, 175, 301, 302, 307, 307, 308, 310, 311, 176, 176]

if __name__ == "__main__":
    lab = Lab(PID)
    lay = layout(lab)
    out = {}
    for name, types in (("H1", H1), ("H2", H2)):
        st = town(lay) + [(300, f"build {t} {x} {y}") for t, (x, y) in zip(types, lay["deco"])]
        delete_at = None
        if name == "H2":
            pre = rgame(lab, st, until=400, snapshots=[400])
            dspot = lay["deco"][types.index(307)]
            bid = next(b[0] for b in pre.at(400)["buildings"] if b[1] == 1 and (b[3], b[4]) == tuple(dspot))
            delete_at = 5010
            st.append((delete_at, f"delete {bid}"))
        run = rgame(lab, st, until=8000, every=10)
        rows = rows_of(run)
        bt = {r[0]: r for r in rows}
        n = mis = 0
        last_event = 300
        for t, pp, g, b, f, ws, sp in rows:
            if t < 310:
                continue
            u = t // 200 * 200
            if delete_at and delete_at <= t < u + 200 and delete_at > u:
                u_people = bt[u][1]  # people of the last 200-step, counts of now
            u_people = bt[u][1]
            n += 1
            if pred(g - b, u_people) != f:
                mis += 1
                print("  miss", name, t, pp, u_people, g, b, f)
        levels = sorted({(r[4]) for r in rows if r[0] >= 310})
        out[name] = dict(snapshots=n, misses=mis, levels=levels, failed=[x.get("error") for x in run.failed],
                         around_delete=[r for r in rows if delete_at and delete_at - 20 <= r[0] <= delete_at + 30])
        print(name, out[name], flush=True)
    json.dump(out, open(os.path.join(HERE, "data", "fear_holdout.json"), "w"), indent=1)
