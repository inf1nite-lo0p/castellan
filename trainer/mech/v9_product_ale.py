"""Ale: does the agent's ale input (popularity report: ale_coverage = clamp(inns*3000/people, 0,
100) with inns = player block +0x2A54, people = +0x2AB0; points 2/4/6/8 at 25/50/75/100) equal
what the game applies to popularity?

The game moves popularity (block +0x990, `snapshot economy` -> popularity.exact) on every tick
t % 200 == 0 by 25 * total (population.md). A snapshot at every such tick gives P(t) and the
report's factors at t. Per step: residual = P(t) - clamp(P(t-200) + 25 * total(t), 0, 10000);
when not at a limit, the game's own ale points = dP/25 - (total - ale). These are compared with
the report's ale points and coverage. `detail` gives each inn's workers, sleep and drink, to see
what +0x2A54 counts.

    python3 -m mech.v9_product_ale GAME_ID [until] [extra steps as "tick:cmd" ...]
    python3 -m mech.v9_product_ale lab [until] ...    (no recorded plan: only the extras)
GAME_ID is an econ8 game id (runs/train/econ8/games.jsonl, last 400 lines searched).
"""
import json
import os
import subprocess
import sys

from mech.lab import Lab
from shctrain.genome import command

PID = 9716
D = os.environ.get("SHC_DATA", "/home/inf1nite-lo0p/inf1nite-lo0p/shc")
OUT = "/tmp/claude-1000/s/882669978045/scratchpad"


def recorded(gid):
    tail = subprocess.run(["tail", "-n", "400", f"{D}/runs/train/econ8/games.jsonl"], capture_output=True, text=True).stdout
    for line in tail.splitlines():
        g = json.loads(line)
        if str(g["id"]) == str(gid):
            return g
    raise SystemExit(f"game {gid} not in the last 400")


def step_of(t):
    return t // 200 * 200


def analyse(snaps):
    rows, prev = [], None
    for s in snaps:
        if s["tick"] % 200 or "economy" not in s:
            continue
        e = s["economy"]
        P = e["popularity"]["exact"]
        pop = s["popularity"]
        inns = [d for d in s.get("detail", []) if (d.get("kind") if isinstance(d, dict) else d[0]) == 22]
        row = dict(t=s["tick"], P=P, people=pop["people"], inns_serving=pop["inns_serving"], cov=pop["ale_coverage"],
                   ale=pop["ale"], total=pop["total"], ale_stock=s["state"]["stock"]["ale"], inns=inns)
        if prev is not None and pop["people"] > 0:
            pred = max(0, min(10000, prev["P"] + 25 * pop["total"]))
            row["resid"] = P - pred
            if 0 < P < 10000 and 0 < prev["P"] + 25 * pop["total"] < 10000:
                row["game_ale"] = (P - prev["P"]) / 25 - (pop["total"] - pop["ale"])
        rows.append(row)
        prev = row
    return rows


def main():
    gid = sys.argv[1]
    until = int(sys.argv[2]) if len(sys.argv) > 2 else 24000
    extras = [(int(a.split(":", 1)[0]), a.split(":", 1)[1]) for a in sys.argv[3:]]
    steps, seed = [], 1181
    if gid != "lab":
        g = recorded(gid)
        seed = g["seed"]
        drop = os.environ.get("DROP", "").split(",")
        steps = [(t, command(s)) for t, s in g["genome"]["timed"] if t <= until
                 and not (os.environ.get("BOUNCE") and s[0] == "tax") and not any(d and command(s).startswith(d) for d in drop)]
    steps += extras
    steps += [(t, "snapshot economy detail") for t in range(200, until + 1, 200)]
    lab = Lab(PID)
    if os.environ.get("BOUNCE"):
        # Keep popularity off its limits: tax 2 (+5) below 60, tax 11 (-24) at 80 and up.
        lo, hi = (int(x) for x in os.environ["BOUNCE"].split(","))
        rules = [f"rule #1 every 100 when popularity_exact below {lo} do tax 2", f"rule #2 every 100 when popularity_exact {hi} do tax 11"]
        many = lab.many
        lab.many = lambda cmds: many(rules + cmds)[len(rules):] if cmds and cmds[0].startswith("at 1 speed") else many(cmds)
    run = lab.game(steps, until=until, seed=seed)
    failed = [(r["tick"], r["cmd"], r.get("error")) for r in run.failed]
    rows = analyse(run.snaps)
    name = f"{OUT}/v9_ale_{gid}_{len(extras)}.json"
    json.dump({"gid": gid, "extras": extras, "failed": failed, "rows": rows}, open(name, "w"))
    bad = [r for r in rows if r.get("resid")]
    withale = [r for r in rows if "game_ale" in r]
    mism = [r for r in withale if r["game_ale"] != r["ale"]]
    print("failed steps", len(failed), failed[:8])
    print("rule firings", sum(1 for r in run.results if "rule" in r))
    print(f"steps {len(rows)}; residual != 0: {len(bad)}; ale checkable: {len(withale)}; game ale != report ale: {len(mism)}")
    print("ale points seen (report):", sorted({r['ale'] for r in rows}), "coverage range", min(r['cov'] for r in rows), max(r['cov'] for r in rows))
    for r in rows:
        if r["inns"] or r.get("resid") or r["ale"]:
            print(r["t"], "P", r["P"], "people", r["people"], "serving", r["inns_serving"], "cov", r["cov"], "ale", r["ale"],
                  "game_ale", r.get("game_ale"), "resid", r.get("resid"), "ale_stock", r["ale_stock"],
                  "inns", [(d.get("workers"), d.get("asleep"), d.get("drink")) if isinstance(d, dict) else d[:9] for d in r["inns"]])
    print("saved", name)


if __name__ == "__main__":
    main()
