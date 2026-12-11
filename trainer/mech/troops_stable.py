"""How fast a new stable fills with horses (atlas/mechanics/troops.md).

    python3 -m mech.troops_stable PID STABLE_ID [TICKS]

Run right after placing a stable in a running game: prints the ticks since the start of the watch
whenever the stable's horses / promised horses, or the player's free horses, change.
"""
import sys
import time

from mech.troops_lib import HORSES, agent, stable


def main():
    pid, bid = int(sys.argv[1]), int(sys.argv[2])
    ticks = int(sys.argv[3]) if len(sys.argv) > 3 else 4000
    a = agent(pid)
    t0 = a("state")["tick"]
    a("speed 90")
    last = None
    while True:
        t = a("state")["tick"]
        v = (stable(a, bid), a(f"peek u16 {HORSES}")["values"][0])
        if v != last:
            print(t - t0, v, flush=True)
            last = v
        if t - t0 > ticks:
            break
        time.sleep(0.2)
    a("speed 20")


if __name__ == "__main__":
    main()
