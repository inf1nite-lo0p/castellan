"""The search: quality-diversity evolution over plans, played in parallel game windows.

    python3 -m shctrain.search NAME [--windows 6] [--hours 8] [--games N] [--seed 0] [--resume]

It keeps an archive of the best plan found for each kind of town (MAP-Elites): towns are sorted
into cells by the most people they had at any checkpoint (fine steps at the low end: 5 people more
is a new cell) and by how many different goods were ever in their stores, and each cell keeps its
plan with the most gold. New plans are made by changing an archived one (mutate.py) or crossing
two; a child is played once (the game is deterministic) and kept if it is the best of its cell.
Parents come mostly from the frontier (the cells furthest along in people and goods) and from
cells picked least so far, not from the richest: the score is gold at the end, every building
costs gold before it pays, so the richest early plans are the ones that build nothing, and a
search that breeds from them never leaves "do nothing" (run econ1: 277 games, best plan = no
building at all). Keeping every further-along town as a stepping stone is what crosses that valley.

It starts from nothing: random legal plans. No plan, order or number comes from a human game.
The score counts gold and people at tick 24,000 the same: each as a share of the human reference
(bench.py: 13,017 gold / 304 people), multiplied together, so 100 is the human's result and one
without the other scores low (`value`).

Half of the children first get a change aimed at what their parent's own game showed (diagnose.py:
the popularity factors and stores at each checkpoint, steps that waited or never ran): a step of the
kind that readout is about, placed to run before the trouble. What exactly is still random.

Everything is logged: runs/train/NAME/games.jsonl has every game (plan, score, checkpoints, what
the game refused), best.json the champion, and each new champion is written as a replay for the
replay player (shc-bridge/replays/bot-NAME.json). --resume continues a run from its log.
"""
import argparse
import json
import os
import random
import sys
import time
from concurrent.futures import FIRST_COMPLETED, wait

from bench import HUMAN
from shcbot import man
from shctrain import genome as G
from shctrain import mutate as M
from shctrain import diagnose as D
from shctrain.evaluator import Pool, open_windows
from shctrain.space import Space

HERE = os.path.dirname(os.path.abspath(__file__))
RUNS = os.path.join(HERE, "..", "runs", "train")
REPLAYS = "/mnt/c/Users/Mohammad/dev/shc-bridge/replays"
# How games start (evaluator.Window.start). Results of games started another way (the log's older
# entries: the usual start, not quite repeatable) are history only: they are not in the archive.
START = "snapshot"
PEOPLE_STEPS = [5, 10, 15, 20, 25, 30, 40, 50, 60, 80, 100, 125, 150, 200, 250, 300, 400]


PEOPLE_ENOUGH = 300     # the user's rule: a town of 300 or more is full-size; past that only gold counts


def value(gold, people):
    """The referee's score: a healthy town has gold and people together. Gold counts as a share of
    the human reference game's, people as a share of 300, and the two are multiplied (geometric
    mean): a town that is rich but empty, or full but broke, scores low, so selling everything for
    gold with nobody left does not pay. People past 300 add nothing: from there only gold matters.
    100 is the human's result (13,017 gold with 304 people)."""
    h = HUMAN["no_rush"]
    return round(100 * (max(gold, 0) / h["gold"] * min(people, PEOPLE_ENOUGH) / PEOPLE_ENOUGH) ** 0.5, 2)


def cell_of(summary):
    """The archive cell of a town: (step of its peak people, number of different goods it ever stored)."""
    peak = summary.get("peak", summary["people"])
    return (sum(1 for p in PEOPLE_STEPS if peak >= p), min(summary.get("goods", 0), 20))


