"""When the game recomputes the fear level and the work speed: the fear_map town with 10 good +
1 bad things (placed at tick 300), snapshots every tick to 1100 (people pass 16 near tick 925).
Run: python3 mech/fear_timing.py  -> prints the ticks where people, good, fear, work speed change."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa
from mech.fear_map import town, things, rows_of  # noqa

if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]) if len(sys.argv) > 1 else PID)
    lay = layout(lab)
    run = rgame(lab, town(lay) + things(lay, 10, 1), until=1100, every=1)
    rows = rows_of(run)
    prev = None
    for r in rows:
        if prev and r[1:6] != prev[1:6]:
            print(r[0], "people", r[1], "good", r[2], "bad", r[3], "fear", r[4], "work", r[5])
        prev = r
    json.dump(rows, open(os.path.join(HERE, "data", "fear_timing.json"), "w"))
