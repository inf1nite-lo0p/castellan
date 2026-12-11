"""Why the cathedral does not bless: chapel (95) / church (96) / cathedral (97) placed at tick 400
next to the population_religion town (granary, 4 hovels: 24 idle peasants + the priest). Tracks
the priest units (kind 33) every 20 ticks and the coverage fields every 500 ticks, to 8000.
With env WOOD=N the town also has N woodcutter huts (workers walking about).
Run: python3 mech/fear_cathedral.py [TYPE ...]; writes mech/data/fear_cathedral_TYPE[_wN].json."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa
from mech.population_religion import town  # noqa
from mech.fear_work import tracks  # noqa
from mech.fear_breaks_analyse import stays  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    for typ in [int(a) for a in sys.argv[1:]] or [95, 97]:
        site = (217, 347) if typ != 97 else ((220, 350) if os.environ.get("WOOD") else (229, 333))
        nw = int(os.environ.get("WOOD", 0))
        st = town(4, nw) + [(2, "pending 1 gold 5000"), (400, f"build {typ} {site[0]} {site[1]}")]
        run = rgame(lab, st, until=8000, every=20, units_every=20, buildings_every=500)
        tr = tracks(run, {33})
        rel = [(s["tick"], s["popularity"]["religion"], s["state"]["people"]) for s in run.snaps if s["tick"] % 500 == 0]
        cov = lab.a(f"peek i32 {B1 + 0x2B70} {B1 + 0x2B6C} {B1 + 0x2BBC} {B1 + 0x2BC0}")["values"]
        bl = [b for b in run.at(1000)["buildings"] if b[1] == 1 and b[2] in (36, 37, 38)]
        out = dict(type=typ, site=site, religion=rel, fields_end=cov, buildings=bl, tracks=tr,
                   failed=[f.get("error") for f in run.failed])
        json.dump(out, open(os.path.join(HERE, "data", f"fear_cathedral_{typ}" + (f"_w{nw}" if nw else "") + ".json"), "w"))
        print(typ, "religion", rel, "fields", cov, "bld", bl, "failed", out["failed"])
        for uid, t in tr.items():
            print("  priest", uid, "stays", stays(t, 8000, 100)[:20], "n points", len(t))
