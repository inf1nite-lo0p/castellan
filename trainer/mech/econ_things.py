"""Workers and the good and bad things, as the agent's `snapshot things` counts them.

WQ town (fear.md: a woodcutter at (266,266), a quarry at (171,331) with an ox tether) plus one of:
  none      no decoration
  good      3 statues in a row 10 tiles east of the stockpile (fear_dwell.py's row)
  bad       3 gibbets at the same tiles
  far       3 statues at SPOT_FAR (set below; a spot walkers reach only by a long way, or not at all)
Snapshots `things economy campfire timeline` every 2,000 ticks to 20,000.

    python3 mech/econ_things.py PID none|good|bad|far OUT.json [X,Y]
"""
import json
import sys

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.econ_lib import game  # noqa: E402
from mech.econ_re import town  # noqa: E402

ROW = [(214, 334), (218, 334), (222, 334)]

if __name__ == "__main__":
    pid, case, out = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    st = town(0)
    if case == "good":
        st += [(100, f"build 313 {x} {y}") for x, y in ROW]
    elif case == "bad":
        st += [(100, f"build 306 {x} {y}") for x, y in ROW]
    elif case == "far":
        x, y = map(int, sys.argv[4].split(","))
        st += [(100, f"build 313 {x + 4 * i} {y}") for i in range(3)]
    snaps = {t: "things economy campfire timeline workers" for t in range(2000, 20001, 2000)}
    res = game(pid, st, until=20000, snaps=snaps)
    json.dump(res.results, open(out, "w"))
    end = res.snap(20000)
    print(case, "failed", [r.get("error") for r in res.results if not r["ok"]][:4])
    print(json.dumps(end["things"])[:1500])
