"""How long a positive-fear break lasts: WQ town, F statues (F = 0..5) in a tight row at
(214..230, 334), 10 tiles east of the stockpile; units every 10 ticks to 12000 (the woodcutter's
first break follows his first delivery, ~6300). Prints the woodcutter's stays from 6000 on and
the tick he is back at his hut. Run: python3 mech/fear_dwell.py [F ...]
Writes mech/data/fear_dwell_F.json."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa
from mech.fear_work import TOWNS, tracks  # noqa
from mech.fear_breaks_analyse import stays  # noqa

ROW = [(214, 334), (218, 334), (222, 334), (226, 334), (230, 334)]

if __name__ == "__main__":
    lab = Lab(PID)
    for F in [int(a) for a in sys.argv[1:]] or [0, 1, 2, 3, 4, 5]:
        st = TOWNS["WQ"] + [(100, f"build 313 {x} {y}") for x, y in ROW[:F]]
        run = rgame(lab, st, until=12000, every=10, units_every=10)
        tr = tracks(run, {3, 8})
        json.dump(dict(F=F, tracks=tr, changes={g: run.changes(g) for g in ("wood", "stone")}),
                  open(os.path.join(HERE, "data", f"fear_dwell_{F}.json"), "w"))
        for uid, t in tr.items():
            print(F, "kind", t[0][1], [s for s in stays(t, 12000, 40) if s[0] > 6000][:14], flush=True)
