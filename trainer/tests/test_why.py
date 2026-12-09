"""why.py: each step of a plan followed back to the game that first had it, and the plans with one
part taken out. Small hand-made logs; no game window."""
import collections
import contextlib
import io
import json
import os
import shutil
import tempfile
import unittest
from concurrent.futures import Future

from shctrain import genome as G
from shctrain import search as S
from shctrain import why as W

TAX = ["tax", 2]
B = lambda x: ["build", 51, x, 100]


def game(i, parent, lanes, timed=(), rules=None, ops=("add_build",), score=None):
    g = {"lanes": [list(map(list, l)) for l in lanes], "timed": [list(e) for e in timed]}
    if rules is not None:
        g["rules"] = rules
    return {"id": i, "parent": parent, "ops": list(ops), "score": score or [10.0 + i, 1000 + i, 10 + i], "genome": g}


def rule(do, every=100):
    return {"when": ["wood", 5], "every": every, "times": None, "do": [list(s) for s in do]}


def log_of(*games):
    return {e["id"]: e for e in games}


def origins(log, gid):
    rep = W.report("t", W.chain_of(log, gid))
    return rep, {(s["kind"], s.get("lane"), s.get("pos"), s.get("index"), s.get("rule")): s["origin"] for s in rep["steps"]}


class Matching(unittest.TestCase):
    def test_repeated_identical_steps_each_have_their_own_origin(self):
        # one tax 2 in game 0, a second in game 1 (at the end), a third in game 2 (at the start)
        log = log_of(game(0, None, [[TAX, B(1)]], ops=["random"]),
                     game(1, 0, [[TAX, B(1), TAX]]),
                     game(2, 1, [[TAX, TAX, B(1), TAX]]))
        rep, o = origins(log, 2)
        lane = [(s["pos"], s["origin"], s["back"]) for s in rep["steps"] if s["kind"] == "lane"]
        taxes = sorted((p, org) for p, org, _ in lane if rep["steps"][p]["text"] == "tax 2")
        self.assertEqual(sorted(org for _, org in taxes), [0, 1, 2])
        self.assertEqual(len({org for _, org in taxes}), 3)
        # the build kept its origin, two generations back
        self.assertIn((2, 0, 2), lane)

    def test_a_step_added_in_generation_k_is_attributed_to_k(self):
        lanes = [[B(1)]]
        games = [game(0, None, lanes, ops=["random"])]
        for k in range(1, 6):
            lanes = [lanes[0] + [B(10 + k)]]
            games.append(game(k, k - 1, lanes))
        rep, _ = origins(log_of(*games), 5)
        for s in rep["steps"]:
            x = int(s["text"].split()[2])
            want = 0 if x == 1 else x - 10
            self.assertEqual(s["origin"], want, s["text"])
            self.assertEqual(s["back"], 5 - want)
            if want:
                self.assertEqual((s["before"], s["after"]), (10.0 + want - 1, 10.0 + want))
            else:
                self.assertIsNone(s["before"])

    def test_a_changed_step_is_new_and_a_removed_one_is_counted(self):
        log = log_of(game(0, None, [[B(1), B(2), TAX]], ops=["random"]),
                     game(1, 0, [[B(1), B(3), TAX]], ops=["resite"]),
                     game(2, 1, [[B(1), B(3)]], ops=["remove"]))
        rep, _ = origins(log, 2)
        self.assertEqual([s["origin"] for s in rep["steps"]], [0, 1])
        self.assertEqual([(c["id"], c["added"], c["removed"]) for c in rep["lineage"]], [(0, None, None), (1, 1, 1), (2, 0, 1)])

    def test_moved_steps_keep_their_history(self):
        # a step moved to another lane, and one moved from a lane into a rule
        log = log_of(game(0, None, [[B(1), B(2)], [TAX]], rules=[rule([B(9)])], ops=["random"]),
                     game(1, 0, [[B(1)], [TAX, B(2)]], rules=[rule([B(9)])], ops=["move"]),
                     game(2, 1, [[B(1)], [B(2)]], rules=[rule([B(9), TAX])], ops=["rule_from_lane"]))
        rep, _ = origins(log, 2)
        by = {(s["kind"], s["text"]): s["origin"] for s in rep["steps"]}
        self.assertEqual(by[("lane", G.command(B(2)))], 0)
        self.assertEqual(by[("action", "tax 2")], 0)
        self.assertEqual(by[("action", G.command(B(9)))], 0)

    def test_an_emptied_lane_that_was_dropped_does_not_break_the_line(self):
        log = log_of(game(0, None, [[B(1)], [B(2)], [B(3), TAX]], ops=["random"]),
                     game(1, 0, [[B(1)], [B(3), TAX]], ops=["remove"]))
        rep, _ = origins(log, 1)
        self.assertEqual([s["origin"] for s in rep["steps"]], [0, 0, 0])

    def test_rules_timed_and_settings(self):
        log = log_of(game(0, None, [[B(1)]], timed=[[500, TAX], [900, TAX]], rules=[rule([B(5), B(6)])], ops=["random"]),
                     game(1, 0, [[B(1)]], timed=[[500, TAX], [900, TAX], [700, TAX]], rules=[rule([B(5), B(6)], every=200)],
                          ops=["rule_every", "add_timed"]))
        rep, _ = origins(log, 1)
        timed = [(s["tick"], s["origin"]) for s in rep["steps"] if s["kind"] == "timed"]
        self.assertEqual(timed, [(500, 0), (900, 0), (700, 1)])
        r = next(s for s in rep["steps"] if s["kind"] == "rule")
        self.assertEqual((r["origin"], r["settings_since"]), (0, 1))
        self.assertEqual([s["origin"] for s in rep["steps"] if s["kind"] == "action"], [0, 0])

    def test_groups_are_the_steps_of_one_arrival(self):
        log = log_of(game(0, None, [[B(1)]], ops=["random"]),
                     game(1, 0, [[B(1), B(2), TAX]]))
        rep, _ = origins(log, 1)
        self.assertEqual({gr["id"]: gr["steps"] for gr in rep["groups"]}, {0: [0], 1: [1, 2]})


