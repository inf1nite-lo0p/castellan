"""The search: quality-diversity evolution over plans, played in parallel game windows.

    python3 -m shctrain.search NAME [--windows 6] [--hours 8] [--games N] [--seed 0] [--resume]

It keeps an archive of the best plan found for each kind of town (MAP-Elites), and each cell keeps
its plan with the best score. New plans are made by changing an archived one (mutate.py) or crossing
two; a child is kept if it is the best of its cell.

The cell (`cell_of`) is how the town went through the game, four readings in even steps:
    (people at tick 7,200 // 10, people at tick 16,800 // 10, most people at any checkpoint // 10,
     gold at tick 12,000 // 1,000, the last step being 6,000 and more)
People steps are capped at 300 (the score's own ceiling). 7,200 and 16,800 are the checkpoints at
0.3 and 0.7 of the game, 12,000 its middle; the steps are even, so no range of any reading is
favoured. Two towns that end alike but got there differently (many people early and little gold in
the middle, or few people and a full treasury) are kept side by side, so a town that is poor in the
middle while it grows is a stepping stone of its own and is not pushed out by one that hoards.
The key it replaces, (peak people step, number of goods ever stored), filled 239 cells over the
59,529 good games of run econ2 and its final archive held no town with 60+ people at tick 9,600
and under 2,000 gold at 12,000 (959 such games were played, up to 39.9 points: all pushed out).
Over the same games this key fills 1,141 cells (234 after 10,000 games, 999 after 50,000, still
rising by about 150 per 10,000: some 1,500 to 3,000 at 100,000), median 4 games a cell, 319 cells
with one game; its archive keeps 65 such poor-but-growing towns, 203 towns with 60+ people at
7,200 (the old one 12), and 412 cells at 36 points or more (the old one 83). Old log lines are
placed again from their summary's checkpoints (`Search._entry`), so a changed key applies on resume.
Parents come mostly from the frontier (the cells furthest along in people: `reach`) and from
cells picked least so far, not from the richest: the score is gold at the end, every building
costs gold before it pays, so the richest early plans are the ones that build nothing, and a
search that breeds from them never leaves "do nothing" (run econ1: 277 games, best plan = no
building at all). Keeping every further-along town as a stepping stone is what crosses that valley.

It starts from nothing: random legal plans. No plan, order or number comes from a human game.
The score counts gold and people at tick 24,000 the same: each as a share of the human reference
(bench.py: 13,017 gold / 304 people), multiplied together, so 100 is the human's result and one
without the other scores low (`value`).

Some of the children first get a change aimed at what their parent's own game showed (diagnose.py:
the popularity factors and stores at each checkpoint, steps that waited or never ran): a step of the
kind that readout is about, placed to run before the trouble. What exactly is still random.
How often each kind of change is used (which operator, how many, aimed or not, at which readout,
crossed, random) follows what has paid off over the last few thousand children (`Bandit`): the
search's own results, with a floor so nothing is ruled out. A child is not played when it is a plan
played before, or when all its changes sit where its parent's game never got to (`same_game`).
A small share of games (--recheck) plays an archive plan again and keeps the lower result.

Everything is logged: runs/train/NAME/games.jsonl has every game (plan, score, checkpoints, what
the game refused), best.json the champion, and each new champion is written as a replay for the
replay player (shc-bridge/replays/bot-NAME.json). --resume continues a run from its log.
"""
import argparse
import gzip
import json
import os
import random
import sys
import time
from collections import deque
from concurrent.futures import FIRST_COMPLETED, wait

from bench import HUMAN
from shcbot import man
from shctrain import genome as G
from shctrain import mutate as M
from shctrain import diagnose as D
from shctrain.evaluator import NoWindows, Pool, open_windows, set_role
from shctrain.space import Space

