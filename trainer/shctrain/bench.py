"""The standard short test: is one search better than another?

Each variant of the search is run with the same seeds, the same number of windows and the same
amount of game time, and the runs are compared at equal game time, variant against variant,
over the seeds. One run against one run can differ by luck; the table shows each seed, so a
difference that holds in every seed can be told from one that does not.

Game time is counted in whole games (24,000 ticks): the staged search plays many short games,
and five games to tick 4,800 cost what one whole game costs. Only whole games have a score.

    python3 -m shctrain.bench run T1 --variants base late staged --seeds 11 23 37 \\
        --pids ... --per 3 --cost 2000
    python3 -m shctrain.bench compare T1                 # runs T1-VARIANT-sSEED
    python3 -m shctrain.bench compare b1-base b1-late s1-staged     # or any runs by name

What is compared, at each mark of game time (whole games only):
  best     the best score so far
  top10    the mean of the ten best scores so far, from ten different kinds of town
  people   the most people at the end of a game so far
  kinds    different kinds of town so far, on the plain search's key (search.cell_of) for every
           variant, whatever key the variant itself keeps its towns by
"""
import argparse
import glob
import os
import re
import subprocess
import sys
import time

from . import search as S
from .evaluator import END

# name -> (module, its extra arguments). A new variant of the search gets a line here.
VARIANTS = {
    "plain": ("shctrain.search", ["--plain"]),        # the search as the run econ3 had it
    "base": ("shctrain.search", ["--no-late"]),
    "late": ("shctrain.search", []),
    "nearall": ("shctrain.search", ["--near-all", "40", "--needs-market", "--no-waits", "--no-twins"]),
    "home": ("shctrain.search", ["--near-all", "40", "--needs-market", "--no-waits", "--no-twins", "--home", "100"]),   # nearall, and spots only in his own corner   # late, and no refused spots, no orders without a marketplace
    "staged": ("shctrain.staged", []),
}
MARKS = (100, 250, 500, 1000, 1500, 2000, 3000, 5000, 7500, 10000)


def curve(name, marks=MARKS):
    """{mark: (best, top10, people, kinds)} for a run, and the game time it has played."""
    path = os.path.join(S.RUNS, name, "games.jsonl")
    cost, out, cells, people, todo = 0.0, {}, {}, 0, list(marks)
    for e in S.log_lines(path):
        end = e.get("end", END)
        cost += end / END
        if end == END:
            gold, ppl = e["score"][-2:]         # (older logs: [gold, people]; the score by today's rule either way)
            v, c = S.value(gold, ppl), S.cell_of(e["summary"])
            if v > cells.get(c, -1):
                cells[c] = v
            people = max(people, ppl)
        while todo and cost >= todo[0]:
            top = sorted(cells.values(), reverse=True)
            out[todo.pop(0)] = (top[0] if top else 0.0, round(sum(top[:10]) / max(len(top[:10]), 1), 2), people, len(cells))
    return out, cost


def compare(names):
    runs = []
    for n in names:
        found = sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob(os.path.join(S.RUNS, n + "-*-s*", "games.jsonl")))
        runs += found or [n]
    groups = {}
    for r in runs:
        m = re.match(r"(.*)-s(\d+)$", r)
        variant, seed = (m.group(1), m.group(2)) if m else (r, "-")
        c, cost = curve(r)
        groups.setdefault(variant, {})[seed] = c
        print(f"{r}: game time of {cost:.0f} whole games played")
    marks = [m for m in MARKS if any(m in c for g in groups.values() for c in g.values())]
    if not marks:
        print("no mark of game time reached yet:", MARKS[0], "is the first")
        return
    seeds = sorted({s for g in groups.values() for s in g})
    for i, what in enumerate(("best", "top10", "people", "kinds")):
        w = 14 + (6 * len(seeds) if len(seeds) > 1 else 0)
        print(f"\n{what:<18}" + "".join(str(m).rjust(w) for m in marks))
        for v, g in groups.items():
            row = f"  {v:<16}"[:18]
            for m in marks:
                vals = [g[s][m][i] for s in seeds if s in g and m in g[s]]
                if not vals:
                    row += "-".rjust(14)
                    continue
                each = " ".join(f"{x:g}" for x in vals)
                row += f"{sum(vals) / len(vals):.1f} ({each})".rjust(14 + 6 * len(seeds)) if len(vals) > 1 else f"{vals[0]:>14g}"
            print(row)
    # Does one variant lead in every seed? (only said when there are seeds to say it with)
    full = [m for m in marks if all(m in c for g in groups.values() for c in g.values())]
    if not full:
        return
    last, vs = full[-1], list(groups)
    if len(seeds) > 1:
        print(f"\nat game time {last}, by best score:")
        for a in vs:
            for b in vs:
                if a < b:
                    both = [s for s in seeds if s in groups[a] and s in groups[b]]
                    wins = sum(groups[a][s][last][0] > groups[b][s][last][0] for s in both)
                    print(f"  {a} above {b} in {wins} of {len(both)} seeds")
    else:
        print("\none run of each: a gap may be luck; use `bench run` with --seeds for a result")


def run(a):
    jobs = [(v, s) for s in a.seeds for v in a.variants]
    free, live = list(a.pids), {}
    while jobs or live:
        while jobs and len(free) >= a.per:
            v, s = jobs.pop(0)
            pids, free = free[:a.per], free[a.per:]
            mod, extra = VARIANTS[v]
            name = f"{a.name}-{v}-s{s}"
            amount = ["--cost", str(a.cost)] if mod.endswith("staged") else ["--games", str(a.cost)]
            cmd = [sys.executable, "-m", mod, name, "--pids", *map(str, pids), "--seed", str(s), *amount, *extra]
            log = open(os.path.join(S.RUNS, name + ".log"), "w")
            live[subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT)] = (name, pids)
            print(time.strftime("%H:%M"), "started", name, "on", pids, flush=True)
            time.sleep(5)       # (not all at the same instant)
        time.sleep(20)
        for p in [p for p in live if p.poll() is not None]:
            name, pids = live.pop(p)
            free += pids
            print(time.strftime("%H:%M"), "finished", name, f"(exit {p.returncode})", flush=True)
    compare([a.name])


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="what", required=True)
    r = sub.add_parser("run")
    r.add_argument("name")
    r.add_argument("--variants", nargs="+", required=True, choices=sorted(VARIANTS))
    r.add_argument("--seeds", type=int, nargs="+", default=[11, 23, 37])
    r.add_argument("--pids", type=int, nargs="+", required=True)
    r.add_argument("--per", type=int, default=3, help="windows for each run")
    r.add_argument("--cost", type=int, default=2000, help="game time for each run, in whole games")
    c = sub.add_parser("compare")
    c.add_argument("names", nargs="+")
    a = ap.parse_args()
    run(a) if a.what == "run" else compare(a.names)


if __name__ == "__main__":
    main()
