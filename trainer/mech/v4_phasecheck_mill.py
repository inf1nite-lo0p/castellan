"""Mill: how many of a mill's millers are at each step at once (is the stone shared?).
    python3 -m mech.v4_phasecheck_mill FILE...
"""
import collections
import sys
from mech.v4_phasecheck_val import load

PH = {1: "I", 3: "F", 4: "F", 6: "W6", 5: "W5", 7: "H", 8: "D", 2: "R"}


def main():
    c5 = collections.Counter()
    combos = collections.Counter()
    for p in sys.argv[1:]:
        for s in load(p).get("snaps", []):
            if "workers" not in s:
                continue
            per = collections.defaultdict(list)
            for w in s["workers"]:
                if w[12] == 34 and w[1] == 15:
                    per[(w[13], w[14])].append(PH.get(w[10], "N"))
            for k, v in per.items():
                c5[v.count("W5")] += 1
                combos[tuple(sorted(v))] += 1
    print("millers grinding (step 5) at once per mill-snapshot:", dict(c5))
    print("most common phase combos:", combos.most_common(15))


if __name__ == "__main__":
    main()