HERE = os.path.dirname(os.path.abspath(__file__))
from .paths import RUNS        # (the data is not in the repository: paths.py)
REPLAYS = os.path.normpath(os.path.join(HERE, "..", "..", "replays"))        # (the repository's replays folder)
# The archive key (see the module text): checkpoints read, and even step sizes.
EARLY, MIDDLE, LATE = 7_200, 12_000, 16_800
PEOPLE_STEP, PEOPLE_TOP = 10, 300       # people steps of 10, up to 300 (30 is "300 or more")
GOLD_STEP, GOLD_TOP = 1_000, 6          # gold steps of 1,000; 6 is "6,000 or more"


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
    """The archive cell of a town: (people at EARLY, people at LATE, peak people, gold at MIDDLE), in
    even steps. `summary` is Search.summary's (checkpoints keyed by tick, as int or, from the log, str:
    [gold, people, housing]). A checkpoint that is missing reads as the game's end."""
    checks = summary.get("checks") or {}

    def at(t):
        c = checks.get(t) or checks.get(str(t))
        return c if c else [summary["gold"], summary["people"]]

    peak = summary.get("peak") or max([c[1] for c in checks.values()] + [summary["people"]])
    step = lambda p: min(max(p, 0), PEOPLE_TOP) // PEOPLE_STEP
    return (step(at(EARLY)[1]), step(at(LATE)[1]), step(peak), min(max(at(MIDDLE)[0], 0) // GOLD_STEP, GOLD_TOP))


def reach(cell):
    """How far along in people a cell is (the frontier's order): the sum of its people steps."""
    return sum(cell[:3])


class Archive:
    def __init__(self):
        self.cells = {}         # cell -> entry {"genome", "score", "trace", "id"}
        self.best = None

    SMALLER = True      # a smaller plan with the same result takes the cell (--plain: off)

    def offer(self, entry):
        """Keep the entry if it is its cell's best; returns "new", "better" or None."""
        c, s = entry["cell"], tuple(entry["score"])
        old = self.cells.get(c)
        if self.SMALLER and old is not None and tuple(old["score"]) == s and G.size(entry["genome"]) < G.size(old["genome"]):
            # The same result from a smaller plan: the steps that are gone did nothing. Kept in
            # its place (and not counted as a find), so later changes land on steps that matter.
            self.cells[c] = entry
            if self.best is old:
                self.best = entry
            return None
        if old is not None and tuple(old["score"]) >= s:
            return None
        self.cells[c] = entry
        if self.best is None or s > tuple(self.best["score"]):
            self.best = entry
        return "better" if old else "new"

    def pick(self, rng):
        """A parent: mostly from the frontier (furthest along in people), sometimes the
        richest, sometimes any; among those, the ones picked least so far."""
        entries = list(self.cells.values())
        r = rng.random()
        if r < 0.55:
            entries.sort(key=lambda e: (reach(e["cell"]), tuple(e["score"])), reverse=True)
            entries = entries[:max(3, len(entries) // 4)]
        elif r < 0.7:
            entries.sort(key=lambda e: tuple(e["score"]), reverse=True)
            entries = entries[:max(1, len(entries) // 10)]
        e = rng.choices(entries, [1 / (1 + x.get("picked", 0)) ** 0.5 for x in entries])[0]
        e["picked"] = e.get("picked", 0) + 1
        return e


# The search's own knobs (how many changes a child gets, how often a child is random, crossed,
# cleaned or aimed): the shares they start from. The Bandit moves them by what has paid off.
N_OPS = {"1": 3, "2": 2, "3": 1, "5": 1, "8": 1}
START = {"random": 0.03, "dir": 0.5, "cross": 0.12, "clean": 0.5, "late": 0.3}
LATE_TICKS = tuple(range(2400, 21601, 2400))    # where in the game a "late" child's changes begin
NOT_OPS = ("cross", "clean", "random")      # names in a child's ops that are not mutation operators


class Bandit:
    """Which kinds of change have paid off lately: the search's own results, nothing hand-written.

    Over the last `window` children it counts, per decision group ("op": which mutation operator,
    "n": how many, "dir": aimed at the parent's readouts or not, "hint": which readout class,
    "cross", "clean", "random": yes or no), how often each choice led to a child the archive kept
    after its second play. A child with several choices in one group splits its credit among
    them; a name repeated in a child counts once. A choice's share is its starting share times its
    success rate (pulled toward the group's rate while it has few tries: `prior` pseudo-tries),
    with a floor so that nothing is ever ruled out. Names are taken as they come: an operator or a
    hint class the bandit has never seen starts at its group's rate."""

    def __init__(self, window=3000, floor=0.02, prior=30):
        self.window, self.floor, self.prior = window, floor, prior
        self.recent = deque()
        self.stats = {}         # group -> arm -> [successes, tries], both split per child

    def add(self, arms, success):
        if not arms:
            return
        self.recent.append((arms, 1.0 if success else 0.0))
        self._count(arms, self.recent[-1][1], 1)
        while len(self.recent) > self.window:
            self._count(*self.recent.popleft(), -1)

    def _count(self, arms, success, sign):
        for group, picked in arms.items():
            names = sorted(set(picked)) if isinstance(picked, list) else [picked]
            if not names:
                continue
            w = sign / len(names)
            g = self.stats.setdefault(group, {})
            for a in names:
                st = g.setdefault(a, [0.0, 0.0])
                st[0] = max(0.0, st[0] + w * success)
                st[1] = max(0.0, st[1] + w)

    def rate(self, group, arm):
        g = self.stats.get(group, {})
        base = (sum(v[0] for v in g.values()) + 1) / (sum(v[1] for v in g.values()) + 2)
        s, t = g.get(arm, [0.0, 0.0])
        return (s + self.prior * base) / (t + self.prior)

    def shares(self, group, start):
        """{arm: probability}: start share x recent success rate, with a floor for every arm."""
        arms = [a for a in start if start[a] > 0]
        q = {a: start[a] * self.rate(group, a) for a in arms}
        total, k = sum(q.values()), len(arms)
        floor = min(self.floor, 0.5 / k) if k else 0
        return {a: floor + (1 - k * floor) * q[a] / total for a in arms}

    def choose(self, rng, group, start):
        sh = self.shares(group, start)
        return rng.choices(list(sh), list(sh.values()))[0]

    def yes(self, rng, group, share):
        return self.choose(rng, group, {"yes": share, "no": 1 - share}) == "yes"


def arms_of(e):
    """The bandit's choices for a logged child (`arms`; worked out from its ops in older logs)."""
    if "arms" in e:
        return e["arms"]
    ops = e.get("ops") or []
    if ops == ["random"]:
        return {"random": "yes"}
    muts = [o for o in ops if not o.startswith("aim_") and o not in NOT_OPS]
    aims = [o[4:] for o in ops if o.startswith("aim_")]
    n = next((k for k in N_OPS if int(k) >= len(muts)), list(N_OPS)[-1])
    return {"random": "no", "op": muts, "n": n, "dir": "yes" if aims else "no", "hint": aims,
            "cross": "yes" if "cross" in ops else "no", "clean": "yes" if "clean" in ops else "no"}


def reach_key(g, parent, ticks):
    """The key of the part of plan g that can act, judged by the parent's game: in a lane where the
    parent's game never reached step i (it waited at it to the end), the child's lane up to and
    including step i is all that can run, if it is the same as the parent's. Timed steps and rules
    (anything but the lanes) all count. Equal reach keys for parent and child: the child plays the
    parent's game exactly."""
    lanes = []
    for li, lane in enumerate(g["lanes"][:G.LANES]):
        ran = len(ticks.get(str(li), []))
        if li < len(parent["lanes"]) and ran < len(parent["lanes"][li]):
            lane = lane[:ran + 1]
        lanes.append(lane)
    return G.key(dict(g, lanes=lanes))


def same_game(parent, g):
    """Whether child g cannot differ from its parent entry's game (no change reaches a step that runs).

    Only for games logged with `ran` (each lane's count of steps that ran, from this code on): the
    lane ticks in older logs' diag miss some wait steps (measured on econ2: a lane of 26 steps that
    all ran was logged as 25), so a count from there would call a step that ran "never reached"."""
    ran = parent.get("ran")
    if ran is None:
        return False
    ticks = {li: [0] * n for li, n in ran.items()}
    return reach_key(g, parent["genome"], ticks) == reach_key(parent["genome"], parent["genome"], ticks)


def log_lines(path):
    """The games of a games.jsonl. A line cut off by a crash is skipped (and when the next game was
    written onto its end, that game is recovered), as shctrain.store reads it."""
    from .store import logs
    for _, _, e, _ in logs.iter_games(path):
        if e is not None:
            yield e


class Search:
    def __init__(self, name, pool, space, seed=0, resume=False, recheck=0.03, window=3000, again=0.05, late=True):
        self.dir = os.path.join(RUNS, name)
        os.makedirs(self.dir, exist_ok=True)
        self.name, self.pool, self.space = name, pool, space
        self.again_share = again
        self.late_on = late
        self.rng = random.Random(seed)
        self.archive = Archive()
        self.seen = set()
        self.n = 0
        self.bandit = Bandit(window)
        self.recheck_share = recheck
        self.skipped = [0, 0]   # children not played: a plan already played, a change no step that runs can feel
        self.checked = [0, 0, 0]    # archive plans played again: all, came out lower, and of those moved to another cell
        self.parent = None      # the parent entry of the child just made
        self.t0 = time.time()
        self.again = [0, 0]     # games played a second time before being kept, and how many came out different
        self.far = [0, 0]       # the furthest reached: peak people step, `reach` of a cell
        self.log_path = os.path.join(self.dir, "games.jsonl")
        self.marks = {"score": 0.0, "gold": 0, "people": 0, "peak": 0, "goods": set()}    # the records so far
        self.marks_path = os.path.join(self.dir, "milestones.jsonl")
        self.recheck_path = os.path.join(self.dir, "rechecks.jsonl")
        if not resume and os.path.exists(self.log_path):        # (before the csv below is emptied)
            sys.exit(f"{self.log_path} exists: use --resume or another name")
        # One short line a game for the console's training charts (shc-bridge/console), in the
        # manager's folder where the console looks: written again from the log on every start.
        self.progress = open(os.path.join(str(man.QUEUE), f"train-{name}.csv"), "w")
        self.progress.write("id,time,score,gold,people,peak,got,cells,ops\n")
        if resume and os.path.exists(self.log_path):
            fresh = not os.path.exists(self.marks_path)
            bad = self.bad()
            rechecks = self.rechecks()
            for e in log_lines(self.log_path):
                self.n = max(self.n, e["id"] + 1)
                self.seen.add(e["key"])
                while rechecks and rechecks[0]["after"] <= e["id"]:
                    self.apply_recheck(rechecks.popleft())
                if e["id"] in bad:              # its result did not come out again (see verify)
                    continue
                entry = self._entry(e)
                got = self.archive.offer(entry)
                self.note(e, got, 0)
                self.learn(e, got)
                why = self.milestone(e, entry["score"])
                if why and fresh:               # a log from before milestones were kept: list them now
                    self.keep_milestone(e, entry["score"], why, None)
            while rechecks:
                self.apply_recheck(rechecks.popleft())
            self.far = [max((c[2] for c in self.archive.cells if len(c) > 2), default=0), max(map(reach, self.archive.cells), default=0)]
            # Not the same random sequence at every resume: the seed and the games so far.
            self.rng = random.Random(seed * 1_000_003 + self.n)
            print(f"resumed {self.n} games, {len(self.archive.cells)} cells, best {self.archive.best and self.archive.best['score']}, "
                  f"{self.checked[0]} re-checks, bandit over the last {len(self.bandit.recent)} children", flush=True)
        if os.path.exists(self.log_path) and os.path.getsize(self.log_path):
            with open(self.log_path, "rb+") as f:       # a line cut off by a crash: the next game starts its own
                f.seek(-1, 2)
                if f.read(1) != b"\n":
                    f.write(b"\n")
        self.log = open(self.log_path, "a")
        # The whole game for whoever learns from it later (a model): the town, the ledger and every
        # building's tables at each checkpoint, one gzip line a game, by the game's id. Nothing in
        # the search reads it.
        # (Each game is its own gzip stream, appended: a crash loses no game already written, and a
        # reader can start at any game's offset.)
        self.frames = open(os.path.join(self.dir, "frames.jsonl.gz"), "ab")

    def note(self, e, got, now):
        """The game's line for the training charts. got: what the archive made of it."""
        s = e["score"][-2:]
        self.progress.write(f"{e['id']},{int(now)},{value(*s)},{s[0]},{s[1]},{e['summary'].get('peak', s[1])},"
                            f"{ {'new': 2, 'better': 1}.get(got, 0)},{len(self.archive.cells)},{'|'.join(e['ops'])}\n")
        if now:
            self.progress.flush()

    def learn(self, e, got):
        """The bandit's credit for a logged child: kept by the archive after its second play."""
        if e.get("parent") is None and e.get("ops") == ["random"] and "arms" not in e and e["id"] < 3:
            return                              # (a run's first games are random whatever the bandit says)
        self.bandit.add(arms_of(e), bool(got) and (e.get("twice", True) or e.get("single", False)))

    @staticmethod
    def _entry(e):
        gold, people = e["score"][-2:]          # (older logs have [gold, people] only)
        # The cell is worked out again from the summary, so a change of the steps applies to old games.
        cell = cell_of(e["summary"]) if e.get("summary", {}).get("checks") else tuple(e["cell"])
        return {"id": e["id"], "genome": e["genome"], "score": [value(gold, people), gold, people], "cell": cell,
                "trace_failed": e.get("refused", []), "diag": e.get("diag"), "ran": e.get("ran")}

    # --- making children ---
    def child(self):
        """A new plan: (genome, ops, parent id, arms: the bandit's choices for it)."""
        rng, sp, B = self.rng, self.space, self.bandit
        self.parent = None
        if len(self.archive.cells) < 3:
            return M.random_genome(rng, sp), ["random"], None, {}
        if B.yes(rng, "random", START["random"]):
            return M.random_genome(rng, sp), ["random"], None, {"random": "yes"}
        parent = self.parent = self.archive.pick(rng)
        g, ops, arms = G.copy(parent["genome"]), [], {"random": "no"}
        # Sometimes, first a change aimed at what the parent's own game showed (diagnose.py).
        # Before anything else: the readouts name steps by their place in the parent's plan.
        if parent.get("diag"):
            arms["dir"], arms["hint"] = "no", []
            if B.yes(rng, "dir", START["dir"]):
                arms["dir"] = "yes"
                diag = parent["diag"]
                for _ in range(rng.choice([1, 1, 2, 3])):
                    what = self.aim(g, diag)
                    # "blocked" names steps by their place in the parent's lanes: right only
                    # until the first change has moved them.
                    diag = dict(diag, blocked=[])
                    if what:
                        ops.append("aim_" + what)
                        arms["hint"].append(what)
        if len(self.archive.cells) > 1:
            arms["cross"] = "no"
            if B.yes(rng, "cross", START["cross"]):
                arms["cross"] = "yes"
                g = M.cross(rng, g, self.archive.pick(rng)["genome"])
                ops.append("cross")
        if parent.get("trace_failed"):
            arms["clean"] = "no"
            if B.yes(rng, "clean", START["clean"]):
                arms["clean"] = "yes"
                if M.clean(rng, sp, g, [[0, cmd, False, lane, ""] for lane, cmd in parent["trace_failed"]]):
                    ops.append("clean")
        arms["n"] = B.choose(rng, "n", N_OPS)
        arms["op"] = []
        # Sometimes all the child's changes are for the later game: from a tick drawn evenly over
        # the game (M.late). Otherwise nearly every change lands in the first minutes, where
        # nearly all of a plan's steps run.
        if self.late_on:
            arms["late"] = "no"
            if B.yes(rng, "late", START["late"]):
                arms["late"] = "yes"
                tick = rng.choice(LATE_TICKS)
                for _ in range(int(arms["n"])):
                    k = M.late(rng, sp, g, tick)
                    if k:
                        ops.append(k)
                M.fix(g, sp)
                return g, ops, parent["id"], arms
        share = B.shares("op", {k: 1.0 for k in M.OPS})
        for _ in range(int(arms["n"])):
            k = rng.choices(list(share), list(share.values()))[0]
            if M.OPS[k](rng, sp, g):
                ops.append(k)
                arms["op"].append(k)
        return M.fix(g, self.space), ops, parent["id"], arms

    def aim(self, g, diag):
        """One change aimed at one class of the parent's readouts (D.directed). The class is drawn
        by its hints' weight in that game times the class's recent success (the bandit); "blocked"
        (a lane step that never ran) keeps the weight it had beside the hints (30%)."""
        weight = {}
        for h in diag.get("hints") or []:
            c = h[0].split(":")[0]
            weight[c] = weight.get(c, 0.0) + max(0.0, h[2])
        weight = {c: w for c, w in weight.items() if w > 0}
        if diag.get("blocked"):
            weight["blocked"] = 0.3 / 0.7 * sum(weight.values()) if weight else 1.0
        if not weight:
            return None
        c = self.bandit.choose(self.rng, "hint", weight)
        if c == "blocked":
            sub = dict(diag, hints=[])
            for _ in range(8):              # (directed takes the blocked branch 30% of the time)
                what = D.directed(self.rng, self.space, g, sub)
                if what:
                    return what
            return None
        sub = dict(diag, blocked=[], hints=[h for h in diag["hints"] if h[0].split(":")[0] == c and h[2] > 0])
        return D.directed(self.rng, self.space, g, sub)

    def next_child(self):
        """A child worth a game: not a plan played before, and not one whose changes all sit
        where its parent's game never got to (it would play the parent's game again)."""
        for _ in range(200):
            g, ops, parent, arms = self.child()
            if not ops:
                continue
            k = G.key(g)
            if k in self.seen:
                # Ties are not part of the key: a child that only tied or untied a building is its
                # parent's game. No game for it, but the parent keeps the ties for its next children.
                p = self.parent
                if p is not None and (g.get("ties") or []) != (p["genome"].get("ties") or []) and G.key(p["genome"]) == k:
                    p["genome"]["ties"] = g.get("ties") or []
                    M.fix(p["genome"], self.space)
                self.skipped[0] += 1
                continue
            if self.parent is not None and same_game(self.parent, g):
                self.skipped[1] += 1
                self.seen.add(k)
                continue
            self.seen.add(k)
            return g, ops, parent, k, arms
        g = M.random_genome(self.rng, self.space)
        return g, ["random"], None, G.key(g), {}

    # --- results ---
    @staticmethod
    def summary(res):
        s = res.summary()
        s["kinds"] = len({b[2] for b in res.buildings if b[1] == 1})
        s["peak"] = max(c["people"] for c in res.checks.values())
        s["goods"] = len({g for c in res.checks.values() for g, n in c["stock"].items() if n > 0 and g != "gold"})
        return s

    def would_enter(self, res):
        """Whether the archive would keep this game."""
        old = self.archive.cells.get(cell_of(self.summary(res)))
        return old is None or tuple(old["score"]) < (value(res.gold, res.people), res.gold, res.people)

    def record(self, g, ops, parent, key, res, arms=None, twice=False, single=False):
        s = self.summary(res)
        refused = [[lane, cmd] for _, cmd, ok, lane, _ in res.trace if not ok and lane is not None and not cmd.startswith("wait")]
        e = {"id": self.n, "parent": parent, "ops": ops, "key": key, "score": [value(res.gold, res.people), res.gold, res.people],
             "cell": list(cell_of(s)), "summary": s, "refused": refused, "genome": g, "t": round(time.time() - self.t0, 1),
             "diag": D.diagnose(res, self.space)}
        # The bandit's choices, whether the result was played twice (the lower of two plays), and
        # the window's state (for finding where non-repeating results come from).
        e.update(arms=arms or {}, twice=twice, single=single, win=getattr(res, "win", None),
                 ran={str(li): len(t) for li, t in res.lane_ticks.items()})
        self.n += 1
        # (No spaces after separators: the diag's works table and ledger, diagnose.compact_works, are
        # about 5 KB a game in a town of 120 buildings; this takes back about 1.8 KB of every line.)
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
        except Exception as err:            # never lose a game of the search over the extra record
            print(f"  frames not written for game {e['id']}: {err}", flush=True)
        was_best = self.archive.best
        got = self.archive.offer(self._entry(e))
        self.note(e, got, time.time())
        self.learn(e, got)
        try:        # the game's row in index.sqlite (shctrain/store; standard library; rebuilt from the log if missed)
            from shctrain.store import index
            index.add(self.dir, e, got)
        except Exception as err:
            print(f"  index not written for game {e['id']}: {err}", flush=True)
        if self.archive.best is not was_best:
            self.champion(e, res)
        why = self.milestone(e, e["score"])
        if why:
            self.keep_milestone(e, e["score"], why, res)
        if got == "new":
            c = e["cell"]
            if c[2] > self.far[0] or reach(c) > self.far[1]:
                self.far = [max(c[2], self.far[0]), max(reach(c), self.far[1])]
                print(f"  -- further: peak {s['peak']} people, cell {c}, {res.gold:,} gold at game {e['id']}", flush=True)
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
        (replays/NAME-gNNNNN.json: the console and the replay player list it; bot-NAME.json is only the latest best)."""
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
        B = self.bandit
        ops = sorted(B.shares("op", {k: 1.0 for k in M.OPS}).items(), key=lambda kv: -kv[1])[:4]
        n = B.shares("n", N_OPS)
        peak = max((e["cell"][2] for e in self.archive.cells.values() if len(e["cell"]) > 2), default=0)
        return (f"{self.n} games, {self.pool.games / max(mins, 1e-9):.1f}/min, {len(self.archive.cells)} cells, "
                f"played twice {self.again[0]} (different {self.again[1]}), "
                f"re-checked {self.checked[0]} (lower {self.checked[1]}, moved {self.checked[2]}), "
                f"skipped {self.skipped[0]} played + {self.skipped[1]} no-effect, "
                f"best {b['score'] if b else None}, furthest people step {peak} "
                f"(>= {peak * PEOPLE_STEP}), op shares " + " ".join(f"{k}:{v:.2f}" for k, v in ops)
                + " n " + "/".join(f"{k}:{v:.2f}" for k, v in n.items())
                + " " + " ".join(f"{g}:{B.shares(g, {'yes': START[g], 'no': 1 - START[g]})['yes']:.2f}" for g in START))

    def bad(self):
        try:
            return set(json.load(open(os.path.join(self.dir, "bad.json"))))
        except (OSError, ValueError):
            return set()

    def verify(self):
        """Play every plan the archive holds once more and drop those whose result does not come out
        again (bad.json; the cell goes to its next best game, which is checked in turn).

        The game is deterministic, but a game played right after one that was cut short is not
        itself (evaluator.Window.wash): results logged then can be wrong, and a wrong high score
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
                    continue            # (not shown right either: checked again next start)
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
            rechecks = self.rechecks()
            for e in log_lines(self.log_path):
                while rechecks and rechecks[0]["after"] <= e["id"]:
                    self.apply_recheck(rechecks.popleft(), count=False)
                if e["id"] not in bad:
                    self.archive.offer(self._entry(e))
            while rechecks:
                self.apply_recheck(rechecks.popleft(), count=False)
        self.pool.games = 0
        self.t0 = time.time()
        print(f"archive checked: {len(self.archive.cells)} cells, best {self.archive.best and self.archive.best['score']}, "
              f"{len(bad)} games dropped in all", flush=True)

    # --- re-checks: archive plans played again now and then (the game is not quite repeatable) ---
    def rechecks(self):
        try:
            return deque(sorted((json.loads(l) for l in open(self.recheck_path)), key=lambda r: r["after"]))
        except (OSError, ValueError):
            return deque()

    def recheck(self, entry, res):
        """An archive plan played once more: log it (rechecks.jsonl) and keep the lower result."""
        s = self.summary(res)
        row = {"after": self.n, "of": entry["id"], "was": entry["score"],
               "score": [value(res.gold, res.people), res.gold, res.people], "cell": list(cell_of(s)),
               "summary": s, "win": getattr(res, "win", None)}
        with open(self.recheck_path, "a") as f:
            f.write(json.dumps(row) + "\n")
        was = self.archive.best
        self.apply_recheck(row)
        if self.archive.best is not was:
            b = self.archive.best
            print(f"  ** best is now game {b['id']} at {b['score'][0]}: game {entry['id']} came out at "
                  f"{row['score']} when played again (logged {row['was']})", flush=True)

    def apply_recheck(self, row, count=True):
        """The archive entry of game row["of"], if it is still in, takes the lower of its score and
        the re-play's; if the re-play's town falls in another cell, it goes there (and stays only if
        it is that cell's best)."""
        if count:
            self.checked[0] += 1
        entry = next((x for x in self.archive.cells.values() if x["id"] == row["of"]), None)
        new = row["score"]
        if entry is None or tuple(new) >= tuple(entry["score"]):
            return
        if count:
            self.checked[1] += 1
        entry["score"] = list(new)
        cell = cell_of(row["summary"])          # (today's archive key, as _entry does)
        if cell != entry["cell"]:
            if count:
                self.checked[2] += 1
            del self.archive.cells[entry["cell"]]
            entry = dict(entry, cell=cell)
            old = self.archive.cells.get(cell)
            if old is None or tuple(old["score"]) < tuple(new):
                self.archive.cells[cell] = entry
        cells = self.archive.cells.values()
        self.archive.best = max(cells, key=lambda x: tuple(x["score"])) if cells else None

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
        for e in log_lines(self.log_path):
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
        self.verify()
        self.backfill()
        end = time.time() + hours * 3600 if hours else None
        flying = {}             # future -> a child (g, ops, parent, key, arms, first play) or ("recheck", entry)
        last = time.time()
        stop = False
        while True:
            children = sum(1 for v in flying.values() if v[0] != "recheck")
            more = not stop and (games is None or self.n + children < games) and (end is None or time.time() < end)
            while more and len(flying) < self.pool.alive():
                # A small share of games plays an archive plan again (Extract-ME style re-checks:
                # a lucky result that got in is found out and takes its lower value).
                if self.archive.cells and self.rng.random() < self.recheck_share:
                    e = self.rng.choice(list(self.archive.cells.values()))
                    flying[self.pool.submit(e["genome"])] = ("recheck", e)
                    continue
                g, ops, parent, key, arms = self.next_child()
                flying[self.pool.submit(g)] = (g, ops, parent, key, arms, None)
                children += 1
                more = games is None or self.n + children < games
            if not flying:
                break
            done, _ = wait(list(flying), return_when=FIRST_COMPLETED)
            for f in done:
                job = flying.pop(f)
                try:
                    res = f.result()
                except NoWindows as err:
                    if not stop:
                        print(f"  no game window left ({err}): stopping", flush=True)
                    stop = True
                    continue
                except Exception as err:
                    print("  a game failed:", str(err)[:200], flush=True)
                    if job[0] != "recheck":
                        self.seen.discard(job[3])       # (it was not played: it may come again)
                    continue
                if job[0] == "recheck":
                    self.recheck(job[1], res)
                    continue
                g, ops, parent, key, arms, first = job
                # A game repeats exactly since the agent's steady.rs (a 400-game test: 101 second
                # plays, none different), so one play counts. A share of the games the archive
                # would keep (--again) is still played once more as a standing check; should the
                # two differ, the lower counts and it is said aloud.
                if first is None and self.would_enter(res) and self.rng.random() < self.again_share:
                    if not stop:
                        flying[self.pool.submit(g)] = (g, ops, parent, key, arms, res)
                    continue
                if first is not None:
                    self.again[0] += 1
                    if (first.gold, first.people) != (res.gold, res.people):
                        self.again[1] += 1
                        print(f"  !! a second play came out different: {first.gold}/{first.people} then "
                              f"{res.gold}/{res.people} (key {key})", flush=True)
                        res = min(first, res, key=lambda r: (value(r.gold, r.people), r.gold, r.people))
                self.record(g, ops, parent, key, res, arms=arms, twice=first is not None, single=self.again_share < 1)
            if time.time() - last > 60:
                last = time.time()
                print(self.status(), flush=True)
        print("done:", self.status(), flush=True)


RULES_OF_A_RUN = ("near_all", "needs_market", "no_waits", "no_twins", "plain", "no_late", "home")


def apply_settings(st):
    """Set the module switches that decide how a plan becomes game commands (a run's settings.json;
    also for whoever replays the run's plans: why.py)."""
    if st.get("near_all"):
        G.NEAR_ALL = (int(st["near_all"]), frozenset())     # (granary and stockpile pieces too: the nearest tile next to their own kind)
    if st.get("no_waits"):
        G.NO_WAITS = True
    if st.get("no_twins"):
        from . import space
        space.TWINS = False
    if st.get("home"):
        from . import space
        space.HOME = int(st["home"])
    if st.get("needs_market"):
        G.MARKET = 77
    if st.get("plain"):
        M.NEAR_ON = False
        Archive.SMALLER = False


def settle(a):
    """A run keeps the settings it was started with (runs/train/NAME/settings.json): a resume takes
    them from there, whatever is on its command line, so a run cannot go on under other rules."""
    path = os.path.join(RUNS, a.name, "settings.json")
    if a.resume and os.path.exists(path):
        st = json.load(open(path))
        given = {k: getattr(a, k) for k in RULES_OF_A_RUN if getattr(a, k)}
        if given and given != {k: v for k, v in st.items() if v}:
            print(f"this run was started with {st}: those settings are used, not {given}", flush=True)
        for k in RULES_OF_A_RUN:
            setattr(a, k, st.get(k))
    else:
        st = {k: getattr(a, k) for k in RULES_OF_A_RUN}
        if not a.resume:
            os.makedirs(os.path.join(RUNS, a.name), exist_ok=True)
            json.dump(st, open(path, "w"))
    print("settings:", {k: v for k, v in st.items() if v} or "none", flush=True)
    apply_settings(st)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("name")
    ap.add_argument("--windows", type=int, default=6)
    ap.add_argument("--pids", type=int, nargs="*", help="use these game windows instead of opening --windows")
    ap.add_argument("--hours", type=float)
    ap.add_argument("--games", type=int)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--resume", action="store_true")
    ap.add_argument("--recheck", type=float, default=0.03, help="share of games that play an archive plan again")
    ap.add_argument("--again", type=float, default=0.05, help="share of games the archive would keep that are played a second time (a check that games repeat)")
    ap.add_argument("--plain", action="store_true", help="the search as the run econ3 had it: no late children, no nearest-free-tile builds, no smaller plan taking a cell (for comparisons)")
    ap.add_argument("--near-all", type=int, metavar="R", help="every build takes the nearest tile the game allows within R tiles (at most 40) of its own: a refused spot is not something a plan can do (give it again on --resume)")
    ap.add_argument("--needs-market", action="store_true", help="a plan with no marketplace in it gives no market orders (give it again on --resume)")
    ap.add_argument("--home", type=int, metavar="R", help="buildings are placed only within R tiles of the player's own first stockpile, not over the whole map")
    ap.add_argument("--no-twins", action="store_true", help="building types that differ only in looks (same kind, price and size) are offered once")
    ap.add_argument("--no-waits", action="store_true", help="lanes have no waits on a condition (rules do that work without holding a lane up; give it again on --resume)")
    ap.add_argument("--no-late", action="store_true", help="no children whose changes are all for the later game")
    ap.add_argument("--window", type=int, default=3000, help="children the operator bandit looks back over")
    a = ap.parse_args()
    settle(a)
    pids = a.pids or open_windows(a.windows)
    print("windows", pids, flush=True)
    set_role(pids, f"training {a.name}")        # the console groups the windows by this
    pool = Pool(pids)
    try:
        s = Search(a.name, pool, Space(), seed=a.seed, resume=a.resume, recheck=a.recheck, window=a.window, again=a.again, late=not (a.no_late or a.plain))
        s.run(games=a.games, hours=a.hours)
    finally:
        with pool.lock:
            live = [w.pid for w in pool.windows]
        set_role(sorted(set(pids) | set(live)), None)


if __name__ == "__main__":
    main()