class Removals(unittest.TestCase):
    G0 = {"lanes": [[TAX, B(1), TAX, TAX], [B(2)]], "timed": [[500, TAX], [600, ["rations", 2]]],
          "rules": [rule([B(5), TAX, B(6)]), rule([TAX])]}

    def all_parts(self, g):
        return collections.Counter(t for _, t in W.parts(g))

    def test_each_removal_takes_out_exactly_one_part_instance(self):
        g = self.G0
        before = self.all_parts(g)
        for uid, text in W.parts(g):
            if uid[0] == "rule":
                continue
            out = W.without(g, [uid])
            if uid[0] == "act" and len(g["rules"][uid[1]]["do"]) == 1:      # (a rule with no action left goes)
                self.assertEqual(len(out["rules"]), len(g["rules"]) - 1)
                continue
            gone = before - self.all_parts(out)
            self.assertEqual(gone, collections.Counter([text]), uid)
            self.assertEqual(G.size(out), G.size(g) - 1, uid)
        # the second of three identical tax steps: the others stay where they are
        out = W.without(g, [("lane", 0, 2)])
        self.assertEqual(out["lanes"][0], [TAX, B(1), TAX])
        self.assertEqual(out["lanes"][1], [B(2)])
        self.assertEqual(g["lanes"][0], [TAX, B(1), TAX, TAX])       # the plan itself is untouched

    def test_a_rule_goes_whole_and_an_emptied_rule_goes(self):
        g = self.G0
        out = W.without(g, [("rule", 0)])
        self.assertEqual(out["rules"], [rule([TAX])])
        out = W.without(g, [("act", 1, 0)])
        self.assertEqual(len(out["rules"]), 1)

    def test_an_emptied_lane_keeps_the_others_numbers(self):
        out = W.without({"lanes": [[B(1)], [B(2)]], "timed": []}, [("lane", 0, 0)])
        self.assertEqual(out["lanes"], [[], [B(2)]])
        self.assertEqual(G.commands(out), ["at 1 tax 3", "queue #1 " + G.command(B(2))])

    def test_what_is_played(self):
        g = self.G0
        todo = W.removals(g, {0: [("lane", 0, 0)], 1: [("lane", 0, 1), ("timed", 0)]})
        names = [n for n, _ in todo]
        # every lane and timed step, both rules, the actions of the rule with several only, and
        # the group of two (not the group of one)
        self.assertEqual(sum(n[0] == "lane" for n in names), 5)
        self.assertEqual(sum(n[0] == "timed" for n in names), 2)
        self.assertEqual(sum(n[0] == "rule" for n in names), 2)
        self.assertEqual([n for n in names if n[0] == "act"], [("act", 0, 0), ("act", 0, 1), ("act", 0, 2)])
        self.assertEqual([n for n in names if n[0] == "group"], [("group", 1)])
        self.assertEqual(len(set(names)), len(names))

    def test_fix_is_used_only_when_it_changes_what_the_plan_does(self):
        g = {"lanes": [[B(1), TAX]], "timed": []}
        plan, extra = W.valid(W.without(g, [("lane", 0, 1)]))
        self.assertEqual(extra, [])
        self.assertEqual(plan, {"lanes": [[B(1)]], "timed": []})

    def test_verdicts(self):
        base = {"gold": 5000, "people": 70, "score": S.value(5000, 70)}
        v = lambda gold, people: W._worth(base, gold, people, [])
        self.assertEqual(v(5000, 70)["verdict"], "no effect")
        self.assertTrue(v(5000, 70)["dead"])
        self.assertEqual(v(5500, 70)["verdict"], "hurts")
        self.assertEqual(v(4990, 70)["verdict"], "helps")
        self.assertEqual(v(2000, 40)["verdict"], "needed")
        self.assertFalse(v(4990, 70)["dead"])


class FakeResult:
    def __init__(self, g):
        n = G.size(g)
        self.gold, self.people = 1000 + 10 * n, 20 + n


