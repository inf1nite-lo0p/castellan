"""What each input did over recorded games: constant or not, how often non-zero, exact copies.

Read-only. Use:

    python -m tools.audit_inputs RUN [--last N] [--out FILE.json]

RUN is a run's folder (its spec.json names the inputs; its rec/ holds the records). Only the
run's own games are read (rec/g*.rec: the exams' and practice games' records are left out), and a
record whose input list is not the run's is refused, never read as if it fitted. The report says
which code made it (the repository's commit), the input list's hash, which records were read and
how many decisions were left out and why, so a figure can be checked again later.
"""
import argparse
import glob
import hashlib
import json
import os
import subprocess
import sys

import numpy as np

from shctrain import rl


def commit():
    here = os.path.dirname(os.path.abspath(__file__))
    try:
        return subprocess.run(["git", "-C", here, "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    except Exception:
        return None


def audit(run, last=200):
    spec = json.load(open(os.path.join(run, "spec.json")))
    names = spec["obs"]
    files = sorted(glob.glob(os.path.join(run, "rec", "g*.rec")))[-last:]
    left = {"other input list": 0, "unreadable": 0, "empty": 0}
    read, rows = [], []
    for f in files:
        try:
            h, g = rl.game(f)
        except Exception:
            left["unreadable"] += 1
            continue
        if h["n_obs"] != len(names) or ("hash" in spec and h.get("hash") not in (None, spec["hash"])):
            left["other input list"] += 1
            continue
        if g["n"] == 0:
            left["empty"] += 1
            continue
        read.append(os.path.basename(f))
        rows.append(g["obs"])
    if not rows:
        return {"run": run, "error": "no record of this input list was read", "left_out": left}
    x = np.concatenate(rows)
    lo, hi = x.min(0), x.max(0)
    const = lo == hi
    nonzero = (x != 0).mean(0)
    # Exact copies: columns with the same bytes at every decision (grouped by a hash of the column).
    groups = {}
    for i in range(x.shape[1]):
        if not const[i]:
            groups.setdefault(hashlib.sha1(np.ascontiguousarray(x[:, i]).tobytes()).hexdigest(), []).append(i)
    copies = [[names[i] for i in g] for g in groups.values() if len(g) > 1]
    return {
        "run": run,
        "commit": commit(),
        "inputs": len(names),
        "input_list_sha1": hashlib.sha1("\n".join(names).encode()).hexdigest(),
        "spec_hash": spec.get("hash"),
        "records": read,
        "games": len(read),
        "decisions": int(x.shape[0]),
        "left_out": left,
        "constant": [{"name": names[i], "value": float(lo[i])} for i in np.flatnonzero(const)],
        "rare": [{"name": names[i], "nonzero": round(float(nonzero[i]), 5)} for i in np.argsort(nonzero) if not const[i] and nonzero[i] < 0.01],
        "copies": copies,
        "per_input": {names[i]: {"min": float(lo[i]), "max": float(hi[i]), "nonzero": round(float(nonzero[i]), 5)} for i in range(len(names))},
    }


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("run")
    ap.add_argument("--last", type=int, default=200, help="the newest N games (default 200)")
    ap.add_argument("--out")
    a = ap.parse_args(argv)
    r = audit(a.run, a.last)
    if a.out:
        json.dump(r, open(a.out, "w"), indent=1)
    if "error" in r:
        print(r["error"], r["left_out"])
        return 1
    print(f"{r['games']} games, {r['decisions']} decisions, {r['inputs']} inputs (commit {str(r['commit'])[:8]}, list {r['input_list_sha1'][:8]}); left out: {r['left_out']}")
    print(f"constant: {len(r['constant'])}")
    for c in r["constant"]:
        print(f"  {c['name']} = {c['value']:g}")
    print(f"non-zero at under 1% of decisions: {len(r['rare'])}")
    for c in r["rare"][:40]:
        print(f"  {c['name']}  {100 * c['nonzero']:.3f}%")
    print(f"exact copies: {len(r['copies'])} groups")
    for g in r["copies"]:
        print("  " + " = ".join(g))
    return 0


if __name__ == "__main__":
    sys.exit(main())
