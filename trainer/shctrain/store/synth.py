"""Synthetic runs in today's log format (games.jsonl + frames.jsonl.gz, as search.record writes
them), sized like a grown town, for tests and measurements. No game is played.

    python3 -m shctrain.store.synth DIR N [--buildings 120] [--units 300] [--seed 0]

Row formats are the agent's (see schema.ROW_TABLES); values are made up but move the way the real
ones do (counters only rise, units walk), so compression is not flattered by noise or by zeros.
"""
import argparse
import gzip
import json
import os
import random

TICKS = list(range(2400, 24001, 2400))
GOODS = ["wood", "hops", "stone", "iron", "pitch", "wheat", "bread", "cheese", "meat", "apples", "ale", "gold",
         "flour", "bows", "crossbows", "spears", "pikes", "maces", "swords", "leather_armor", "metal_armor"]
# (genome type, building record kind, good it delivers, input it takes)
KINDS = [(51, 3, "wood", ""), (56, 20, "stone", ""), (70, 30, "wheat", ""), (72, 32, "apples", ""),
         (73, 33, "cheese", ""), (74, 34, "flour", "wheat"), (75, 17, "bread", "flour"), (71, 31, "hops", ""),
         (76, 18, "ale", "hops"), (90, 5, "iron", ""), (78, 7, "meat", ""), (92, 22, "", "ale")]
MONTH_COLUMNS = ("tick people popularity eaten ale_to_inns drink_used tax idle ale_coverage food tax_pts crowding "
                 "fear religion ale_pts total")
TIMELINE_COLUMNS = "type kind x y ordered placed stands assigned arrived delivered gone"
OPS = ["add", "remove", "move", "swap", "retime", "add_same_near", "tax", "rations", "market", "wait", "sleep"]


