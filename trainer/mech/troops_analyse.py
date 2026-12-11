"""Summarise a troops_game recording.

    python3 -m mech.troops_analyse OUT.pkl FROM TO [commands]

Prints each snapshot where something changed: tick, gold, people, housing, swords, metal armour and
player 1's units by kind (1 peasant, 28 knight, 74 horse archer, 55/57 the lord's...); with
`commands`, the recruit commands' replies too.
"""
import pickle
import sys
from collections import Counter


def main():
    R = pickle.load(open(sys.argv[1], "rb"))
    lo, hi = int(sys.argv[2]), int(sys.argv[3])
    prev = None
    for r in R:
        if not (lo <= r["tick"] <= hi):
            continue
        if r["cmd"].startswith("snapshot"):
            st = r["reply"]["state"]
            k = Counter(u[2] for u in r["reply"].get("units", []) if u[1] == 1)
            line = (st["gold"], st["people"], st["housing"], st["stock"]["swords"], st["stock"]["metal_armor"],
                    dict(sorted(k.items())))
            if line != prev:
                print(r["tick"], "gold", line[0], "people", line[1], "housing", line[2], "swords", line[3],
                      "metal_armor", line[4], "kinds", line[5])
            prev = line
        elif r["cmd"].startswith("command") and len(sys.argv) > 4:
            print(r["tick"], r["cmd"], r["ok"], r.get("error", ""))


if __name__ == "__main__":
    main()
