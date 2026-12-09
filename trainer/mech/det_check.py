"""Summarise det_play logs: per plan, how many plays, distinct results, distinct fingerprint
sequences (whole, and without the raw column), and where variants first part.
    python3 mech/det_check.py LOG.jsonl [LOG.jsonl...]"""
import json, sys
from collections import defaultdict
games = defaultdict(list)
for f in sys.argv[1:]:
    for l in open(f):
        r = json.loads(l)
        games[r['plan']].append(r)
tot = mis = 0
for plan, rs in sorted(games.items()):
    res = defaultdict(int); pr = {}; nr = {}
    for r in rs:
        res[(r['gold'], r['people'])] += 1
        pr.setdefault(json.dumps(r['prints']), []).append(r)
        nr.setdefault(json.dumps([p[:4] for p in r['prints']]), []).append(r)
    ref = rs[0]['prints']
    first = set()
    for r in rs[1:]:
        for a, b in zip(ref, r['prints']):
            if a != b:
                first.add((a[0], tuple(n for n, x, y in zip(('goods', 'buildings', 'units', 'raw'), a[1:], b[1:]) if x != y)))
                break
    tot += len(rs); mis += len(rs) - max(len(v) for v in pr.values())
    print(f"{plan:14s} plays {len(rs):3d} pids {sorted({r['pid'] for r in rs})} results {dict(res)} "
          f"print-variants {len(pr)} (without raw {len(nr)}) first-diffs {sorted(first)[:4]}")
print('plays', tot, 'off the majority fingerprint', mis)
