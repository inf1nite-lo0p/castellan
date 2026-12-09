"""Before a long run: a short rehearsal in real games with the run's exact settings, and checks
on what came out. A long run is started only when this says PASS.

    python3 -m shctrain.preflight --pids ... -- --near-all 40 --needs-market

It plays a short search (default 240 games; many played twice and many re-checks), stops it,
resumes it, and then checks from the log and the recorded games:

  1 no game failed to play
  2 a plan gives the same result every time (second plays and re-checks)
  3 the settings do what they say: refused spots and market orders without a marketplace
  4 a late child's game is its parent's game up to the tick its changes begin
  5 the resume picked up every game and went on
  6 the log's score is the score rule
and prints the speed and the refusals by reason.
"""
import argparse
import collections
import gzip
import json
import os
import re
import shutil
import subprocess
import sys
import time

from . import search as S

NAME = "zz-preflight"


def run(pids, games, extra, resume=False):
    cmd = [sys.executable, "-m", "shctrain.search", NAME, "--pids", *map(str, pids), "--seed", "5", "--games", str(games),
           "--again", "0.5", "--recheck", "0.15", *extra] + (["--resume"] if resume else [])
    with open(os.path.join(S.RUNS, NAME + ".log"), "a") as log:
        return subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT).returncode


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pids", type=int, nargs="+", required=True)
    ap.add_argument("--games", type=int, default=240)
    ap.add_argument("extra", nargs="*", help="the long run's own settings, after --")
    a = ap.parse_args()
    d = os.path.join(S.RUNS, NAME)
    shutil.rmtree(d, ignore_errors=True)
    for f in (os.path.join(S.RUNS, NAME + ".log"),):
        if os.path.exists(f):
            os.remove(f)
    t0 = time.time()
    first = a.games * 2 // 3
    codes = [run(a.pids, first, a.extra), run(a.pids, a.games, a.extra, resume=True)]
    secs = time.time() - t0
    text = open(os.path.join(S.RUNS, NAME + ".log")).read()
    log = list(S.log_lines(os.path.join(d, "games.jsonl")))
    by = {e["id"]: e for e in log}
    checks, notes = [], []

    def check(name, ok, detail):
        checks.append(ok)
        print(("PASS  " if ok else "FAIL  ") + name + ": " + detail, flush=True)

    # 1
    failed = text.count("a game failed")
    check("1 every game played", failed == 0 and codes == [0, 0] and len(log) >= a.games, f"{len(log)} games, {failed} failed, exit codes {codes}")
    # 2
    m = re.findall(r"played twice (\d+) \(different (\d+)\), re-checked (\d+) \(lower (\d+), moved (\d+)\)", text)
    twice, diff, re_n, lower, moved = map(int, m[-1]) if m else (0, 0, 0, 0, 0)
    m1 = re.findall(r"played twice (\d+) \(different (\d+)\), re-checked (\d+) \(lower (\d+), moved (\d+)\)", text.split("resumed")[0])
    if m1:      # (the counters start again at the resume)
        t1 = list(map(int, m1[-1]))
        twice, diff, re_n, lower, moved = twice + t1[0], diff + t1[1], re_n + t1[2], lower + t1[3], moved + t1[4]
    check("2 a plan gives the same result every time", diff == 0 and lower == 0 and moved == 0 and twice + re_n >= 30,
          f"{twice} second plays ({diff} different), {re_n} re-checks ({lower} lower, {moved} moved)")
    # 3 and 4 from the recorded games
    steps, why, late_ok, late_bad, late_n, waits = 0, collections.Counter(), 0, [], 0, 0
    town = {}
    with gzip.open(os.path.join(d, "frames.jsonl.gz"), "rt") as f:
        for line in f:
            fr = json.loads(line)
            town[fr["id"]] = {int(t): (c["gold"], c["people"]) for t, c in fr["checks"].items()}
            for t in fr["trace"]:
                if t[1].startswith("wait"):
                    # (A rule's condition is recorded as a wait with no lane; "wait tick 0" stands
                    # in a lane for a market order that is not given: neither holds a lane up.)
                    waits += t[3] is not None and t[1] != "wait tick 0"
                    continue
                steps += 1
                if not t[2]:
                    err = str(t[4]) if len(t) > 4 else ""
                    why["no allowed spot within reach" if "and within" in err else "spot not allowed" if "the game refuses" in err else "cannot afford" if "cannot afford" in err
                        else "no marketplace" if "no marketplace" in err else "no building there" if "no building" in err else "other: " + err[:50]] += 1
    args = " ".join(a.extra)
    near_all, needs_market = "--near-all" in args, "--needs-market" in args
    spot, nomarket = 100 * why["spot not allowed"] / max(steps, 1), 100 * why["no marketplace"] / max(steps, 1)
    print("      refused steps by reason, % of all steps: " + ", ".join(f"{k} {100 * v / max(steps, 1):.1f}" for k, v in why.most_common()), flush=True)
    if near_all:
        gone = 100 * why["no allowed spot within reach"] / max(steps, 1)
        check("3a no build is refused for its spot", spot < 1.0,
              f"{spot:.2f}% of {steps} steps; another {gone:.2f}% found no allowed ground within reach, "
              f"a real limit such as stone that is used up (a repeating rule counts each time)")
    if "--no-waits" in args:
        check("3c no lane ever waits", waits == 0, f"{waits} waits in the lanes of {len(log)} games")
    if needs_market:
        check("3b few market orders without a marketplace", nomarket < 0.7, f"{nomarket:.2f}% of steps (what is left: a lane's order before it stood, and timed orders that waited too long)")
    # 4: a child whose changes are all new timed steps from tick T on has its parent's town before T
    for e in log:
        if e["ops"] and all(o in ("late_timed", "late_run") for o in e["ops"]) and e["parent"] in by and e["id"] in town and e["parent"] in town:
            old = {json.dumps(x) for x in by[e["parent"]]["genome"].get("timed", [])}
            new = [x[0] for x in e["genome"].get("timed", []) if json.dumps(x) not in old]
            if not new:
                continue
            late_n += 1
            before = [t for t in town[e["id"]] if t < min(new)]
            if all(town[e["id"]][t] == town[e["parent"]].get(t) for t in before):
                late_ok += 1
            else:
                late_bad.append(e["id"])
    check("4 a late child is its parent until its tick", late_n >= 5 and not late_bad, f"{late_ok} of {late_n} children (different: {late_bad[:8]})")
    # 5
    check("5 the resume went on from the log", [e["id"] for e in log] == list(range(len(log))) and f"resumed {first}" in text.replace(",", ""),
          f"ids 0..{len(log) - 1} without a gap; '{(re.findall(r'resumed [^\\n]*', text) or ['no resume line'])[0][:60]}'")
    # 6
    bad = [e["id"] for e in log if e["score"][0] != S.value(e["score"][1], e["score"][2])]
    check("6 the logged score is the score rule", not bad, f"{len(bad)} games off")
    print(f"      speed: {len(log) / secs * 60:.0f} games a minute on {len(a.pids)} windows (with the extra second plays)", flush=True)
    print("\n" + ("PASS: the long run may start" if all(checks) else "FAIL: do not start the long run"), flush=True)
    sys.exit(0 if all(checks) else 1)


if __name__ == "__main__":
    main()
