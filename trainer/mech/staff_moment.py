"""When the game gives waiting peasants to empty jobs: the exact tick, under different starts.

Two woodcutter's huts are placed early; the tick a peasant's unit kind turns from 1 (peasant) to 3
(woodcutter) is read from a `units` snapshot at every tick. Each variant changes one thing about
the start, so what moves the moment shows.

    python3 -m mech.staff_moment PID
"""
import sys
from mech.lab import Lab, Run


def moments(lab, pile_tick, huts_tick, until=1300, **start):
    steps = [(pile_tick, "build 52 204 330")] + [(huts_tick + i, f"build 51 {128 + 4 * i} {264 + 4 * i} near 25") for i in range(4)]
    steps += [(t, "snapshot units") for t in range(max(huts_tick, pile_tick) + 1, until)]
    lab.game(steps, until=until, every=10_000, wait=True, **start)
    run = Run(lab.a("results 0 10000000")["results"])
    out, before = [], None
    for s in (x for x in run.snaps if "units" in x):
        now = sum(1 for u in s["units"] if u[1] == 1 and u[2] == 3)
        if before is not None and now > before:
            out.append((s["tick"], now - before))
        before = now
    return out


def main():
    lab = Lab(int(sys.argv[1]))
    cases = [
        ("the usual start (no rush, no families), pile at 20, huts at 150", 20, 150, {}),
        ("pile at 50 (as in his games)", 50, 150, {}),
        ("pile at 300, huts at 310", 300, 310, {}),
        ("huts at 60", 50, 60, {}),
        ("another seed", 50, 150, {"seed": 77}),
        ("a third seed", 50, 150, {"seed": 1087535668}),
        ("families on", 50, 150, {"families": True}),
        ("no-rush off", 50, 150, {"norush": False}),
    ]
    for name, pile, huts, start in cases:
        m = moments(lab, pile, huts, **start)
        print(f"{name}: jobs filled at (tick, how many, tick % 200) {[(t, n, t % 200) for t, n in m]}", flush=True)


if __name__ == "__main__":
    main()
