"""Find, in a recorded game, (1) what a peasant's unit record does when a job takes it (same record,
kind changes?) and when the building's worker count rises (on assignment or on arrival), and (2) what
a worker's record shows while he takes a break at a good thing (statues).

Town (fear.md's WQ): a woodcutter at (266,266), a quarry at (171,331) with an ox tether, and 3
statues in a row 10 tiles east of the stockpile (fear_dwell.py's row): fear +3 with up to 15 people.
`snapshot workers buildings` every 4 ticks to 1200 (jobs) and every 8 ticks 5000..10000 (breaks).

    python3 mech/econ_re.py PID OUT.json [statues]
"""
import json
import sys

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.econ_lib import game  # noqa: E402

OTHER = ["stone", "iron", "pitch", "wheat", "hops", "ale", "flour", "cheese", "meat", "apples"]
ROW = [(214, 334), (218, 334), (222, 334), (226, 334), (230, 334)]


def town(statues=3, at=ROW):
    st = [(1, f"pending 1 {g} 0") for g in OTHER] + [(1, "pending 1 wood 60"), (2, "pending 1 gold 5000"),
                                                     (2, "tax 1"), (50, "build 80 194 346")]
    st += [(140, "build 52 209 325"), (150, "build 51 266 266"), (150, "build 56 171 331"), (160, "build 55 180 335")]
    st += [(100, f"build 313 {x} {y}") for x, y in at[:statues]]
    return st


if __name__ == "__main__":
    pid, out = int(sys.argv[1]), sys.argv[2]
    n = int(sys.argv[3]) if len(sys.argv) > 3 else 3
    snaps = {t: "workers buildings" for t in range(4, 1201, 4)}
    snaps.update({t: "workers" for t in range(5000, 10001, 8)})
    snaps[10000] = "workers buildings economy campfire things timeline events"
    res = game(pid, town(n), until=10000, snaps=snaps)
    json.dump(res.results, open(out, "w"))
    print("secs", round(res.secs, 1), "results", len(res.results))
