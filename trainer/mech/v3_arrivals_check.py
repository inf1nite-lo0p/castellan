"""Validate the arrival counter (player block +0x99C) against the people changes of real games.

A game is played at a modest speed with a state snapshot every tick (exact people / housing per
tick); meanwhile the counter, popularity, housing and people are peeked as fast as the agent
answers. From the first clean reading after each people change, the next arrival or departure is
predicted with the rule and compared with the snapshots.

Rule (raw units, 2 per point of population.md section 3):
  each tick R += 2 * RATE[P // 500] (P = block +0x990, 1/100 points)
  R >= 4000: if there is room (people < housing and idle peasants < 24), a peasant comes and
             R = 2000 (the snapshot people count rises one tick later); else R = 4000
  R <= 0:    if people > 4, the oldest leaves (people drop 34 ticks later in the snapshots) and
             R = 2000; else R = 0

    python3 -m mech.v3_arrivals_check PID lab|econ8 [N] [UNTIL] [SPEED]
"""
import json
import subprocess
import sys
import time

from mech.lab import Lab, Run
from mech.v3_arrivals_start import start
from mech.v3_arrivals_watch import CMD
from shcbot import man

D = "/home/inf1nite-lo0p/inf1nite-lo0p/shc"
OUT = "/tmp/claude-1000/s/882669978045/scratchpad"
RATE2 = [-8, -6, -5, -4, -3, -3, -2, -2, -1, -1, 10, 12, 14, 16, 20, 24, 28, 32, 36, 40, 40]


