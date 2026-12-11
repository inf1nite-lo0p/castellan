"""The trainer's own tests: no game window needed.  python3 -m unittest discover -s tests -t .

Each test states a promise the search's logic makes. They run before every commit
(.git/hooks/pre-commit). What needs a real game is checked by shctrain/preflight.py.
"""
import collections
import contextlib
import io
import json
import os
import random
import shutil
import tempfile
import unittest
from concurrent.futures import Future

from shcbot import man
from shctrain import diagnose as D
from shctrain import genome as G
from shctrain import mutate as M
from shctrain import resume as R
from shctrain import search as S
from shctrain import staged as St
from shctrain import ties as T
from shctrain.evaluator import END
from shctrain.space import Space

SP = Space()


def plans(seed, n, changes=15):
    """n random plans, each put through `changes` random changes and fix()."""
    rng = random.Random(seed)
    for _ in range(n):
        g = M.random_genome(rng, SP)
        for _ in range(changes):
            M.OPS[rng.choice(list(M.OPS))](rng, SP, g)
        yield rng, M.fix(g, SP)


def all_steps(g):
    return [s for l in g["lanes"] for s in l] + [e[1] for e in g.get("timed", [])] + [s for r in g.get("rules") or [] for s in r["do"]]


class Settings(unittest.TestCase):
    """Module switches are put back after each test."""

    def setUp(self):
        self.keep = (G.NEAR_ALL, G.MARKET, M.NEAR_ON, S.Archive.SMALLER, G.NO_WAITS)

    def tearDown(self):
        G.NEAR_ALL, G.MARKET, M.NEAR_ON, S.Archive.SMALLER, G.NO_WAITS = self.keep


class Plans(Settings):
    def test_every_changed_plan_is_valid_and_fix_changes_nothing_more(self):
        for _, g in plans(1, 300):
            again = M.fix(G.copy(g), SP)
            self.assertEqual(G.commands(again), G.commands(g))
            self.assertLessEqual(len(g["lanes"]), G.LANES)
            for tick, _ in g.get("timed", []):
                self.assertTrue(0 <= tick < END)

    def test_ties_point_at_buildings_that_exist(self):
        for _, g in plans(2, 300):
            here = {(s[1], s[2], s[3]) for s in T.builds(g)}
            for t in g.get("ties") or []:
                self.assertIn(tuple(t["of"][1:4]) if t["of"][0] == "b" else tuple(t["of"]), here | {tuple(t["of"])})

    def test_key_is_equal_for_equal_plans_and_ignores_ties(self):
        for _, g in plans(3, 50):
            h = G.copy(g)
            h["ties"] = []
            self.assertEqual(G.key(g), G.key(h))


class Late(Settings):
    def test_a_late_change_never_acts_before_its_tick(self):
        """Timed and edit changes: the child's game cannot differ from the parent's before the tick."""
        rng = random.Random(5)
        seen = collections.Counter()
        for _ in range(1500):
            g = M.random_genome(rng, SP)
            parent, tick = G.copy(g), rng.choice(S.LATE_TICKS)
            kind = M.late(rng, SP, g, tick)
            M.fix(g, SP)
            seen[kind] += 1
            if kind in ("late_timed", "late_edit"):
                ticks = {str(i): [0] * len(l) for i, l in enumerate(parent["lanes"])}
                self.assertGreaterEqual(R.first_change(parent, ticks, g), tick, kind)
            if kind == "late_lane":
                waits = [s for l in g["lanes"] for s in l if s[:2] == ["wait", "tick"] and s[2] >= tick]
                self.assertTrue(waits)
        self.assertTrue(all(seen[k] > 50 for k in ("late_timed", "late_lane", "late_edit")), seen)


class Near(Settings):
    def test_plain_never_asks_for_a_nearby_tile(self):
        M.NEAR_ON = False
        for _, g in plans(6, 200):
            self.assertFalse([c for c in G.commands(g) if " near " in c])

    def test_near_all_every_build_looks_around(self):
        G.NEAR_ALL = (40, frozenset())
        n = 0
        for _, g in plans(7, 200):
            for s in all_steps(g):
                if s[0] == "build":
                    n += 1
                    self.assertIn(" near 40", G.command(s))
        self.assertGreater(n, 1000)

    def test_near_all_gives_the_step_nothing_to_choose(self):
        G.NEAR_ALL = (40, frozenset())
        rng = random.Random(8)
        g = M.random_genome(rng, SP)
        self.assertFalse(M.near(rng, SP, g))


