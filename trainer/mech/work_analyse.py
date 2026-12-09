"""work_analyse: list the fields that change in a recorded run (SCR/work_NAME.pkl.gz).

    python3 mech/work_analyse.py NAME [b|u] [ID ...] [--width 1|2|4] [--max N]
For each building (b) or unit (u) record: every field of the given width that changes, with at most
--max distinct values, as tick:value at each change.
"""
import sys
from mech.work_lib import load_rec, changes, NAMES

if __name__ == "__main__":
    args = sys.argv[1:]
    width = int(args[args.index("--width") + 1]) if "--width" in args else 2
    mx = int(args[args.index("--max") + 1]) if "--max" in args else 40
    args = [a for i, a in enumerate(args) if not a.startswith("--") and (i == 0 or not args[i - 1].startswith("--"))]
    rec = load_rec(args[0])
    which = args[1] if len(args) > 1 else "b"
    ids = [int(a) for a in args[2:]]
    kinds = {b[0]: b[2] for b in rec["meta"]["buildings"]}
    table = rec["bld"] if which == "b" else rec["unit"]
    for rid, series in table.items():
        if ids and rid not in ids:
            continue
        k = kinds.get(rid) if which == "b" else rec["meta"]["units"].get(rid)
        print(f"== {which}{rid} kind {k} {NAMES.get(k, '') if which == 'b' else ''} samples {len(series)} "
              f"ticks {series[0][0] if series else '-'}..{series[-1][0] if series else '-'}")
        for off, ev in changes(series, width, mx).items():
            txt = " ".join(f"{t}:{v}" for t, v in ev[:40])
            print(f"  +{off:#05x} n={len(ev):3d} {txt}{' ...' if len(ev) > 40 else ''}")
