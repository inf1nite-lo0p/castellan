"""Summary of a round-two proof log (mech/det2_proof.py): per plan, plays (free / under load), the
distinct results, plays whose goods/buildings/units fingerprints differ in any row from the plan's
first play, plays whose raw part differs, and the logged result where there is one.

    python3 mech/det2_check.py FILE.jsonl [FILE...]"""
import json
import sys
from collections import defaultdict

plays = defaultdict(list)
for path in sys.argv[1:]:
    for line in open(path):
        d = json.loads(line)
        plays[d["plan"]].append(d)
tot = bad = rawbad = 0
for n, ps in sorted(plays.items()):
    ref = ps[0]["prints"]
    core_diff, raw_diff = [], []
    for p in ps:
        rows = list(zip(ref, p["prints"]))
        c = next((a[0] for a, b in rows if a[1:4] != b[1:4]), None)
        if c is not None or len(ref) != len(p["prints"]):
            core_diff.append((p["pid"], p["k"], c))
        r = next((a[0] for a, b in rows if a[4] != b[4]), None)
        if r is not None:
            raw_diff.append(r)
    res = sorted({(p["gold"], p["people"]) for p in ps})
    tot += len(ps)
    bad += len(core_diff)
    rawbad += len(raw_diff)
    free = sum(1 for p in ps if not p["load"])
    print(f"{n:14s} plays {len(ps):3d} (free {free}, load {len(ps) - free}, pids {sorted({p['pid'] for p in ps})})  results {res}  "
          f"log {ps[0]['log']}  core-diff {len(core_diff)} {core_diff[:3]}  raw-diff {len(raw_diff)} first ticks {sorted(raw_diff)[:4]}")
print(f"total {tot} plays, {len(plays)} plans; goods/buildings/units differing from the plan's first play: {bad}; raw differing: {rawbad}")
