"""Fear level -> worker output. Two fixed towns, run at every fear level F (placed at tick 100 as
|F| statues or gibbets far west, away from every worker's path; people <= 10 so one thing = one
level); everything else is identical, so any difference is the fear level's.

  WQ: woodcutter hut (266,266) by the east trees + quarry (171,331) with 1 ox tether (180,335),
      a 2nd stockpile, granary; goods: wood 60, no starting stone.
  P:  poleturner (216,322, default product spears) + armory (212,316) + granary; wood 60.

Tax 1 (bribe) with 5000 gold keeps popularity up at every level. Snapshots every 20 ticks with
units to UNTIL. Run: python3 mech/fear_work.py [WQ|P] [F ...]
Writes mech/data/fear_work_{town}_{F}.json: goods changes and the tracks of the workers."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa
from mech.fear_map import things  # noqa

UNTIL = 20000
OTHER = ["hops", "stone", "iron", "pitch", "wheat", "ale"]
WATCH_KINDS = {3, 7, 8, 14}  # woodcutter, stonemason, ox, poleturner (kinds seen in units)


def base(wood=60):
    st = [(1, f"pending 1 {g} 0") for g in OTHER] + [(1, f"pending 1 wood {wood}"), (2, "pending 1 gold 5000"),
                                                      (2, "tax 1"), (50, "build 80 194 346")]
    return st


TOWNS = {
    "WQ": base() + [(140, "build 52 209 325"), (150, "build 51 266 266"), (150, "build 56 171 331"),
                    (160, "build 55 180 335")],
    "P": base() + [(140, "build 81 212 316"), (150, "build 82 216 322")],
}


def fear_steps(lay, F, t=100):
    west = [s for s in lay["deco"] if s[0] <= 212]
    lay2 = dict(lay, deco=west)
    return things(lay2, max(F, 0), max(-F, 0), t=t)


def tracks(run, kinds):
    out = {}
    for s in run.snaps:
        for u in s.get("units", []):
            if u[1] != 1 or u[2] not in kinds:
                continue
            k = (u[2], u[3], u[4])
            tr = out.setdefault(str(u[0]), [])
            if not tr or tr[-1][1:] != list(k):
                tr.append([s["tick"], *k])
    return out


def run_one(lab, lay, town, F, until=UNTIL, step=20):
    run = rgame(lab, TOWNS[town] + fear_steps(lay, F), until=until, every=step, units_every=step)
    res = dict(town=town, F=F, failed=[f.get("error") for f in run.failed],
               fear=[(s["tick"], s["popularity"]["fear"], s["popularity"]["work_speed"]) for s in run.snaps
                     if s["tick"] % 2000 == 0],
               people=[(s["tick"], s["state"]["people"]) for s in run.snaps if s["tick"] % 2000 == 0],
               changes={g: run.changes(g) for g in ("wood", "stone", "spears", "gold")},
               tracks=tracks(run, WATCH_KINDS))
    json.dump(res, open(os.path.join(HERE, "data", f"fear_work_{town}_{F}.json"), "w"))
    return res


if __name__ == "__main__":
    lab = Lab(PID)
    lay = layout(lab)
    town = sys.argv[1] if len(sys.argv) > 1 else "WQ"
    Fs = [int(a) for a in sys.argv[2:]] or [-5, -3, -1, 0, 1, 3, 5]
    for F in Fs:
        r = run_one(lab, lay, town, F)
        ch = r["changes"]
        print(town, F, "failed", r["failed"], "fear", r["fear"][1:3], "people", r["people"][-1],
              "wood+", sum(c[2] for c in ch["wood"] if c[2] > 0), "stone+", sum(c[2] for c in ch["stone"] if c[2] > 0),
              "spears", ch["spears"][-1][1] if ch["spears"] else 0, flush=True)
