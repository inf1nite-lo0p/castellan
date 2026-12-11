"""Analyse fear_breaks_*.json: deliveries, and for the woodcutter (kind 3) and ox (kind 8) every
stay of >= 60 ticks at one tile (tick, ticks, x, y). Run: python3 mech/fear_breaks_analyse.py NAME..."""
import json, os, sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_work_analyse import bursts  # noqa

HERE = os.path.dirname(os.path.abspath(__file__))


def stays(tr, end=20000, min_len=60):
    out = []
    for i, p in enumerate(tr):
        nxt = tr[i + 1][0] if i + 1 < len(tr) else end
        if nxt - p[0] >= min_len:
            out.append((p[0], nxt - p[0], p[2], p[3]))
    return out


def load(name):
    p = os.path.join(HERE, "data", f"fear_breaks_{name}.json")
    if not os.path.exists(p):
        p = os.path.join(HERE, "data", f"fear_work_WQ_{name}.json")
    return json.load(open(p))


if __name__ == "__main__":
    for name in sys.argv[1:]:
        r = load(name)
        print("==", name)
        for g in ("wood", "stone"):
            b = bursts(r["changes"][g])
            print(" ", g, [(x[0], x[2]) for x in b])
        for uid, tr in r["tracks"].items():
            if tr[0][1] in (3, 8):
                print("  kind", tr[0][1], stays(tr))