def rate(P):
    return RATE2[max(0, min(20, P // 500))]


def play(pid, steps, seed, until, speed):
    steps = list(steps) + [(t, "snapshot campfire") for t in range(2, until + 1)]
    start(pid, speed, until, seed, steps)
    polls, last = [], None
    t0 = time.time()
    while time.time() - t0 < 900:
        r = man.call(f"agent {pid} {CMD}", 20)
        if r.get("ok"):
            v = r["values"]
            if v != last:
                polls.append(v)
                last = v
            if 2 <= v[0] and v[0] >= until:
                break
    lab = Lab(pid)
    while lab.a("plan")["pending"]:
        time.sleep(0.1)
    run = Run(lab.a("results 0 10000000")["results"])
    snaps = {s["tick"]: (s["state"]["people"], s["state"]["housing"], s.get("campfire", {}).get("ready", 0) + s.get("campfire", {}).get("coming", 0)) for s in run.snaps}
    return polls, snaps, run


def analyse(polls, snaps, P_of):
    """P_of(t): the popularity in force for tick t's counter step."""
    ticks = sorted(snaps)
    events = []                     # (tick, +1/-1) people changes in the snapshots
    for a, b in zip(ticks, ticks[1:]):
        d = snaps[b][0] - snaps[a][0]
        if d:
            events.append((b, d))
    # clean readings: consistent housing/people with the snapshot of that tick, not mid-update
    clean = [v for v in polls if v[0] in snaps and v[5] and v[6] and 0 <= v[2] <= 4000 and v[0] == v[-1]]
    rows = []
    for i, (e, d) in enumerate(events):
        prev = events[i - 1][0] if i else 0
        base = [v for v in clean if prev + 1 < v[0] < e - 1]
        if not base:
            rows.append({"event": e, "d": d, "pred": None})
            continue
        t, R = base[0][0], base[0][2]
        pred = kind = None
        pend = None
        u = t
        while u < e + 3000:
            u += 1
            people, housing, idle = snaps.get(u - 1, (None, None, None))
            if people is None:
                break
            P = P_of(u)
            if P is None:
                pred, kind = None, "noP"
                break
            R += rate(P)
            if R >= 4000:
                if people < housing and idle < 24:
                    pred, kind = u + 1, +1
                    break
                R = 4000
            elif R <= 0:
                if people > 4:
                    pred, kind = u + 34, -1
                    break
                R = 0
        rows.append({"event": e, "d": d, "from": t, "R0": base[0][2], "pred": pred, "kind": kind})
    return events, rows


def econ8_games(n):
    tail = subprocess.run(["tail", "-n", str(n * 12), f"{D}/runs/train/econ8/games.jsonl"], capture_output=True, text=True).stdout.splitlines()
    rows = [json.loads(l) for l in tail]
    rows = [r for r in rows if not r.get("branch")]
    step = max(1, len(rows) // n)
    return rows[::step][:n]


def p_table(polls, snaps):
    """block (t // 200) -> P read inside it (not on its first tick)."""
    out = {}
    for v in polls:
        if v[0] in snaps and v[5] and v[6] and v[0] == v[-1] and v[0] % 200 not in (0, 199):
            out.setdefault(v[0] // 200, v[1])
    return out


def score(events, rows):
    ok = sum(1 for r in rows if r["pred"] == r["event"] and r["kind"] == r["d"])
    have = sum(1 for r in rows if r["pred"] is not None)
    return ok, have


def check(polls, snaps, name):
    pt = p_table(polls, snaps)
    res = {}
    for mode in ("new", "old"):
        def P_of(u, mode=mode):
            k = u // 200
            if mode == "old" and u % 200 == 0:
                k -= 1
            return pt.get(k)
        events, rows = analyse(polls, snaps, P_of)
        res[mode] = (score(events, rows), rows)
    (ok_n, have_n), rows_n = res["new"]
    (ok_o, have_o), rows_o = res["old"]
    print(f"{name}: events {len(rows_n)} predicted-with-a-reading {have_n}: exact (P new at t%200==0) {ok_n}, (P old) {ok_o}", flush=True)
    return res


HUTS = [(300 + i, f"build 51 {128 + 4 * i} {264 + 4 * i} near 25") for i in range(4)]
LAB = {
    "L1": (1181, [(300, "build 54 209 325"), (302, "build 54 213 325"), (1000, "tax 11"), (1001, "rations 0"), (3400, "tax 1")]),
    "L2": (77, [(300 + i, f"build 54 {209 + 4 * i} 325") for i in range(4)] + [(600, "tax 8"), (2600, "tax 3"), (3400, "tax 9")]),
    "L3": (1087535668, [(100, "tax 11"), (101, "rations 0"), (2500, "tax 1")]),
    "L4": (5, HUTS + [(310 + i, f"build 54 {209 + 4 * i} 325 near 10") for i in range(4)] + [(400, "tax 6"), (2000, "tax 2")]),
    "L5": (9, [(2000, "build 54 209 325"), (3000, "tax 10")]),
    "L6": (31, HUTS + [(320 + i, f"build 54 {209 + 4 * i} 325 near 10") for i in range(3)] + [(800, "tax 7"), (1700, "tax 5"), (2900, "tax 10"), (3700, "tax 1")]),
}


def main():
    pid, which = int(sys.argv[1]), sys.argv[2]
    n = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    until = int(sys.argv[4]) if len(sys.argv) > 4 else 5000
    speed = int(sys.argv[5]) if len(sys.argv) > 5 else 300
    from shctrain import genome as G
    games = []
    if which == "econ8":
        for r in econ8_games(n):
            games.append((f"econ8-{r['id']}", r["seed"], [(t, G.command(s)) for t, s in r["genome"]["timed"] if t <= until]))
    else:
        for k in which.split(","):
            games.append((k, LAB[k][0], LAB[k][1]))
    for name, seed, steps in games:
        polls, snaps, run = play(pid, steps, seed, until, speed)
        res = check(polls, snaps, name)
        json.dump({"polls": polls, "snaps": snaps, "failed": [f["cmd"] for f in run.failed],
                   "rows_new": res["new"][1], "rows_old": res["old"][1]}, open(f"{OUT}/v3_{name}.json", "w"))
        for r in res["new"][1]:
            if r["pred"] != r["event"] or r["kind"] != r["d"]:
                print("   miss", r, flush=True)


if __name__ == "__main__":
    main()
