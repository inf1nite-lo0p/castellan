"""Fear level vs good/bad things and people. Each game: a growing town (granary, 6 hovels = 58
housing, 34 woodcutter huts = 34 jobs, so people climb 4 -> 58), tax 1 (bribe) and 30,000 gold so
popularity stays high, and G good things (statues, type 313) + B bad things (gibbets, type 306)
placed at tick 300. Snapshot every 25 ticks to 8000: people (scribe's count), good, bad, fear
level and work speed as the game holds them. Run: python3 mech/fear_map.py
Writes mech/data/fear_map.json: {"G,B": [[tick, people, good, bad, fear, work_speed], ...]}."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa

CONFIGS = [(3, 0), (6, 0), (12, 0), (24, 0), (0, 3), (0, 6), (0, 12), (0, 24), (8, 3), (3, 8), (5, 5), (10, 1)]


def town(lay, n_hovels=6, n_huts=34, t0=650):
    st = [(2, "pending 1 gold 30000"), (2, "tax 1"), (299, f"build 80 {lay['granary'][0]} {lay['granary'][1]}")]
    st += [(t0 + i, f"build 54 {x} {y}") for i, (x, y) in enumerate(lay["hovels"][:n_hovels])]
    st += [(t0 + 10 + i, f"build 51 {x} {y}") for i, (x, y) in enumerate(lay["huts"][:n_huts])]
    return st


def things(lay, g, b, t=300, good_type=313, bad_type=306):
    spots = lay["deco"]
    st = [(t, f"build {good_type} {x} {y}") for x, y in spots[:g]]
    st += [(t, f"build {bad_type} {x} {y}") for x, y in spots[g:g + b]]
    return st


def rows_of(run):
    out = []
    for s in run.snaps:
        p = s["popularity"]
        out.append([s["tick"], p["people"], p["good_things"], p["bad_things"], p["fear"], p["work_speed"],
                    s["state"]["people"]])
    return out


if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]) if len(sys.argv) > 1 else PID)
    lay = layout(lab)
    path = os.path.join(HERE, "data", "fear_map.json")
    res = json.load(open(path)) if os.path.exists(path) else {}
    for g, b in CONFIGS:
        key = f"{g},{b}"
        if key in res:
            continue
        run = rgame(lab, town(lay) + things(lay, g, b), until=8000, every=25)
        res[key] = rows_of(run)
        if run.failed:
            print("  failed:", run.failed[:3])
        last = res[key][-1]
        print(key, "end", last, "fear levels seen", sorted({(r[1], r[4]) for r in res[key]})[-6:], flush=True)
        json.dump(res, open(path, "w"))
