"""Compare the per-tick counters (stamp, cursor A, cursor B before each tick) of plays of one plan.

    python3 mech/det2_rows.py FILE.jsonl [ID]

For each plan: every play's first tick where its counters leave the first play's, and which."""
import json
import sys
from collections import defaultdict

plays = defaultdict(list)
for line in open(sys.argv[1]):
    d = json.loads(line)
    if d.get("rows") and (len(sys.argv) < 3 or d["id"] == int(sys.argv[2])):
        plays[d["id"]].append(d)


def bjumps(rows):
    out, prev = [], None
    for t, s, a, b in rows:
        o = (b - t) % 20000
        if o != prev:
            out.append((t, o))
            prev = o
    return out


for i, ps in plays.items():
    ref = ps[0]["rows"]
    for p in ps:
        first = None
        for r, q in zip(ref, p["rows"]):
            if r != q:
                # compare stamp and A only (B's offset changes are listed apart)
                if r[1:3] != q[1:3]:
                    first = (r[0], "stampA", r[1:3], q[1:3])
                    break
        print(i, p["pid"], p["k"], p["gold"], p["people"], "log" if not p["vs_log_core"] else p["vs_log_core"], "| A/stamp first diff vs play0:", first, "| B:", bjumps(p["rows"])[:6])
