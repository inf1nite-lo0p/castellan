"""Does a building placed shortly before a staffing check take part in it? The check is at tick
296 (tick % 200 == 96); one woodcutter's hut is placed N ticks before it, with one peasant ready.

    python3 -m mech.staff_late PID
"""
import sys
from mech.lab import Lab, Run


def main():
    lab = Lab(int(sys.argv[1]))
    for placed in (250, 280, 290, 292, 293, 294, 295, 296):
        steps = [(50, "build 52 204 330"), (placed, "build 51 128 264 near 25")] + [(t, "snapshot detail campfire") for t in (295, 298, 495, 498)]
        lab.game(steps, until=500, every=10_000, wait=True)
        run = Run(lab.a("results 0 10000000")["results"])
        w = {t: sum(d[3] for d in run.at(t)["detail"] if d[0] == 3) for t in (295, 298, 495, 498)}
        print(f"placed at {placed} ({296 - placed} ticks before the check): ready before {run.at(295)['campfire']['ready']}, workers at 295/298/495/498 = {list(w.values())}", flush=True)


if __name__ == "__main__":
    main()