class Archive:
    def __init__(self):
        self.cells = {}         # cell -> entry {"genome", "score", "trace", "id"}
        self.best = None

    def offer(self, entry):
        """Keep the entry if it is its cell's best; returns "new", "better" or None."""
        c, s = entry["cell"], tuple(entry["score"])
        old = self.cells.get(c)
        if old is not None and tuple(old["score"]) >= s:
            return None
        self.cells[c] = entry
        if self.best is None or s > tuple(self.best["score"]):
            self.best = entry
        return "better" if old else "new"

    def pick(self, rng):
        """A parent: mostly from the frontier (furthest along in people and goods), sometimes the
        richest, sometimes any; among those, the ones picked least so far."""
        entries = list(self.cells.values())
        r = rng.random()
        if r < 0.55:
            entries.sort(key=lambda e: (e["cell"][0] * 2 + e["cell"][1], tuple(e["score"])), reverse=True)
            entries = entries[:max(3, len(entries) // 4)]
        elif r < 0.7:
            entries.sort(key=lambda e: tuple(e["score"]), reverse=True)
            entries = entries[:max(1, len(entries) // 10)]
        e = rng.choices(entries, [1 / (1 + x.get("picked", 0)) ** 0.5 for x in entries])[0]
        e["picked"] = e.get("picked", 0) + 1
        return e


class Search:
    def __init__(self, name, pool, space, seed=0, resume=False):
        self.dir = os.path.join(RUNS, name)
        os.makedirs(self.dir, exist_ok=True)
        self.name, self.pool, self.space = name, pool, space
        self.rng = random.Random(seed)
        self.archive = Archive()
        self.seen = set()
        self.n = 0
        self.ops = {k: [1.0, 2.0] for k in list(M.OPS) + ["cross", "clean", "random"]}   # successes, tries
        self.ops.update({"aim_" + k: [1.0, 2.0] for k in list(D.RELATED) + ["jobs", "spend", "blocked", "surplus", "idle", "far"]})
        self.t0 = time.time()
        self.carry = []
        self.far = [0, 0]       # the furthest cell indices reached: people step, goods
        self.log_path = os.path.join(self.dir, "games.jsonl")
        self.marks = {"score": 0.0, "gold": 0, "people": 0, "peak": 0, "goods": set()}    # the records so far
        self.marks_path = os.path.join(self.dir, "milestones.jsonl")
        # One short line a game for the camera wall's training charts (shc-bridge/wall), in the
        # manager's folder where the wall looks: written again from the log on every start.
        self.progress = open(os.path.join(str(man.QUEUE), f"train-{name}.csv"), "w")
        self.progress.write("id,time,score,gold,people,peak,got,cells,ops\n")
        if resume and os.path.exists(self.log_path):
            fresh = not os.path.exists(self.marks_path)
            bad = self.bad()
            old = Archive()
            for line in open(self.log_path):
                e = json.loads(line)
                self.n = max(self.n, e["id"] + 1)
                if e["id"] in bad:              # its result did not come out again (see verify)
                    self.seen.add(e["key"])
                    continue
                entry = self._entry(e)
                if e.get("start") != START:     # played from another start: history (its records stand)
                    self.note(e, old.offer(entry), 0, len(old.cells))
                    self.milestone(e, entry["score"])
                    continue
                self.seen.add(e["key"])
                self.note(e, self.archive.offer(entry), 0)
                why = self.milestone(e, entry["score"])
                if why and fresh:               # a log from before milestones were kept: list them now
                    self.keep_milestone(e, entry["score"], why, None)
            # Nothing played from this start yet: the plans the old archive held are played again (run).
            self.carry = [] if self.archive.cells else sorted(old.cells.values(), key=lambda x: x["id"])
            self.far = [max((c[0] for c in self.archive.cells), default=0), max((c[1] for c in self.archive.cells), default=0)]
            print(f"resumed {self.n} games, {len(self.archive.cells)} cells, best {self.archive.best and self.archive.best['score']}", flush=True)
        elif os.path.exists(self.log_path):
            sys.exit(f"{self.log_path} exists: use --resume or another name")
        self.log = open(self.log_path, "a")

    def note(self, e, got, now, cells=None):
        """The game's line for the training charts. got: what the archive made of it."""
        s = e["score"][-2:]
        cells = len(self.archive.cells) if cells is None else cells
        self.progress.write(f"{e['id']},{int(now)},{value(*s)},{s[0]},{s[1]},{e['summary'].get('peak', s[1])},"
                            f"{ {'new': 2, 'better': 1}.get(got, 0)},{cells},{'|'.join(e['ops'])}\n")
        if now:
            self.progress.flush()

    @staticmethod
    def _entry(e):
        gold, people = e["score"][-2:]          # (older logs have [gold, people] only)
        return {"id": e["id"], "genome": e["genome"], "score": [value(gold, people), gold, people], "cell": tuple(e["cell"]),
                "trace_failed": e.get("refused", []), "diag": e.get("diag")}

    # --- making children ---
    def child(self):
        rng, sp = self.rng, self.space
        if len(self.archive.cells) < 3 or rng.random() < 0.03:
            return M.random_genome(rng, sp), ["random"], None
        parent = self.archive.pick(rng)
        g, ops = G.copy(parent["genome"]), []
        if rng.random() < 0.12 and len(self.archive.cells) > 1:
            g = M.cross(rng, g, self.archive.pick(rng)["genome"])
            ops.append("cross")
        if parent.get("trace_failed") and rng.random() < 0.5:
            if M.clean(rng, sp, g, [[0, cmd, False, lane, ""] for lane, cmd in parent["trace_failed"]]):
                ops.append("clean")
        # Half the time, first a change aimed at what the parent's own game showed (diagnose.py).
        if parent.get("diag") and rng.random() < 0.5:
            for _ in range(rng.choice([1, 1, 2, 3])):
                what = D.directed(rng, sp, g, parent["diag"])
                if what:
                    ops.append("aim_" + what)
        names = list(M.OPS)
        weights = [0.02 + self.ops[k][0] / self.ops[k][1] for k in names]
        for _ in range(rng.choice([1, 1, 1, 2, 2, 3, 5, 8])):
            k = rng.choices(names, weights)[0]
            if M.OPS[k](rng, sp, g):
                ops.append(k)
        return M.fix(g), ops, parent["id"]

    def next_child(self):
        for _ in range(200):
            g, ops, parent = self.child()
            k = G.key(g)
            if ops and k not in self.seen:
                self.seen.add(k)
                return g, ops, parent, k
        g = M.random_genome(self.rng, self.space)
        return g, ["random"], None, G.key(g)

    # --- results ---
    def record(self, g, ops, parent, key, res):
        s = res.summary()
        s["kinds"] = len({b[2] for b in res.buildings if b[1] == 1})
        s["peak"] = max(c["people"] for c in res.checks.values())
        s["goods"] = len({g for c in res.checks.values() for g, n in c["stock"].items() if n > 0 and g != "gold"})
        refused = [[lane, cmd] for _, cmd, ok, lane, _ in res.trace if not ok and lane is not None and not cmd.startswith("wait")]
        e = {"id": self.n, "parent": parent, "ops": ops, "key": key, "score": [value(res.gold, res.people), res.gold, res.people],
             "cell": list(cell_of(s)), "summary": s, "refused": refused, "genome": g, "t": round(time.time() - self.t0, 1),
             "diag": D.diagnose(res, self.space), "start": START}
        self.n += 1
        self.log.write(json.dumps(e) + "\n")
        self.log.flush()
        was_best = self.archive.best
        got = self.archive.offer(self._entry(e))
        self.note(e, got, time.time())
        for k in ops:
            self.ops.setdefault(k, [1.0, 2.0])
            self.ops[k][1] += 1
            self.ops[k][0] += 1 if got else 0
        if self.archive.best is not was_best:
            self.champion(e, res)
        why = self.milestone(e, e["score"])
        if why:
            self.keep_milestone(e, e["score"], why, res)
        if got == "new":
            c = e["cell"]
            if c[0] > self.far[0] or c[1] > self.far[1]:
                self.far = [max(c[0], self.far[0]), max(c[1], self.far[1])]
                print(f"  -- further: peak {s['peak']} people, {s['goods']} goods, {res.gold:,} gold at game {e['id']}", flush=True)
        return e, got

    def milestone(self, e, score):
        """Why this game is one to keep, if it is: a record, or a first. [] otherwise.

        A record counts when it beats the last kept one by 2% (or by a person), so that a run of
        one-gold improvements is one milestone, not fifty."""
        m, s, why = self.marks, e["summary"], []
        if score[0] >= m["score"] * 1.02 and score[0] > 0:
            m["score"] = score[0]
            why.append(f"best score {score[0]}")
        if s["gold"] >= m["gold"] * 1.02:
            m["gold"] = s["gold"]
            why.append(f"most gold {s['gold']:,}")
        if s["people"] > m["people"]:
            m["people"] = s["people"]
            why.append(f"most people at the end {s['people']}")
        if s.get("peak", 0) > m["peak"]:
            m["peak"] = s["peak"]
            why.append(f"largest town on the way {s['peak']}")
        first = sorted(g for g, n in (s.get("stock") or {}).items() if n > 0 and g != "gold" and g not in m["goods"])
        if first:
            m["goods"].update(first)
            if e["id"] > 0:             # (game 0 only shows what every game starts with)
                why.append("first to end with " + ", ".join(first) + " in store")
        return why

    def keep_milestone(self, e, score, why, res):
        """List the game in milestones.jsonl and, when it was just played, save its replay for good
        (replays/NAME-gNNNNN.json: the wall and the replay player list it; bot-NAME.json is only the latest best)."""
        s = e["summary"]
        row = {"id": e["id"], "why": why, "score": score[0], "gold": s["gold"], "people": s["people"],
               "peak": s.get("peak"), "replay": None}
        if res is not None:
            name = f"{self.name}-g{e['id']:05d}.json"
            title = f"{self.name} game {e['id']}: {'; '.join(why)} ({s['gold']:,} gold, {s['people']} people)"
            try:
                json.dump(res.replay_file(title), open(os.path.join(REPLAYS, name), "w"))
                row["replay"] = name
            except OSError:
                pass
            print(f"  ++ milestone at game {e['id']}: {'; '.join(why)}", flush=True)
        with open(self.marks_path, "a") as f:
            f.write(json.dumps(row) + "\n")

    def champion(self, e, res):
        json.dump(e, open(os.path.join(self.dir, "best.json"), "w"), indent=1)
        title = f"Bot {self.name}: {res.gold:,} gold, {res.people} people (game {e['id']})"
        try:
            json.dump(res.replay_file(title), open(os.path.join(REPLAYS, f"bot-{self.name}.json"), "w"))
        except OSError:
            pass
        h = HUMAN["no_rush"]
        print(f"  ** new best: {e['score'][0]}% of the human ({res.gold:,} gold, {res.people} people) at game {e['id']} "
              f"(human {h['gold']:,} / {h['people']}); ops {e['ops']}", flush=True)

    def status(self):
        b = self.archive.best
        mins = (time.time() - self.t0) / 60
        top = sorted(self.ops.items(), key=lambda kv: kv[1][0] / kv[1][1], reverse=True)[:4]
        peak = max((e["cell"][0] for e in self.archive.cells.values()), default=0)
        return (f"{self.n} games, {self.pool.games / max(mins, 1e-9):.1f}/min, {len(self.archive.cells)} cells, "
                f"best {b['score'] if b else None}, furthest people step {peak} "
                f"(>= {PEOPLE_STEPS[peak - 1] if peak else 0}), ops " + " ".join(f"{k}:{v[0] / v[1]:.2f}" for k, v in top))

    def bad(self):
        try:
            return set(json.load(open(os.path.join(self.dir, "bad.json"))))
        except (OSError, ValueError):
            return set()

    def verify(self):
        """Play every plan the archive holds once more and drop those whose result does not come out
        again (bad.json; the cell goes to its next best game, which is checked in turn).

        The game is deterministic, but a game played right after one that was cut short is not
        itself (before every game started from one saved state: evaluator.Window.start): results logged then can be wrong, and a wrong high score
        would sit in the archive for good."""
        path = os.path.join(self.dir, "verified.json")
        try:
            ok = set(json.load(open(path)))
        except (OSError, ValueError):
            ok = set()
        bad = self.bad()
        while True:
            todo = [e for e in self.archive.cells.values() if e["id"] not in ok]
            if not todo:
                break
            print(f"checking {len(todo)} archive plans again", flush=True)
            flying = {self.pool.submit(e["genome"]): e for e in todo}
            wrong = 0
            for f, e in flying.items():
                try:
                    res = f.result()
                except Exception as err:
                    print(f"  check of game {e['id']} failed:", str(err)[:160], flush=True)
                    ok.add(e["id"])     # not shown wrong
                    continue
                if [res.gold, res.people] == list(e["score"][-2:]):
                    ok.add(e["id"])
                else:
                    wrong += 1
                    bad.add(e["id"])
                    print(f"  game {e['id']} does not repeat: logged {e['score'][-2:]}, now {[res.gold, res.people]}: dropped", flush=True)
            json.dump(sorted(ok), open(path, "w"))
            json.dump(sorted(bad), open(os.path.join(self.dir, "bad.json"), "w"))
            if not wrong:
                break
            self.archive = Archive()
            for line in open(self.log_path):
                e = json.loads(line)
                if e["id"] not in bad:
                    self.archive.offer(self._entry(e))
        self.pool.games = 0
        self.t0 = time.time()
        print(f"archive checked: {len(self.archive.cells)} cells, best {self.archive.best and self.archive.best['score']}, "
              f"{len(bad)} games dropped in all", flush=True)

    def same_everywhere(self):
        """Play one plan in every window: they must all give the same result."""
        ref = self.archive.best or (self.carry and max(self.carry, key=lambda e: tuple(e["score"])))
        if not ref:
            return
        out = self.pool.each(ref["genome"])
        results = {r[1:] for r in out}
        print(f"one plan (game {ref['id']}) in every window: " + (f"all {len(out)} gave {out[0][1:]}" if len(results) == 1
              else "THE WINDOWS DISAGREE: " + ", ".join(f"{r[0]}: {r[1:]}" for r in out)), flush=True)

    def restart(self):
        """Play the plans the archive held under another start of the game, as new games."""
        if not self.carry:
            return
        print(f"playing the {len(self.carry)} plans of the old archive again from the saved start", flush=True)
        flying = {self.pool.submit(e["genome"]): e for e in self.carry}
        for f, e in flying.items():
            try:
                res = f.result()
            except Exception as err:
                print(f"  game {e['id']} failed:", str(err)[:160], flush=True)
                continue
            self.record(e["genome"], ["restart"], e["id"], G.key(e["genome"]), res)
        self.carry = []
        print("from the saved start:", self.status(), flush=True)

    def backfill(self):
        """Replays for the milestones that have none (games from before milestones were kept): the
        plan is played again, which gives the same game, and its replay is saved."""
        if not os.path.exists(self.marks_path):
            return
        rows = [json.loads(l) for l in open(self.marks_path)]
        todo = {r["id"]: r for r in rows if not r.get("replay")}
        if not todo:
            return
        plans = {}
        for line in open(self.log_path):
            e = json.loads(line)
            if e["id"] in todo:
                plans[e["id"]] = e["genome"]
        print(f"playing {len(plans)} earlier milestone games again for their replays", flush=True)
        flying = {self.pool.submit(g): i for i, g in plans.items()}
        for f in list(flying):
            i, r = flying[f], todo[flying[f]]
            try:
                res = f.result()
            except Exception as err:
                print(f"  milestone game {i} failed:", str(err)[:160], flush=True)
                continue
            if (res.gold, res.people) != (r["gold"], r["people"]):
                print(f"  milestone game {i} played differently ({res.gold}/{res.people}, was {r['gold']}/{r['people']}): no replay", flush=True)
                continue
            name = f"{self.name}-g{i:05d}.json"
            title = f"{self.name} game {i}: {'; '.join(r['why'])} ({r['gold']:,} gold, {r['people']} people)"
            json.dump(res.replay_file(title), open(os.path.join(REPLAYS, name), "w"))
            r["replay"] = name
        tmp = self.marks_path + ".tmp"
        with open(tmp, "w") as f:
            for r in rows:
                f.write(json.dumps(r) + "\n")
        os.replace(tmp, self.marks_path)
        self.pool.games = 0
        self.t0 = time.time()

    def run(self, games=None, hours=None):
        self.same_everywhere()
        self.verify()
        self.backfill()
        self.restart()
        end = time.time() + hours * 3600 if hours else None
        flying = {}
        last = time.time()
        while True:
            more = (games is None or self.n + len(flying) < games) and (end is None or time.time() < end)
            while more and len(flying) < len(self.pool.windows):
                g, ops, parent, key = self.next_child()
                flying[self.pool.submit(g)] = (g, ops, parent, key)
                more = games is None or self.n + len(flying) < games
            if not flying:
                break
            done, _ = wait(list(flying), return_when=FIRST_COMPLETED)
            for f in done:
                g, ops, parent, key = flying.pop(f)
                try:
                    res = f.result()
                except Exception as err:
                    print("  a game failed:", str(err)[:200], flush=True)
                    continue
                self.record(g, ops, parent, key, res)
            if time.time() - last > 60:
                last = time.time()
                print(self.status(), flush=True)
        print("done:", self.status(), flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("name")
    ap.add_argument("--windows", type=int, default=6)
    ap.add_argument("--pids", type=int, nargs="*", help="use these game windows instead of opening --windows")
    ap.add_argument("--hours", type=float)
    ap.add_argument("--games", type=int)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--resume", action="store_true")
    a = ap.parse_args()
    pids = a.pids or open_windows(a.windows)
    print("windows", pids, flush=True)
    from shcbot import man
    man.set_role(pids, f"training {a.name}")        # the camera wall groups the windows by this
    try:
        s = Search(a.name, Pool(pids), Space(), seed=a.seed, resume=a.resume)
        s.run(games=a.games, hours=a.hours)
    finally:
        man.set_role(pids, None)


if __name__ == "__main__":
    main()
