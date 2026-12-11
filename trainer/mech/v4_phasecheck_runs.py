"""Per (type, unit kind, step): run lengths (ticks) and the share of snapshots with the input in store,
over v4_stage_rec-style recordings.     python3 -m mech.v4_phasecheck_runs FILE...
"""
import collections
import sys
from mech.v4_phasecheck_val import PROC, IN, load


def main():
    runs = collections.defaultdict(list)
    pres = collections.defaultdict(collections.Counter)
    nxt = collections.defaultdict(collections.Counter)
    for p in sys.argv[1:]:
        d = load(p)
        snaps = [s for s in d.get("snaps", []) if "workers" in s]
        tr = collections.defaultdict(list)
        for i, s in enumerate(snaps):
            st = s.get("state", {}).get("stock", {})
            for w in s["workers"]:
                if w[12] in PROC:
                    g = IN[w[12]]
                    tr[(w[0], w[12], w[13], w[14], w[1])].append((i, w[10], (st.get(g, 0) >= 1) if g else None))
        for (u, bk, x, y, uk), rows in tr.items():
            cur = None
            for i, step, pr in rows:
                k = (PROC[bk], uk, step)
                pres[k][pr] += 1
                if cur and cur[0] == step and cur[2] == i - 1:
                    cur[2] = i
                else:
                    if cur:
                        runs[(PROC[bk], uk, cur[0])].append((cur[2] - cur[1] + 1) * 8)
                        nxt[(PROC[bk], uk, cur[0])][step] += 1
                    cur = [step, i, i]
    for k in sorted(runs):
        v = sorted(runs[k])
        print(k, "runs", len(v), "median", v[len(v) // 2], "p90", v[int(.9 * len(v))], "max", v[-1],
              "input present", dict(pres[k]), "next step", dict(nxt[k].most_common(5)))


if __name__ == "__main__":
    main()
