"""The exact order in which the game fills empty jobs, one job at a time. As assign_order, but all
of the town's peasants except N are first given work in extra buildings of one kind (the "sink",
awake from the start), so exactly N wait when the other kinds are woken: the jobs filled with N
and not with N-1 are the Nth in the queue.

    python3 -m mech.assign_rank PID SINK_TYPE HOVELS N [N ...]
"""
import sys
from mech.lab import Lab, Run
import os
from mech.assign_order import SITES, NAMES, HOVELS

# The cheap job buildings (not in assign_order's list), and ONLY (env, "72,55,..."): test these types alone.
SITES = SITES + [(301, 209, 373), (324, 167, 361), (330, 170, 341), (342, 162, 341)]
NAMES = {**NAMES, 301: "cesspit", 324: "dancing bear", 330: "well", 342: "water pot"}
if os.environ.get("ONLY"):
    SITES = [s for s in SITES if str(s[0]) in os.environ["ONLY"].split(",")]

KIND = {51: 3, 55: 4}          # the sink's kind number (never put to sleep)
PEOPLE = {0: 10, 1: 18, 2: 24}
WAKE, UNTIL = 1450, 1620


def one(lab, sink, hovels, n):
    sinks = PEOPLE[hovels] - n
    x0, y0 = (128, 264) if sink == 51 else (189, 324)
    order = [s for s in SITES if s[0] != sink]
    steps = [(20, "build 52 204 330"), (25, "build 77 132 270 near 10"), (150, "market buy wood 50")]
    steps += [(160 + i, f"build {t} {x} {y} near 12") for i, (t, x, y) in enumerate(HOVELS[:hovels])]
    steps += [(170 + i, f"build {t} {x} {y} near 12") for i, (t, x, y) in enumerate(order)]
    steps += [(200 + i, f"build {sink} {x0} {y0} near 25") for i in range(sinks)]
    steps += [(280 + k % 10, f"sleep {k} on") for k in range(2, 90) if k != KIND[sink]]
    steps += [(WAKE + k % 10, f"sleep {k} off") for k in range(2, 90) if k != KIND[sink]]
    steps += [(t, "snapshot timeline campfire") for t in (WAKE - 10, UNTIL)]
    lab.game(steps, until=UNTIL, every=200, wait=True)
    run = Run(lab.a("results 0 10000000")["results"])
    bad = [r["cmd"] for r in run.failed if not r["cmd"].startswith("sleep")]
    before, end = run.at(WAKE - 10), run.at(UNTIL)
    got = sorted(NAMES[r[0]] for r in end["timeline"]["rows"] if r[0] in NAMES and r[0] != sink and r[7] >= WAKE)
    open_ = {(k, x, y): o for k, x, y, o, *_ in end["campfire"].get("open") or []}
    print("   kinds", sorted({(NAMES[r[0]], r[1]) for r in end["timeline"]["rows"] if r[0] in NAMES and r[0] > 300}))
    print(f"sink {NAMES[sink]} hovels {hovels} N {n}: idle before {before['campfire'].get('idle')} of {before['state']['people']}, could not {bad} | filled: {got} | still open: {sorted(open_.items())}", flush=True)


if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]))
    for n in sys.argv[4:]:
        one(lab, int(sys.argv[2]), int(sys.argv[3]), int(n))
