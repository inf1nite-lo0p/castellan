"""Which logged games of a run took a different decision at tick 0 than a fresh game would, because a
rule or lane wait looked (when the plan was armed, before the first tick) at the agent's books
left over from the window's previous game (determinism.md, round two). Their logged results
depend on what the window played before and cannot be replayed with the fixed agent.

    python3 mech/det2_tainted.py RUN [OUT.json]

A rule on a book-based condition looks first at tick 0. The fixed agent sees 0 there; the logged
game saw `first` (its first firing's first look) or, when it did not fire at tick 0, some value
that did not satisfy the condition. Tainted when the decision at tick 0 differs:
  at least N / below N: logged fired at tick 0 != (0 satisfies it)
  up / down N: the base was the left-over value (first != 0), when it fired at all
A lane's wait at the head of its lane at tick 0 is judged the same way."""
import gzip
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BOOK = {"eaten_month", "eaten_last", "ale_month", "ale_last", "drink_month", "tax_last", "popularity_change",
        "events", "idle_longest", "on_break", "jobs_filled", "peasants_hired"}
COND = re.compile(r"when (\S+)(?: (below|up|down|still))? (-?\d+)")


def holds(mode, v, n):
    return {None: v >= n, "below": v < n}.get(mode)


def judge(genome, saws):
    from shctrain import genome as G
    cmds = G.commands(genome)
    why = []
    rules = {}
    for c in cmds:
        m = re.search(r"rule #(\d+) .*?" + COND.pattern, c.split(" do ")[0])
        if m and m.group(2) in BOOK:
            rules[int(m.group(1))] = (m.group(2), m.group(3), int(m.group(4)))
    first_fire = {}
    for s in saws or []:
        if s[3] is not None and s[3] not in first_fire:
            first_fire[s[3]] = s
    for rid, (what, mode, n) in rules.items():
        s = first_fire.get(rid)
        fired0 = bool(s) and s[0] == 0
        if mode in (None, "below"):
            if fired0 != holds(mode, 0, n):
                why.append(f"rule {rid} {what} {mode or 'atleast'} {n}: logged fired at 0 = {fired0}" + (f" (saw {s[4]})" if s else ""))
        elif s and s[5] not in (0, None):
            why.append(f"rule {rid} {what} {mode} {n}: base {s[5]}")
    return why


def main():
    run = sys.argv[1]
    games = {}
    from shctrain import search
    for g in search.log_lines(os.path.join(run, "games.jsonl")):
        games[g["id"]] = g["genome"]
    tainted, n = {}, 0
    with gzip.open(os.path.join(run, "frames.jsonl.gz"), "rt") as f:
        for line in f:
            try:
                d = json.loads(line)
            except ValueError:
                continue
            if d.get("id") not in games:
                continue
            n += 1
            w = judge(games[d["id"]], d.get("saws"))
            if w:
                tainted[d["id"]] = w
    print(f"{n} games; {len(tainted)} decided differently at tick 0 from a fresh game")
    for name in ("bad", "verified"):
        p = os.path.join(run, f"{name}.json")
        if os.path.exists(p):
            ids = set(json.load(open(p)))
            t = ids & set(tainted)
            print(f"  {name}: {len(ids)}, tainted {len(t)}; not tainted: {sorted(ids - t) if name == 'bad' else len(ids - t)}")
    if len(sys.argv) > 2:
        json.dump({str(k): v for k, v in sorted(tainted.items())}, open(sys.argv[2], "w"), indent=0)


if __name__ == "__main__":
    main()