class Market(Settings):
    PLAN = {"lanes": [[["build", 54, 10, 10], ["market", "sell", "wood", 5], ["tax", 4]]],
            "timed": [[500, ["market", "buy", "bread", 1]], [600, ["tax", 2]]],
            "rules": [{"when": ["gold", 100], "every": 50, "do": [["market", "sell", "stone", 1]]},
                      {"when": ["gold", 100], "every": 50, "do": [["market", "sell", "stone", 1], ["tax", 1]]}]}

    def test_no_marketplace_no_market_orders(self):
        G.MARKET = 77
        cmds = G.commands(self.PLAN)
        self.assertFalse([c for c in cmds if "market" in c])
        # The lane keeps its three steps (their numbers are what the trace and the diagnosis use).
        self.assertEqual(sum(c.startswith("queue #0") for c in cmds), 3)
        self.assertIn("rule #1 every 50 when gold 100 do tax 1", cmds)
        self.assertFalse([c for c in cmds if c.startswith("rule #0")])

    def test_with_a_marketplace_the_orders_are_given_as_written(self):
        g = G.copy(self.PLAN)
        g["timed"].append([5, ["build", 77, 20, 20]])
        plain = G.commands(g)
        G.MARKET = 77
        self.assertEqual(G.commands(g), plain)
        self.assertEqual(sum("market" in c for c in plain), 4)

    def test_off_by_default(self):
        self.assertIsNone(G.MARKET)
        self.assertEqual(sum("market" in c for c in G.commands(self.PLAN)), 4)

    def test_random_plans(self):
        G.MARKET = 77
        for _, g in plans(9, 300):
            has = any(s[0] == "build" and s[1] == 77 for s in all_steps(g))
            if not has:
                self.assertFalse([c for c in G.commands(g) if " market " in c or c.startswith("market")])


class Waits(Settings):
    def test_by_default_lanes_have_waits_on_conditions(self):
        self.assertTrue(any(G.idle_wait(s) for _, g in plans(11, 100) for l in g["lanes"] for s in l))

    def test_no_waits_no_lane_waits_of_any_kind_and_rules_stay(self):
        G.NO_WAITS = True
        rules, kinds = 0, collections.Counter()
        for rng, g in plans(12, 300):
            for _ in range(3):
                parent = G.copy(g)
                k = M.late(rng, SP, g, 9600)
                kinds[k] += 1
                M.fix(g, SP)
                if k:       # every late change is now timed: none can act before its tick
                    ticks = {str(i): [0] * len(l) for i, l in enumerate(parent["lanes"])}
                    self.assertGreaterEqual(R.first_change(parent, ticks, g), 9600, k)
            self.assertFalse([c for c in G.commands(g) if c.startswith("queue") and " wait " in c])
            rules += len(g.get("rules") or [])
        self.assertGreater(rules, 50)
        self.assertGreater(kinds["late_run"], 50)
        self.assertEqual(kinds["late_lane"], 0)


class Twins(unittest.TestCase):
    def test_types_that_differ_only_in_looks_are_offered_once(self):
        from shctrain import space
        full = Space()
        space.TWINS = False
        try:
            sp = Space()
        finally:
            space.TWINS = True
        key = lambda s, t: (s.types[t]["kind"], tuple(s.types[t].get("cost") or ()), s.types[t]["size"])
        self.assertEqual(len({key(sp, t) for t in sp.buildable}), len(sp.buildable))
        self.assertEqual({key(sp, t) for t in sp.buildable}, {key(full, t) for t in full.buildable})     # nothing lost but looks
        self.assertLess(len(sp.buildable), len(full.buildable))
        rng = random.Random(3)
        for _ in range(300):
            st = sp.build(rng)
            if st:
                self.assertIn(st[1], sp.buildable)


