"""The staged search: a town is built forward in time, a stretch of the game at a time.

Why. The plain search (search.py) changes whole plans and judges each by the end of a 24,000
tick game. Its changes land where a plan's steps are, which is the first minutes; econ2 needed
about 30,000 games before its plans acted throughout the game, and its score flattened while
the number of different towns kept rising.

How. The game is cut into stages (ticks 4,800, 9,600, ... 24,000). Each stage has its own archive
of different towns, told apart and judged by the town at that stage's tick.

* Stage 0 is the plain search with games that stop at the first stage's tick (a fifth of a game).
* A later stage takes towns of the stage before and plays them on to its own tick: first
  unchanged ("carry"), then with changes that cannot act before the earlier stage's tick
  (mutate.late), so the town it starts from stays what it was. Its own archive's towns are
  changed the same way.
* Which earlier towns are played on: half the time the ones picked least, half the time the ones
  whose descendants have done best at the next stage (told by results, not by how they look at
  their own tick: a town that is investing can look poor early).
* A stage is left when it has stopped finding things (the share of its last games that its
  archive kept falls under LOW), or at MAX games; the search then moves to the next stage, and
  after the last one starts over from the first, with every archive kept.

Only the last stage's games are whole games: only they have a score to compare with the plain
search's, and only they go to the training charts. Every game is logged like the plain search's
(games.jsonl, frames.jsonl.gz), with "stage", "end" (the tick it was played to) and "from" (the
town of the stage before that it descends from).

No strategy is given: towns are told apart by people, gold and housing at the stage's tick and
by popularity's monthly change, and which are worth playing on is learned from what came of them.

    python3 -m shctrain.staged NAME --pids ... [--games N] [--hours H] [--resume]
"""
import argparse
import collections
import gzip
import json
import os
import random
import time
from concurrent.futures import FIRST_COMPLETED, wait

from shcbot import man
from . import diagnose as D
from . import genome as G
from . import mutate as M
from . import search as S
from .evaluator import END, NoWindows, Pool, set_role
from .space import Space

STAGES = (4800, 9600, 14400, 19200, END)
MIN, MAX, LOW = 100, 300, 0.08      # games in a stage before it may be left; at most; the kept share under which it is left
N_OPS = [1, 1, 1, 2, 2, 3, 5, 8]


def town(res, tick):
    c = res.checks[tick]
    pop = sum(v or 0 for v in (c.get("popularity") or {}).values())
    return c["gold"], c["people"], c.get("housing") or 0, pop


