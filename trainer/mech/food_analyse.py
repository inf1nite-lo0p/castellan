"""food_analyse: turn the raw experiment files (SCR/*.json from food_farms/food_eat/food_process)
into rules with constants; prints them and returns dicts used to write atlas/mechanics/food.json.
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.food_common import SCR

SIZE = {70: 9, 71: 9, 72: 11, 73: 10}
DROP_STOCKPILE = (209, 327)   # the stockpile tile the farmers walk to (seen in food_track)


def trips(dl, gap=60):
    """Merge store increases <= gap ticks apart into one delivery (a load is unloaded 1 per ~5 ticks)."""
    out = []
    for t, n in dl:
        if out and t - out[-1][2] <= gap:
            out[-1][1] += n
            out[-1][2] = t
        else:
            out.append([t, n, t])
    return [(a, n) for a, n, _ in out]


def cheb(a, b):
    return max(abs(a[0] - b[0]), abs(a[1] - b[1]))


def fit(xs, ys):
    n = len(xs)
    mx, my = sum(xs) / n, sum(ys) / n
    sxx = sum((x - mx) ** 2 for x in xs)
    b = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sxx if sxx else 0
    return my - b * mx, b


def farm_rows(D):
    rows = []
    for k, v in D.items():
        if v["failed"]:
            continue
        T = v["type"]
        c = (v["farm"][0] + SIZE[T] // 2, v["farm"][1] + SIZE[T] // 2)
        store = v["store"]
        st = (store[0] + 1, store[1] + 1) if store else DROP_STOCKPILE   # granary 4x4: about its middle
        tr = trips(v["deliveries"])
        iv = [b[0] - a[0] for a, b in zip(tr, tr[1:])]
        rows.append(dict(label=k, type=T, D=cheb(c, st), trips=len(tr), goods=sum(n for _, n in tr),
                         per_trip=[n for _, n in tr], first=tr[0][0] - 606 if tr else None,
                         interval=sum(iv) / len(iv) if iv else None, intervals=iv, finished=v["finished"]))
    return rows



def eat_rows(E):
    """Per case: eaten per month (food drop of stock+pending), people, the food popularity factor."""
    out = {}
    for k, v in E.items():
        sn = v["snaps"]
        ev = []          # (tick, eaten, people, {food: eaten})
        for a, b in zip(sn, sn[1:]):
            d = sum(a[2].values()) - sum(b[2].values())
            if d:
                ev.append((b[0], d, b[1], {g: a[2][g] - b[2][g] for g in a[2] if a[2][g] != b[2][g]}))
        out[k] = dict(events=ev, people=[(s[0], s[1]) for s in sn][::40],
                      food_pop=[(s[0], s[4]["food"], s[4]["total"]) for s in sn][::40], finished=v["finished"])
    return out


def proc_events(P, k, goods=("wheat", "flour", "bread", "hops", "ale", "apples")):
    """[(tick, {good: change of stock+pending})] for one food_process case."""
    out, prev = [], None
    for row in P[k]["series"]:
        t, st, pe = row[:3]
        tot = {g: st[g] + pe[g] for g in goods}
        if prev:
            d = {g: tot[g] - prev[g] for g in goods if tot[g] != prev[g]}
            if d:
                out.append((t, d))
        prev = tot
    return out


def holdout(xs, ys, train):
    """Fit y = a + b x on the points whose index is in train, report errors on the others."""
    a, b = fit([xs[i] for i in train], [ys[i] for i in train])
    test = [i for i in range(len(xs)) if i not in train]
    errs = [ys[i] - (a + b * xs[i]) for i in test]
    return dict(a=round(a, 1), b=round(b, 2), test=[[xs[i], ys[i], round(a + b * xs[i])] for i in test],
                max_abs_err=round(max(abs(e) for e in errs), 1) if errs else None,
                max_rel_err=round(max(abs(e) / ys[i] for e, i in zip(errs, test)), 4) if errs else None)


def main():
    res = {}
    D = json.load(open(os.path.join(SCR, "farms.json")))
    rows = [r for r in farm_rows(D) if "@" not in r["label"]]
    # dairy: west line only (no buildings in the way)
    dr = sorted([r for r in rows if r["type"] == 73 and "_w" in r["label"] and r["interval"]], key=lambda r: r["D"])
    xs, ys = [r["D"] for r in dr], [r["interval"] for r in dr]
    res["dairy_cycle"] = holdout(xs, ys, [i for i, x in enumerate(xs) if x in (9, 29, 49)])
    res["dairy_first"] = holdout(xs, [r["first"] for r in dr], [i for i, x in enumerate(xs) if x in (9, 49)])
    orc = sorted([r for r in rows if r["type"] == 72 and "_w" in r["label"] and r["first"]], key=lambda r: r["D"])
    xs = [r["D"] for r in orc]
    res["orchard_first"] = holdout(xs, [r["first"] for r in orc], [i for i, x in enumerate(xs) if x in (9, 79)])
    res["orchard_table"] = [[r["D"], r["goods"], r["trips"], round(r["interval"]), r["first"]] for r in orc]
    for T, name in ((70, "wheat"), (71, "hops")):
        fr = sorted([r for r in rows if r["type"] == T and r["interval"]], key=lambda r: r["D"])
        xs, ys = [r["D"] for r in fr], [r["interval"] for r in fr]
        res[name + "_cycle"] = holdout(xs, ys, [i for i, r in enumerate(fr) if "_351" in r["label"]])
        res[name + "_cycle_all"] = dict(zip(("a", "b"), [round(v, 1) for v in fit(xs, ys)]))
        res[name + "_table"] = [[r["label"], r["D"], round(r["interval"]), r["first"], r["per_trip"][0]] for r in fr]
    P = json.load(open(os.path.join(SCR, "process.json")))
    mill = []
    for x in (218, 230, 242, 254):
        f = [t for t, d in proc_events(P, f"mill_x{x}") if d.get("flour", 0) > 0]
        mill.append([x - 213, round((f[-1] - f[2]) / (len(f) - 3) * 3), f[0] - 606])
    res["mill_table"] = mill   # [D, cycle of one miller (3 flour per cycle), first flour after placing]
    res["mill_cycle"] = holdout([m[0] for m in mill[1:]], [m[1] for m in mill[1:]], [0, 2])
    bak = []
    for x in (218, 230, 242, 254):
        fl = [t for t, d in proc_events(P, f"bakery_x{x}") if d.get("flour", 0) < 0]
        bak.append([x - 213, round((fl[-1] - fl[0]) / (len(fl) - 1))])
    res["bakery_table"] = bak
    res["bakery_cycle"] = holdout([b[0] for b in bak], [b[1] for b in bak], [0, 3])
    brew = []
    for x in (218, 230, 254):
        h = [t for t, d in proc_events(P, f"brewery40_x{x}") if d.get("hops", 0) < 0 and t > 700]
        brew.append([x - 213, round((h[-1] - h[1]) / (len(h) - 2))])
    res["brewery_table"] = brew
    res["brewery_cycle"] = holdout([b[0] for b in brew], [b[1] for b in brew], [0, 2])
    E = json.load(open(os.path.join(SCR, "eat.json")))
    eat = []
    for k, r in eat_rows(E).items():
        ev = [(t, d, p) for t, d, p, _ in r["events"] if d > 0 and t >= 2000]
        if len(ev) > 2:
            span = ev[-1][0] - ev[0][0]
            n = sum(d for _, d, _ in ev[1:])
            eat.append([k, ev[0][2], round(span / n, 1)])
    res["eat"] = eat   # [case, people, ticks per food unit]
    return res


if __name__ == "__main__":
    print(json.dumps(main(), indent=1))
