"""Histogram of (workplace kind, unit kind, step) -> snapshots and hand values, over v4_stage_rec recordings.

    python3 -m mech.v4_phasecheck_hist FILE...
"""
import collections
import gzip
import pickle
import sys

PROC = {34: "mill", 17: "bakery", 18: "brewery", 12: "fletcher", 14: "poleturner", 13: "blacksmith", 15: "armorer", 16: "tanner"}


def main():
    c = collections.Counter()
    hands = collections.defaultdict(collections.Counter)
    for p in sys.argv[1:]:
        d = pickle.load(gzip.open(p, "rb"))
        for s in d.get("snaps", []):
            for w in s.get("workers", []):
                if w[12] in PROC:
                    k = (PROC[w[12]], w[1], w[10])
                    c[k] += 1
                    hands[k][w[9]] += 1
    for k in sorted(c):
        print(k, c[k], dict(hands[k].most_common(6)))


if __name__ == "__main__":
    main()