class Home(Settings):
    def test_every_spot_a_plan_can_hold_is_at_home_and_nothing_buildable_is_lost(self):
        from shctrain import space, ties as T
        full = Space()
        space.HOME = 100
        try:
            sp = Space()
            self.assertEqual(set(sp.buildable), set(full.buildable))        # stone, iron and farm ground are at home too
            px, py = sp.start_pile[:2]
            home = lambda x, y: max(abs(x - px), abs(y - py)) <= 100
            self.assertTrue(all(home(s[0], s[1]) for v in sp.sites.values() for s in v))
            self.assertLess(max(len(v) for v in sp.sites.values()), max(len(v) for v in full.sites.values()) / 2)
            ops = {**M.OPS, **T.OPS}
            for seed in range(4):
                rng = random.Random(seed)
                for _ in range(40):
                    g = M.random_genome(rng, sp)
                    for _ in range(25):
                        ops[rng.choice(list(ops))](rng, sp, g)
                    M.late(rng, sp, g, 9600)
                    M.fix(g, sp)
                    self.assertFalse([s for s in all_steps(g) if s[0] == "build" and not home(s[2], s[3])])
        finally:
            space.HOME = None


class RunSettings(Settings):
    def test_a_resume_uses_the_settings_the_run_was_started_with(self):
        import argparse
        tmp, keep = tempfile.mkdtemp(), S.RUNS
        S.RUNS = tmp
        try:
            new = lambda **kw: argparse.Namespace(**{"name": "r", "resume": False, "near_all": None, "needs_market": False, "no_waits": False, "no_twins": False, "plain": False, "no_late": False, "home": None, **kw})
            with contextlib.redirect_stdout(io.StringIO()):
                S.settle(new(near_all=40, needs_market=True, no_waits=True))
            self.assertEqual((G.NEAR_ALL, G.MARKET, G.NO_WAITS), ((40, frozenset()), 77, True))
            G.NEAR_ALL, G.MARKET, G.NO_WAITS = None, None, False
            a = new(resume=True)                # the flags forgotten on the command line
            with contextlib.redirect_stdout(io.StringIO()):
                S.settle(a)
            self.assertEqual((G.NEAR_ALL, G.MARKET, G.NO_WAITS), ((40, frozenset()), 77, True))
            self.assertEqual(a.near_all, 40)
        finally:
            S.RUNS = keep
            shutil.rmtree(tmp)


class Archive(Settings):
    @staticmethod
    def entry(i, score, steps, cell=(1, 1, 1, 1)):
        return {"id": i, "cell": cell, "score": score, "genome": {"lanes": [[["tax", 1]] * steps], "timed": []}}

    def test_higher_score_takes_the_cell_lower_does_not(self):
        a = S.Archive()
        self.assertEqual(a.offer(self.entry(0, [10.0, 100, 10], 5)), "new")
        self.assertIsNone(a.offer(self.entry(1, [9.0, 90, 10], 1)))
        self.assertEqual(a.offer(self.entry(2, [11.0, 110, 10], 9)), "better")
        self.assertEqual(a.cells[(1, 1, 1, 1)]["id"], 2)

    def test_same_result_smaller_plan_takes_the_cell_and_is_not_a_find(self):
        a = S.Archive()
        a.offer(self.entry(0, [10.0, 100, 10], 5))
        self.assertIsNone(a.offer(self.entry(1, [10.0, 100, 10], 3)))
        self.assertEqual(a.cells[(1, 1, 1, 1)]["id"], 1)
        self.assertIsNone(a.offer(self.entry(2, [10.0, 100, 10], 4)))        # larger: stays
        self.assertEqual(a.cells[(1, 1, 1, 1)]["id"], 1)
        self.assertEqual(a.best["id"], 1)

    def test_plain_keeps_the_first(self):
        S.Archive.SMALLER = False
        a = S.Archive()
        a.offer(self.entry(0, [10.0, 100, 10], 5))
        a.offer(self.entry(1, [10.0, 100, 10], 3))
        self.assertEqual(a.cells[(1, 1, 1, 1)]["id"], 0)


class Score(unittest.TestCase):
    def test_the_score_rule(self):
        self.assertEqual(S.value(13017, 300), 100.0)
        self.assertEqual(S.value(13017, 304), 100.0)            # past 300 people only gold counts
        self.assertEqual(S.value(13017, 600), 100.0)
        self.assertEqual(S.value(0, 300), 0.0)
        self.assertEqual(S.value(-50, 300), 0.0)
        self.assertEqual(S.value(13017, 75), 50.0)
        self.assertGreater(S.value(26034, 300), 100.0)