def game(rng, gid, parent, nb, nu, t):
    sites = [(rng.choice(KINDS), rng.randrange(40, 330), rng.randrange(40, 380)) for _ in range(nb)]
    sites.sort(key=lambda s: (s[0][1], s[1], s[2]))
    lanes = [[] for _ in range(4)]
    for (ty, kind, good, inp), x, y in sites:
        lanes[rng.randrange(4)].append(["build", ty, x, y])
    for li in range(4):
        lanes[li].insert(rng.randrange(len(lanes[li]) + 1), ["wait", rng.choice(["wood", "people", "gold"]), rng.randrange(10, 200)])
    for li in range(2):
        lanes[li].append(["build", 52, rng.randrange(150, 250), rng.randrange(150, 250)])     # stockpiles
    lanes[0].insert(0, ["tax", rng.randrange(12)])
    genome = {"lanes": lanes, "timed": [[rng.randrange(1, 24000), ["market", "sell", "wood", rng.randrange(1, 5)]]]}
    # The town through the game.
    checks, frames = {}, {}
    work = {(k[1], x, y): [0, 0, 0, 0, 0, 0, 0, 0] for k, x, y in sites}   # delivered trips first last taken looks walking waiting/tiles
    stock = {g: 0 for g in GOODS}
    stock.update(wood=150, stone=150, hops=20, iron=25, pitch=48, wheat=25, bread=200, ale=10, gold=3000)
    led = {}
    gold = 3000
    people = 10
    units = [[1000 + i, rng.choice([3, 4, 15, 21, 25, 30]), rng.randrange(40, 330), rng.randrange(40, 380)] for i in range(nu)]
    for t in TICKS:
        people = min(300, people + rng.randrange(0, 30))
        gold = max(0, gold + rng.randrange(-400, 900))
        works, detail, legs = [], [], []
        for (k, good, inp), x, y in [(s[0][1:], s[1], s[2]) for s in sites]:
            w = work[(k, x, y)]
            if good and rng.random() < 0.7:
                d = rng.randrange(1, 12)
                w[0] += d
                w[1] += max(1, d // 2)
                w[2] = w[2] or t - rng.randrange(2400)
                w[3] = t - rng.randrange(200)
            if inp:
                w[4] += rng.randrange(0, 6)
            w[5] += 300
            w[6] += rng.randrange(100, 280)
            w[7] += rng.randrange(0, 40)
            tiles = w[6] // 3
            works.append([k, x, y, good if w[0] else "", w[0], w[1], w[2], w[3], inp, w[4], w[5], w[6], w[7], tiles])
            detail.append([k, x, y, 1, rng.choice([0, 0, 0, 1]), rng.choice([0, 1]), rng.randrange(0, 400), 0,
                           rng.choice([0, 0, 1]), 0, 0, rng.randrange(0, 9), w[0], w[1],
                           {good: rng.randrange(1, 4)} if good and rng.random() < 0.3 else {}])
            legs.append([k, x, y, w[5], w[6], w[6] // 2, w[7], w[5] // 20, tiles])
        workers = []
        for u in units:
            u[2] = min(399, max(0, u[2] + rng.randrange(-3, 4)))
            u[3] = min(399, max(0, u[3] + rng.randrange(-3, 4)))
            s = rng.choice(sites)
            workers.append([u[0], u[1], u[2], u[3], u[2] + rng.randrange(-2, 3), u[3] + rng.randrange(-2, 3),
                            s[0][1], s[1], s[2], rng.choice([0, 0, 0, 1, 8]), rng.randrange(0, 12), rng.choice([0, 2]),
                            s[0][1], s[1], s[2], u[2], u[3]])
        for g in GOODS:
            if g != "gold" and rng.random() < 0.5:
                stock[g] = max(0, stock[g] + rng.randrange(-20, 30))
        stock["gold"] = gold
        for g in ("wood", "stone", "wheat", "bread", "apples", "cheese", "hops", "ale", "gold", "flour"):
            e = led.setdefault(g, {"start": stock[g], "made": 0, "bought": 0, "sold": 0, "built": 0, "used": 0, "refunded": 0})
            e["made"] += rng.randrange(0, 40)
            e["used"] += rng.randrange(0, 20)
            if rng.random() < 0.2:
                e["sold"] += rng.randrange(1, 20)
        pop = {"food": rng.randrange(-8, 9), "tax": rng.randrange(-8, 9), "crowding": 0, "fear": 0, "religion": 0,
               "ale": rng.choice([0, 0, 2, 4])}
        idle = [[s[0][1], s[1], s[2]] for s in rng.sample(sites, 3)]
        checks[str(t)] = {"gold": gold, "people": people, "housing": people + rng.randrange(0, 20), "stock": dict(stock),
                          "idle": idle, "ledger": json.loads(json.dumps(led)), "work_speed": 100, "popularity": pop}
        months = [[m * 800, min(300, 10 + m * 8), rng.randrange(-20, 60), rng.randrange(0, 40), rng.randrange(0, 5),
                   rng.randrange(0, 900), rng.randrange(0, 200), rng.randrange(0, 24), round(rng.random(), 2)]
                  + [rng.randrange(-8, 9) for _ in range(7)] for m in range(1, t // 800 + 1)]
        economy = {"now": {"food": pop["food"], "people": people}, "columns": MONTH_COLUMNS, "months": months,
                   "popularity": {"now": pop, "month_ago": None, "three_months_ago": None, "exact": 55, "change_last_month": 1},
                   "inns": [[100, 120, rng.randrange(0, 900), t // 10, t // 9]]}
        campfire = {"idle": rng.randrange(0, 24), "longest": rng.randrange(0, 900),
                    "waited": {"count": 10, "mean": 120.5, "max": 400, "total": 1205},
                    "histogram": [[100, rng.randrange(9)], [400, rng.randrange(9)], [None, rng.randrange(3)]], "left": 0,
                    "jobs_filled": {"count": 5, "mean": 60.0, "max": 100, "total": 300},
                    "open": [[s[0][1], s[1], s[2], 1, t - 100] for s in sites[:2]]}
        things = {"fear": {"good": 0, "bad": 0}, "on_break": rng.randrange(5),
                  "buildings": [[s[0][1], s[1], s[2], 300, rng.randrange(9), rng.randrange(9), 0, 0, rng.randrange(3),
                                 rng.randrange(60)] for s in sites],
                  "visits": [[s[0][1], s[1], s[2], 66, s[1] + 2, s[2] + 2, rng.randrange(9), rng.randrange(3)] for s in sites[:5]]}
        nature = {"columns": "series: ...", "trees_standing": 900 - t // 40, "trees_being_cut": 3, "trees_felled": t // 40,
                  "trees_near": 40, "animals": 0, "animal_kinds": [],
                  "huts": [[s[1], s[2], rng.randrange(1, 30), rng.randrange(9), rng.randrange(30), rng.randrange(90)]
                           for s in sites if s[0][0] == 51],
                  "animal_list": [[5000 + j, 51, 100 + j, 120, 33] for j in range(4)],
                  "series": [[k, 900 - k // 40, 3, k // 40, 0] for k in range(200, t + 1, 200)]}
        frames[str(t)] = {"works": works, "detail": detail, "workers": workers, "legs": legs,
                          "economy": economy, "campfire": campfire, "things": things, "nature": nature}
    trace = []
    tick = 0
    for li, lane in enumerate(lanes):
        tick = 0
        for s in lane:
            tick += rng.randrange(1, 300)
            cmd = " ".join(str(v) for v in s)
            ok = rng.random() > 0.05
            trace.append([tick, cmd, ok, li, None if ok else "no room here"])
    trace.sort(key=lambda r: r[0])
    score = round(100 * (gold / 13017 * min(people, 300) / 300) ** 0.5, 2)
    summary = {"gold": gold, "people": people, "failed": sum(1 for r in trace if not r[2]), "steps": len(trace), "secs": 2.5,
               "pid": 26968, "checks": {k: [c["gold"], c["people"], c["housing"]] for k, c in checks.items()},
               "stock": {k: v for k, v in stock.items() if v}, "kinds": 12, "peak": max(c["people"] for c in checks.values()),
               "goods": 9}
    last = frames["24000"]["works"]
    line = {"id": gid, "parent": parent, "ops": rng.sample(OPS, rng.randrange(1, 4)), "key": "%016x" % rng.getrandbits(64),
            "score": [score, gold, people], "cell": [people // 10 % 31, people // 10 % 31, summary["peak"] // 10, min(6, gold // 1000)],
            "summary": summary, "refused": [[r[3], r[1]] for r in trace if not r[2]][:5], "genome": genome, "t": t,
            "diag": {"hints": [["food", 2400, 0.5], ["works:taken", 24000, 2.67]], "blocked": [],
                     "ticks": {str(li): [r[0] for r in trace if r[3] == li] for li in range(4)},
                     "works": {"goods": GOODS[:4], "rows": [[r[0], r[1], r[2], r[10], r[11], r[12], r[13], r[4], r[5]] for r in last]},
                     "ledger": {g: [v["start"], v["made"]] for g, v in led.items()}, "speed": [100] * 10},
            "arms": {"random": "no", "op": ["add"], "n": "1", "dir": "no", "hint": [], "cross": "no"},
            "twice": rng.random() < 0.1, "win": {"nth": gid, "wash": False, "prev": None},
            "ran": {str(li): len(lane) for li, lane in enumerate(lanes)}}
    once = {"timeline": {"columns": TIMELINE_COLUMNS,
                         "rows": [[s[0][0], s[0][1], s[1], s[2], 10 * j, 10 * j + 2, 10 * j + 200, 10 * j + 250,
                                   10 * j + 400, rng.choice([0, 10 * j + 900]), 0] for j, s in enumerate(sites)]},
            "events": {"scripted": 3, "pending": 1, "log": [[3000, 1, 2, 3, 4, 1]], "list": [[4, 1, 3, 2, 1], [9, 1, 3, 2, 0]]},
            "prices": [[2, "wood", 20, 5], [3, "hops", 75, 30]], "taxes": [[k, 8 - 2 * k, 0.6 * k] for k in range(12)],
            "traffic": {"ok": True, "looks": 3000, "every": 8, "columns": "x y looks_walking",
                        "rows": [[rng.randrange(400), rng.randrange(400), rng.randrange(1, 50)] for _ in range(300)]}}
    whys = [[r[0], r[1], {"code": "cannot_afford", "short": {"wood": 5}}] for r in trace if not r[2]]
    saws = [[r[0], r[1], r[3], None, rng.randrange(300), rng.randrange(300), 0, rng.randrange(300)]
            for r in trace if r[1].startswith("wait")]
    prints = [[k, "%016x" % rng.getrandbits(64), "%016x" % rng.getrandbits(64), "%016x" % rng.getrandbits(64),
               "%016x" % rng.getrandbits(64) if k % 2400 == 0 else "0"] for k in range(200, 24001, 200)]
    fl = {"id": gid, "checks": checks, "frames": frames, "trace": trace, "once": once, "whys": whys, "saws": saws,
          "prints": prints}
    return line, fl


def write_run(d, n, buildings=120, units=300, seed=0, start=0, cut=None):
    """Write n games to run folder d (appending, like a resumed search). cut: game id after which
    the frames stream is cut off as a crash leaves it (what was not flushed is lost) and a new
    stream begins, as the resumed search does."""
    os.makedirs(d, exist_ok=True)
    rng = random.Random(seed)
    gp, fp = os.path.join(d, "games.jsonl"), os.path.join(d, "frames.jsonl.gz")
    with open(gp, "a") as g:
        fz = gzip.open(fp, "at")
        for i in range(start, start + n):
            line, fl = game(rng, i, rng.randrange(i) if i else None, buildings, units, round(i * 0.5, 1))
            g.write(json.dumps(line, separators=(",", ":")) + "\n")
            fz.write(json.dumps(fl, separators=(",", ":")) + "\n")
            if i % 50 == 0:
                fz.flush()
            if cut is not None and i == cut:
                # A crash: the stream's last bytes never reach the disk and it has no end.
                fz.flush()
                gz = fz.buffer
                gz.flush()
                gz.myfileobj.close()
                gz.fileobj = gz.myfileobj = None        # (so that nothing writes the stream's end)
                with open(fp, "r+b") as f:
                    f.truncate(os.path.getsize(fp) - 30)
                fz = gzip.open(fp, "at")
        fz.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("n", type=int)
    ap.add_argument("--buildings", type=int, default=120)
    ap.add_argument("--units", type=int, default=300)
    ap.add_argument("--seed", type=int, default=0)
    a = ap.parse_args()
    write_run(a.dir, a.n, a.buildings, a.units, a.seed)


if __name__ == "__main__":
    main()