def cell_of(gold, people, housing, pop):
    return (min(max(people, 0), 300) // 10, min(max(gold, 0) // 1000, 20), min(housing, 400) // 20,
            (min(max(pop, -12), 11) + 12) // 4)


class Staged:
    def __init__(self, name, pool, space, seed=0, resume=False):
        self.name, self.pool, self.space = name, pool, space
        self.dir = os.path.join(S.RUNS, name)
        os.makedirs(self.dir, exist_ok=True)
        self.rng = random.Random(seed)
        self.archives = [{} for _ in STAGES]        # cell -> entry
        self.n, self.seen = 0, set()
        self.stage, self.in_stage, self.sweep = 0, 0, 0
        self.kept = collections.deque(maxlen=150)
        self.best = None
        self.t0 = time.time()
        self.counts = [0] * len(STAGES)
        self.cost = 0.0         # game time played so far, in whole games (a game to tick 4,800 is a fifth)
        log = os.path.join(self.dir, "games.jsonl")
        self.progress = open(os.path.join(str(man.QUEUE), f"train-{name}.csv"), "w")
        self.progress.write("id,time,score,gold,people,peak,got,cells,ops\n")
        if resume and os.path.exists(log):
            for e in S.log_lines(log):
                self.n = max(self.n, e["id"] + 1)
                self.seen.add((e["key"], e["stage"]))
                self.counts[e["stage"]] += 1
                self.cost += e["end"] / END
                got = self.offer(self.entry(e))
                self.stage, self.sweep = e["stage"], e.get("sweep", 0)
                self.note(e, got, 0)
            print(f"resumed {self.n} games, towns per stage {[len(a) for a in self.archives]}, at stage {self.stage}", flush=True)
        elif os.path.exists(log):
            raise SystemExit(f"{log} exists: --resume, or another name")
        if os.path.exists(log) and os.path.getsize(log):
            with open(log, "rb+") as f:
                f.seek(-1, 2)
                if f.read(1) != b"\n":
                    f.write(b"\n")
        self.n0 = self.n        # (games before this start: not part of this start's speed)
        self.log = open(log, "a")
        self.frames = open(os.path.join(self.dir, "frames.jsonl.gz"), "ab")

    # --- the archives ---
    @staticmethod
    def entry(e):
        return {"id": e["id"], "genome": e["genome"], "score": e["score"], "cell": tuple(e["cell"]), "stage": e["stage"],
                "from": e.get("from"), "diag": e.get("diag"), "picked": 0, "kids": None}

    def offer(self, en):
        """Keep the town if it is the best of its kind at its stage: "new", "better" or None. And
        its result is told to the town of the stage before that it came from."""
        k, a = en["stage"], self.archives[en["stage"]]
        if k > 0 and en["from"] is not None:
            for p in self.archives[k - 1].values():
                if p["id"] == en["from"]:
                    p["kids"] = max(p["kids"] or 0, en["score"][0])
        old = a.get(en["cell"])
        if old is not None:
            same = tuple(old["score"]) == tuple(en["score"])
            if tuple(old["score"]) > tuple(en["score"]) or (same and G.size(en["genome"]) >= G.size(old["genome"])):
                return None
            en["picked"], en["kids"] = old["picked"] if same else 0, old["kids"] if same else None
            a[en["cell"]] = en
            return None if same else "better"
        a[en["cell"]] = en
        return "new"

    def pick(self, entries, by_kids=False):
        entries = list(entries)
        if by_kids and self.rng.random() < 0.5:
            entries.sort(key=lambda e: float("inf") if e["kids"] is None else e["kids"], reverse=True)
            entries = entries[:max(3, len(entries) // 4)]
        e = self.rng.choices(entries, [1 / (1 + x["picked"]) ** 0.5 for x in entries])[0]
        e["picked"] += 1
        return e

    # --- children ---
    def child(self, k):
        """(genome, ops, parent id, the stage-before town it descends from)."""
        rng, sp = self.rng, self.space
        if k == 0:
            a = self.archives[0]
            if len(a) < 3 or rng.random() < 0.03:
                return M.random_genome(rng, sp), ["random"], None, None
            p = self.pick(a.values())
            g, ops = G.copy(p["genome"]), []
            if p.get("diag") and rng.random() < 0.5:
                diag = p["diag"]
                for _ in range(rng.choice([1, 1, 2, 3])):
                    what = D.directed(rng, sp, g, diag)
                    if what:
                        ops.append("aim_" + what)
                    diag = dict(diag, blocked=[])
            if len(a) > 1 and rng.random() < 0.12:
                g = M.cross(rng, g, self.pick(a.values())["genome"])
                ops.append("cross")
            names = list(M.OPS)
            for _ in range(rng.choice(N_OPS)):
                name = rng.choice(names)
                if M.OPS[name](rng, sp, g):
                    ops.append(name)
            return M.fix(g, sp), ops, p["id"], None
        before, here = self.archives[k - 1], self.archives[k]
        # A town of the stage before that has not been played on yet goes first, unchanged.
        fresh = [e for e in before.values() if not e.get("carried")]
        if fresh and (not here or rng.random() < 0.5):
            p = self.pick(fresh, by_kids=False)
            p["carried"] = True
            return G.copy(p["genome"]), ["carry"], p["id"], p["id"]
        if here and (not before or rng.random() < 0.5):
            p = self.pick(here.values())
            root = p["from"]
        else:
            p = self.pick(before.values(), by_kids=True)
            root = p["id"]
        g, ops = G.copy(p["genome"]), []
        for _ in range(rng.choice(N_OPS)):
            name = M.late(rng, sp, g, STAGES[k - 1])
            if name:
                ops.append(name)
        return M.fix(g, sp), ops, p["id"], root

    def next_child(self, k):
        for _ in range(100):
            g, ops, parent, root = self.child(k)
            key = G.key(g)
            if ops and (key, k) not in self.seen:
                self.seen.add((key, k))
                return g, ops, parent, root, key
        g = M.random_genome(self.rng, self.space)
        return g, ["random"], None, None, G.key(g)

    # --- results ---
    def note(self, e, got, now):
        if e["end"] != END:
            return
        s = e["score"]
        self.progress.write(f"{e['id']},{int(now)},{s[0]},{s[1]},{s[2]},{e['summary'].get('peak', s[2])},"
                            f"{ {'new': 2, 'better': 1}.get(got, 0)},{len(self.archives[-1])},{'|'.join(e['ops'])}\n")
        if now:
            self.progress.flush()

    def record(self, job, res):
        g, ops, parent, root, key, k = job
        tick = STAGES[k]
        gold, people, housing, pop = town(res, tick)
        s = S.Search.summary(res)
        e = {"id": self.n, "parent": parent, "ops": ops, "key": key, "score": [S.value(gold, people), gold, people],
             "cell": list(cell_of(gold, people, housing, pop)), "stage": k, "end": tick, "from": root, "sweep": self.sweep,
             "summary": s, "refused": [[lane, cmd] for _, cmd, ok, lane, _ in res.trace if not ok and lane is not None and not cmd.startswith("wait")],
             "genome": g, "t": round(time.time() - self.t0, 1), "diag": D.diagnose(res, self.space),
             "win": getattr(res, "win", None), "ran": {str(li): len(t) for li, t in res.lane_ticks.items()}}
        self.n += 1
        self.counts[k] += 1
        self.cost += tick / END
        self.log.write(json.dumps(e, separators=(",", ":")) + "\n")
        self.log.flush()
        if getattr(res, "map", None) and not os.path.exists(os.path.join(self.dir, "map.json")):
            json.dump(res.map, open(os.path.join(self.dir, "map.json"), "w"), separators=(",", ":"))
        try:
            f = {"id": e["id"], "checks": res.checks, "frames": getattr(res, "frames", {}), "trace": res.trace,
                 "once": getattr(res, "once", {}), "whys": getattr(res, "whys", []), "saws": getattr(res, "saws", []),
                 "prints": getattr(res, "prints", [])}
            self.frames.write(gzip.compress((json.dumps(f, separators=(",", ":")) + "\n").encode(), 6))
            self.frames.flush()
        except Exception as err:
            print(f"  frames not written for game {e['id']}: {err}", flush=True)
        got = self.offer(self.entry(e))
        self.note(e, got, time.time())
        if k == self.stage:
            self.in_stage += 1
            self.kept.append(bool(got))
        if tick == END and (self.best is None or tuple(e["score"]) > tuple(self.best["score"])):
            self.best = e
            json.dump(e, open(os.path.join(self.dir, "best.json"), "w"), indent=1)
            try:
                json.dump(res.replay_file(f"Bot {self.name}: {gold:,} gold, {people} people (game {e['id']})"),
                          open(os.path.join(S.REPLAYS, f"bot-{self.name}.json"), "w"))
            except OSError:
                pass
            print(f"  ** new best: {e['score'][0]}% of the human ({gold:,} gold, {people} people) at game {e['id']}; ops {ops}", flush=True)

    def advance(self):
        """Leave the stage when it has stopped finding things, or at MAX games."""
        share = sum(self.kept) / len(self.kept) if self.kept else 1.0
        if self.in_stage >= MAX or (self.in_stage >= MIN and len(self.kept) >= MIN and share < LOW):
            print(f"  -> stage {self.stage} (tick {STAGES[self.stage]}) left after {self.in_stage} games "
                  f"(kept {share:.0%} of its last {len(self.kept)}); towns per stage {[len(a) for a in self.archives]}", flush=True)
            self.stage = (self.stage + 1) % len(STAGES)
            self.sweep += self.stage == 0
            self.in_stage = 0
            self.kept.clear()

    def status(self):
        b = self.best["score"] if self.best else None
        return (f"{self.n} games ({self.counts[-1]} whole, game time of {self.cost:.0f}), {(self.n - self.n0) / max(time.time() - self.t0, 1) * 60:.1f}/min, sweep {self.sweep}, "
                f"stage {self.stage} (tick {STAGES[self.stage]}, {self.in_stage} games), towns per stage {[len(a) for a in self.archives]}, best {b}")

    def run(self, games=None, hours=None, cost=None):
        """`cost`: stop when this much game time has been played, in whole games (what a run of the
        plain search with --games of the same number plays)."""
        end = time.time() + hours * 3600 if hours else None
        flying, last, stop = {}, time.time(), False
        while True:
            more = not stop and (cost is None or self.cost + sum(STAGES[j[5]] for j in flying.values()) / END < cost) and (games is None or self.n + len(flying) < games) and (end is None or time.time() < end)
            while more and len(flying) < self.pool.alive():
                k = self.stage
                g, ops, parent, root, key = self.next_child(k)
                flying[self.pool.submit(g, end=STAGES[k])] = (g, ops, parent, root, key, k)
                more = games is None or self.n + len(flying) < games
            if not flying:
                break
            done, _ = wait(list(flying), return_when=FIRST_COMPLETED)
            for f in done:
                job = flying.pop(f)
                try:
                    res = f.result()
                except NoWindows as err:
                    print(f"  no game window left ({err}): stopping", flush=True)
                    stop = True
                    continue
                except Exception as err:
                    print("  a game failed:", str(err)[:200], flush=True)
                    self.seen.discard((job[4], job[5]))
                    continue
                self.record(job, res)
                self.advance()
            if time.time() - last > 60:
                last = time.time()
                print(self.status(), flush=True)
        print("done:", self.status(), flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("name")
    ap.add_argument("--pids", type=int, nargs="+", required=True)
    ap.add_argument("--hours", type=float)
    ap.add_argument("--games", type=int)
    ap.add_argument("--cost", type=float, help="stop after this much game time, in whole games")
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--resume", action="store_true")
    ap.add_argument("--stage-games", type=int, nargs=2, metavar=("MIN", "MAX"), help="games in a stage before it may be left, and at most")
    a = ap.parse_args()
    global MIN, MAX
    if a.stage_games:
        MIN, MAX = a.stage_games
    pool = Pool(a.pids)
    print("windows", a.pids, flush=True)
    set_role(a.pids, f"training {a.name}")
    try:
        Staged(a.name, pool, Space(), seed=a.seed, resume=a.resume).run(games=a.games, hours=a.hours, cost=a.cost)
    finally:
        set_role(a.pids, None)
        pool.close()


if __name__ == "__main__":
    main()