class FakePool:
    def __init__(self):
        self.plans = []

    def submit(self, g, dense=False, end=None):
        self.plans.append(g)
        f = Future()
        f.set_result(FakeResult(g))
        return f


class Settings(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.keep = (S.RUNS, G.NEAR_ALL, G.MARKET, G.NO_WAITS)
        S.RUNS = self.tmp

    def tearDown(self):
        S.RUNS, G.NEAR_ALL, G.MARKET, G.NO_WAITS = self.keep
        shutil.rmtree(self.tmp)

    def test_a_run_is_replayed_under_its_own_settings(self):
        os.makedirs(os.path.join(self.tmp, "r"))
        json.dump({"near_all": 40, "needs_market": True, "no_waits": True, "plain": None, "no_late": None},
                  open(os.path.join(self.tmp, "r", "settings.json"), "w"))
        used = W.settings("r")
        self.assertEqual(used, {"near_all": 40, "needs_market": True, "no_waits": True})
        self.assertEqual(G.NEAR_ALL[0], 40)
        self.assertTrue(G.NO_WAITS)
        self.assertIsNotNone(G.MARKET)

    def test_no_settings_file_is_the_defaults(self):
        os.makedirs(os.path.join(self.tmp, "old"))
        self.assertEqual(W.settings("old"), {})
        self.assertIsNone(G.NEAR_ALL)
        self.assertFalse(G.NO_WAITS)


class Measure(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.keep = S.RUNS
        S.RUNS = self.tmp

    def tearDown(self):
        S.RUNS = self.keep
        shutil.rmtree(self.tmp)

    def test_a_whole_measurement_and_its_file(self):
        log = log_of(game(0, None, [[B(1)]], ops=["random"]),
                     game(1, 0, [[B(1), B(2), TAX]], rules=[rule([B(5), B(6)])]))
        e = log[1]
        e["score"] = [S.value(1050, 25), 1050, 25]          # what the fake gives the whole plan
        rep = W.report("t", W.chain_of(log, 1))
        pool = FakePool()
        W.measure(rep, e["genome"], pool, log=lambda m: None)
        b = rep["baseline"]
        self.assertTrue(b["same_as_log"] and b["repeats"])
        # 2 plays unchanged, 3 lane steps, 1 rule, 2 actions, 1 group of more than one (game 1),
        # and 2 plays unchanged at the end
        self.assertEqual(len(pool.plans), 2 + 3 + 1 + 2 + 1 + 2)
        self.assertTrue(b["steady"])
        self.assertEqual(rep["progress"]["done"], rep["progress"]["total"])
        for s in rep["steps"]:
            self.assertIsNotNone(s["worth"])
            self.assertEqual(s["worth"]["d_people"], -(2 if s["kind"] == "rule" else 1))
        g1 = next(gr for gr in rep["groups"] if gr["id"] == 1)
        # game 1 brought two lane steps and the rule with its two actions: four steps taken out
        self.assertEqual(len(g1["steps"]), 5)
        self.assertEqual(g1["worth"]["d_people"], -4)
        path = W.save(rep)
        self.assertEqual(json.load(open(path))["game"]["id"], 1)
        with contextlib.redirect_stdout(io.StringIO()) as out:
            W.text(json.load(open(path)))
        self.assertIn("dead weight", out.getvalue())

    def test_a_cut_off_run_goes_on_where_it_stopped(self):
        log = log_of(game(0, None, [[B(1)]], ops=["random"]),
                     game(1, 0, [[B(1), B(2), TAX]]))
        log[1]["score"] = [S.value(1030, 23), 1030, 23]
        first = W.report("t", W.chain_of(log, 1))
        W.measure(first, log[1]["genome"], FakePool(), log=lambda m: None)
        old = json.loads(json.dumps(first))
        old["steps"][1]["worth"] = None             # as if cut off before this one was played
        again = W.report("t", W.chain_of(log, 1))
        pool = FakePool()
        W.measure(again, log[1]["genome"], pool, log=lambda m: None, old=old)
        self.assertEqual(len(pool.plans), 2 + 1 + 2)    # unchanged twice, the one missing, twice at the end
        self.assertEqual([s["worth"] for s in again["steps"]], [s["worth"] for s in first["steps"]])
        # a plan that now plays differently is measured again whole
        old["baseline"]["gold"] += 1
        pool = FakePool()
        W.measure(W.report("t", W.chain_of(log, 1)), log[1]["genome"], pool, log=lambda m: None, old=old)
        self.assertEqual(len(pool.plans), 2 + 4 + 2)

    def test_a_baseline_that_is_not_the_logged_one_is_said(self):
        log = log_of(game(0, None, [[B(1)]], ops=["random"]))
        rep = W.report("t", W.chain_of(log, 0))
        said = []
        W.measure(rep, log[0]["genome"], FakePool(), log=said.append)
        self.assertFalse(rep["baseline"]["same_as_log"])
        self.assertTrue(any("does not give the logged result" in m for m in said))
        self.assertEqual(rep["baseline"]["gold"], 1010)


if __name__ == "__main__":
    unittest.main()
