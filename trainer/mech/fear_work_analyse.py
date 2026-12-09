"""Analyse mech/data/fear_work_*.json: delivery bursts (goods arriving within 60 ticks count as one
delivery), goods per delivery and intervals, per fear level. Run: python3 mech/fear_work_analyse.py [WQ|P]"""
import json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))


def bursts(ch, gap=60, t0=300):
    out = []
    for t, v, d in ch:
        if d <= 0 or t <= t0:
            continue
        if out and t - out[-1][1] <= gap:
            out[-1][1] = t
            out[-1][2] += d
        else:
            out.append([t, t, d])
    return out


def load(town, F):
    p = os.path.join(HERE, "data", f"fear_work_{town}_{F}.json")
    return json.load(open(p)) if os.path.exists(p) else None


if __name__ == "__main__":
    town = sys.argv[1] if len(sys.argv) > 1 else "WQ"
    goods = {"WQ": ("wood", "stone"), "P": ("spears",)}[town]
    for F in range(-5, 6):
        r = load(town, F)
        if not r:
            continue
        for g in goods:
            b = bursts(r["changes"][g])
            iv = [y[0] - x[0] for x, y in zip(b, b[1:])]
            print(F, g, "deliveries", [(x[0], x[2]) for x in b], "intervals", iv)
