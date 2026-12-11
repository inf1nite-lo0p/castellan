"""Unknown build types 57, 59, 190-194, 210, 211: build one at tick 400 near the keep in a town of 4
hovels (25 people), read the new building kind, its name (text group 78 via `costs`), the gold it
cost and every popularity factor 1,000 ticks later. Run: python3 mech/population_types.py"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_religion import town  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    names = {c[0]: c[1:] for c in lab.a("costs")["costs"]}
    base = rgame(lab, town(), until=1600, every=200, snapshots=[1600])
    bpop = base.at(1600)["popularity"]
    print("control", {k: bpop[k] for k in ("food", "tax", "crowding", "fear", "religion", "ale", "good_things", "bad_things", "work_speed", "total")})
    out = {}
    for typ in (57, 59, 190, 191, 192, 193, 194, 210, 211):
        spot = None
        for x in range(205, 245, 3):
            for y in (333, 337, 341, 347, 352):
                if lab.raw(f"check {typ} {x} {y}").get("can_build"):
                    spot = (x, y)
                    break
            if spot:
                break
        if not spot:
            print(typ, "no spot", lab.raw(f"check {typ} 217 347"))
            continue
        run = rgame(lab, town() + [(400, f"build {typ} {spot[0]} {spot[1]}")], until=1600, every=200, snapshots=[399, 1600])
        new = [b for b in run.at(1600)["buildings"] if b[1] == 1 and b not in run.at(399)["buildings"] and (b[3], b[4]) == spot]
        p = run.at(1600)["popularity"]
        kind = new[0][2] if new else None
        cost = run.at(399)["state"]["gold"] - run.at(1600)["state"]["gold"]
        out[typ] = dict(spot=spot, kind=kind, name=names.get(kind), failed=[f["error"] for f in run.failed],
                        factors={k: p[k] for k in ("food", "tax", "crowding", "fear", "religion", "ale", "good_things", "bad_things", "work_speed", "total")})
        print(typ, out[typ], flush=True)
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/types.json", "w"))
