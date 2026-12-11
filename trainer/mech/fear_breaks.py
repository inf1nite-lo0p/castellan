"""Positive fear: workers leave work to visit the good things. Does the break depend on where the
good things are, on how many there are, on their type, on the seed? WQ town of fear_work.py,
all at fear level +3 (or as named), snapshots with units every 20 ticks to 20000.

  far3        3 statues far west (= fear_work WQ +3)
  near3       3 statues at (222..230, 340), 20 tiles from the stockpile
  hut3        3 statues at (248..256, 278), next to the woodcutter's trees
  far6_3bad   6 statues + 3 gibbets far west (still +3)
  gardens3    3 gardens (type 160) far west
  maypoles3   3 maypoles (175) far west
  far3_s7     far3 with seed 7
  bad5_far    -5 via gibbets far west, seed 7 (are negative levels seed-independent?)
Run: python3 mech/fear_breaks.py [NAME ...]; writes mech/data/fear_breaks_NAME.json."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa
from mech.fear_work import TOWNS, WATCH_KINDS, tracks  # noqa

UNTIL = 20000


def far(lay):
    return [s for s in lay["deco"] if s[0] <= 212]


def builds(spots, typ, t=100):
    return [(t, f"build {typ} {x} {y}") for x, y in spots]


def configs(lay):
    f = far(lay)
    return {
        "far3": (builds(f[:3], 313), {}),
        "near3": (builds([(222, 340), (226, 340), (230, 340)], 313), {}),
        "hut3": (builds([(248, 278), (252, 278), (256, 278)], 313), {}),
        "far6_3bad": (builds(f[:6], 313) + builds(f[6:9], 306), {}),
        "gardens3": (builds(f[:3], 160), {}),
        "maypoles3": (builds(f[:3], 175), {}),
        "far3_s7": (builds(f[:3], 313), {"seed": 7}),
        "bad5_far_s7": (builds(f[:5], 306), {"seed": 7}),
        "none_s7": ([], {"seed": 7}),
    }


if __name__ == "__main__":
    lab = Lab(PID)
    lay = layout(lab)
    cfg = configs(lay)
    for name in sys.argv[1:] or list(cfg):
        st, kw = cfg[name]
        run = rgame(lab, TOWNS["WQ"] + st, until=UNTIL, every=20, units_every=20, **kw)
        res = dict(name=name, failed=[f.get("error") for f in run.failed],
                   fear=[(s["tick"], s["popularity"]["fear"]) for s in run.snaps if s["tick"] % 4000 == 0],
                   changes={g: run.changes(g) for g in ("wood", "stone")}, tracks=tracks(run, WATCH_KINDS))
        json.dump(res, open(os.path.join(HERE, "data", f"fear_breaks_{name}.json"), "w"))
        print(name, res["failed"], res["fear"][:2], flush=True)