class FakeResult:
    """A made-up game: more builds, more people; a late timed step adds people from its tick on."""

    def __init__(self, g, end):
        steps = all_steps(g)
        n = sum(s[0] == "build" for s in steps)
        self.end, self.checks = end, {}
        for t in range(2400, end + 1, 2400):
            ppl = 4 + min(n, 30) + sum(3 for tt, _ in g.get("timed", []) if 2400 < tt <= t)
            self.checks[t] = {"gold": 3000 - 20 * n + t // 20, "people": ppl, "housing": 8 + ppl, "popularity": {"food": n % 5 - 2}, "stock": {}}
        self.gold, self.people = self.checks[end]["gold"], self.checks[end]["people"]
        self.stock, self.trace, self.lane_ticks, self.buildings, self.failed, self.secs, self.pid, self.map = {}, [], {}, [], 0, 1, 1, None

    def summary(self):
        return {"gold": self.gold, "people": self.people, "failed": 0, "steps": 0, "secs": 1, "pid": 1,
                "checks": {t: [c["gold"], c["people"], c["housing"]] for t, c in self.checks.items()}, "stock": {}}

    def replay_file(self, title):
        return {}


class FakePool:
    def alive(self):
        return 4

    def submit(self, g, dense=False, end=None):
        f = Future()
        f.set_result(FakeResult(g, end or END))
        return f


class Staged(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.keep = (S.RUNS, man.QUEUE, S.REPLAYS, D.diagnose, St.MIN, St.MAX)
        S.RUNS, man.QUEUE, S.REPLAYS = self.tmp, type(man.QUEUE)(self.tmp), self.tmp
        D.diagnose = lambda res, sp: {"hints": [], "blocked": [], "ticks": {}}
        St.MIN, St.MAX = 30, 60

    def tearDown(self):
        S.RUNS, man.QUEUE, S.REPLAYS, D.diagnose, St.MIN, St.MAX = self.keep
        shutil.rmtree(self.tmp)

    def test_a_whole_staged_run(self):
        with contextlib.redirect_stdout(io.StringIO()):
            st = St.Staged("t", FakePool(), SP, seed=1)
            st.run(games=900)
        log = list(S.log_lines(os.path.join(self.tmp, "t", "games.jsonl")))
        self.assertEqual(len(log), 900)
        self.assertEqual([e["id"] for e in log], list(range(900)))
        by = {e["id"]: e for e in log}
        # every stage was played, and each game ended at its stage's tick
        self.assertEqual({e["stage"] for e in log}, set(range(len(St.STAGES))))
        for e in log:
            self.assertEqual(e["end"], St.STAGES[e["stage"]])
            self.assertEqual(e["score"][0], S.value(e["score"][1], e["score"][2]))
        # a later stage's game descends from a town of the stage before, and its changes cannot
        # act before that stage's end
        for e in log:
            if e["stage"] == 0:
                continue
            self.assertIsNotNone(e["parent"])
            if e["ops"] == ["carry"]:
                self.assertEqual(G.key(e["genome"]), G.key(by[e["parent"]]["genome"]))
                self.assertEqual(by[e["parent"]]["stage"], e["stage"] - 1)
            elif "late_lane" not in e["ops"]:
                p = by[e["parent"]]
                ticks = {str(i): [0] * len(l) for i, l in enumerate(p["genome"]["lanes"])}
                self.assertGreaterEqual(R.first_change(p["genome"], ticks, e["genome"]), St.STAGES[e["stage"] - 1])
        # game time is what was played
        self.assertAlmostEqual(st.cost, sum(e["end"] for e in log) / END, places=6)
        # the chart file has the whole games only
        rows = open(os.path.join(self.tmp, "train-t.csv")).read().splitlines()[1:]
        self.assertEqual(len(rows), sum(e["end"] == END for e in log))
        # a resume finds the same towns and the same game time
        with contextlib.redirect_stdout(io.StringIO()):
            again = St.Staged("t", FakePool(), SP, seed=2, resume=True)
        self.assertEqual([sorted(a) for a in again.archives], [sorted(a) for a in st.archives])
        self.assertAlmostEqual(again.cost, st.cost, places=6)
        self.assertEqual(again.n, 900)

    def test_cost_budget_stops_the_run(self):
        with contextlib.redirect_stdout(io.StringIO()):
            st = St.Staged("c", FakePool(), SP, seed=3)
            st.run(cost=40)
        self.assertGreaterEqual(st.cost, 40)
        self.assertLess(st.cost, 46)


if __name__ == "__main__":
    unittest.main()

