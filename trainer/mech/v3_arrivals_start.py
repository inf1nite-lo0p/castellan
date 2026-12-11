"""Start a lab game at a slow speed (no wait) so v3_arrivals_watch can read it tick by tick.

    python3 -m mech.v3_arrivals_start PID SPEED UNTIL [seed] [tick:cmd ...]

SPEED under 20 is poked into the game's speed (0xD19F08) once the game reaches tick 2.
"""
import sys
import time

from mech.lab import Lab
from shcbot import man


def start(pid, speed, until, seed=1181, steps=()):
    Lab(pid).game(list(steps), until=until, every=None, seed=seed, speed=max(speed, 20), wait=False)
    if speed < 20:
        while True:
            r = man.call(f"agent {pid} peek i32 0xD81614", 20)
            if r.get("ok") and 2 <= r["values"][0] < 1000:
                break
            time.sleep(0.02)
        man.call(f"agent {pid} poke i32 0xD19F08 {speed}", 20)


if __name__ == "__main__":
    pid, speed, until = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else 1181
    steps = []
    for s in sys.argv[5:]:
        t, c = s.split(":", 1)
        steps.append((int(t), c))
    start(pid, speed, until, seed, steps)
