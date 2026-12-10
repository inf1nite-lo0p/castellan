"""Queue one raw recruit command in a running game and watch what it does.

    python3 -m mech.troops_probe PID TYPE [LOOKS]      # e.g. 28 (knight), 74 (horse archer)

Sends `command 31 TYPE 0` and prints, before and then about once a second (at speed 20, ~23 ticks):
tick, gold, people, swords, metal armour, the recruit counters (troops_lib.counters) and the local
player's units by kind. Used for: the refusals (a knight with no metal armour; no horse; no peasant),
a horse archer and a knight with and without their building (troops.md).
"""
import sys
import time
from collections import Counter

from mech.troops_lib import agent, counters


def look(a, tag):
    s = a("state")
    kinds = Counter(u["kind"] for u in a("units 1")["units"])
    print(tag, "tick", s["tick"], "gold", s["gold"], "people", s["people"], "swords", s["stock"]["swords"],
          "metal_armor", s["stock"]["metal_armor"], counters(a), dict(sorted(kinds.items())), flush=True)


def main():
    pid, typ = int(sys.argv[1]), int(sys.argv[2])
    looks = int(sys.argv[3]) if len(sys.argv) > 3 else 6
    a = agent(pid)
    look(a, "before")
    print(a(f"command 31 {typ} 0"))
    for i in range(looks):
        look(a, f"+{i}")
        time.sleep(1.0)


if __name__ == "__main__":
    main()
