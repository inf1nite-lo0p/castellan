"""Branch games (shctrain/branch.py, rl.py's "branches" setting): a game played again with one
decision forced. Needs torch: run with the .venv-learn environment."""
import json
import os
import shutil
import tempfile
import types
import unittest
from unittest import mock

try:
    import torch
except ImportError:
    torch = None

if torch is not None:
    import numpy as np
    from shctrain import branch as B
    from shctrain import learn as L
    from shctrain import rl
    from shctrain import search as S
    from tests.test_policy_io import GOLDEN

ACTIONS = ["nothing", "build 50 near keep", "build 50 near trees", "build 54 near keep", "build 54 near trees", "build 54 near stone",
           "tax 0", "tax 1", "market buy wood 1", "market buy wood 5", "market sell wood 1", "sleep 3 on", "sleep 3 off"]


def fake_game(policy, t=10, d=6, seed=0, forced=None, impossible=False):
    """A record as rl.game gives it, its moves drawn by the policy."""
    g = torch.Generator().manual_seed(seed)
    obs = torch.randn(t, d, generator=g)
    mask = (torch.rand(t, len(ACTIONS), generator=g) > 0.3).float()
    mask[:, 0] = 1
    with torch.no_grad():
        dist = policy.dist(obs, mask)
        a = dist.sample()
        lp = dist.log_prob(a)
    flags = np.zeros(t, dtype=np.uint8)
    if forced is not None:
        flags[forced] = rl.FLAG_FORCED
    if impossible:
        flags[3] = rl.FLAG_FORCE_NOT_POSSIBLE
    return {"obs": obs.numpy(), "mask": mask.numpy(), "action": a.numpy(), "logp": lp.numpy(), "n": t,
            "gold": np.linspace(3000, 3000 + 400 * seed, t), "people": np.linspace(4, 40 + seed, t), "tick": np.arange(t) * 100 + 100,
            "accepted": np.ones(t, dtype=np.uint8), "x": -np.ones(t), "y": -np.ones(t), "dropped": np.zeros(t, dtype=np.uint8),
            "end": (3500 + 400 * seed, 42 + seed), "flags": flags, "forced": (flags & rl.FLAG_FORCED) != 0, "force_not_possible": (flags & rl.FLAG_FORCE_NOT_POSSIBLE) != 0}


@unittest.skipIf(torch is None, "torch is not installed here")
class Records(unittest.TestCase):
    def test_the_forced_flags_are_read_into_their_own_arrays(self):
        rec = bytearray(GOLDEN + GOLDEN[64:])
        size = len(GOLDEN) - 64
        rec[64 + 29] = 6 | rl.FLAG_FORCED                   # (the golden record's flags are 6)
        rec[64 + size + 29] = 6 | rl.FLAG_FORCE_NOT_POSSIBLE
        d = tempfile.mkdtemp()
        try:
            p = os.path.join(d, "f.rec")
            open(p, "wb").write(bytes(rec))
            _, g = rl.game(p)
        finally:
            shutil.rmtree(d)
        self.assertEqual(g["forced"].tolist(), [True, False])
        self.assertEqual(g["force_not_possible"].tolist(), [False, True])
        self.assertEqual(rl.forced_at(g), (0, True))


@unittest.skipIf(torch is None, "torch is not installed here")
class Neutral(unittest.TestCase):
    def test_only_possible_moves_and_each_kind_as_likely(self):
        allowed = np.zeros(len(ACTIONS))
        allowed[[1, 2, 3, 4, 5, 7, 11]] = 1                  # five builds, one tax, one sleep
        rng = np.random.default_rng(3)
        got = [B.neutral(ACTIONS, allowed, rng) for _ in range(6000)]
        self.assertTrue(all(allowed[a] for a in got))
        share = lambda acts: sum(a in acts for a in got) / len(got)
        for acts in ([1, 2, 3, 4, 5], [7], [11]):           # build, tax, sleep: a third each
            self.assertAlmostEqual(share(acts), 1 / 3, delta=0.03)
        # within build: each building type as likely (50 has two anchors, 54 three)
        self.assertAlmostEqual(share([1, 2]) / share([1, 2, 3, 4, 5]), 0.5, delta=0.04)
        self.assertIsNone(B.neutral(ACTIONS, np.zeros(len(ACTIONS)), rng))

    def test_a_branch_is_drawn_from_the_records_own_decisions_and_mask(self):
        torch.manual_seed(0)
        g = fake_game(L.Policy(6, len(ACTIONS), 8))
        rng = np.random.default_rng(1)
        for _ in range(200):
            k, a = B.pick(g, ACTIONS, rng)
            self.assertTrue(0 <= k < g["n"])
            self.assertEqual(g["mask"][k][a], 1)


@unittest.skipIf(torch is None, "torch is not installed here")
class Masked(unittest.TestCase):
    def setUp(self):
        torch.manual_seed(4)
        self.policy = L.Policy(6, len(ACTIONS), 8)
        self.critic = L.Critic(6, 8)
        self.games = [fake_game(self.policy, seed=s) for s in range(3)]

    def learn(self, games, seed=9):
        p, c = L.Policy(6, len(ACTIONS), 8), L.Critic(6, 8)
        p.load_state_dict(self.policy.state_dict())
        c.load_state_dict(self.critic.state_dict())
        b = L.batch(games, c)
        torch.manual_seed(seed)
        info = L.improve(p, c, torch.optim.Adam(p.parameters(), 1e-2), b, epochs=3, size=8, target_kl=10.0, vopt=torch.optim.Adam(c.parameters(), 1e-2))
        return p, c, info

    def test_no_branch_game_no_use_column(self):
        self.assertNotIn("use", L.batch(self.games, self.critic))

    def test_the_forced_decision_and_those_before_it_are_marked_unused(self):
        b = L.batch(self.games + [{**fake_game(self.policy, seed=5, forced=4), "learn_from": 5}], self.critic)
        self.assertEqual(b["use"].tolist(), [1.0] * 30 + [0.0] * 5 + [1.0] * 5)

    def test_a_branch_games_prefix_moves_nothing(self):
        # Two batches alike but for the branch game's decisions up to K (what was seen, chosen,
        # its chance, its scores): the networks learn exactly the same.
        br = {**fake_game(self.policy, seed=5, forced=4), "learn_from": 5}
        other = {k: (v.copy() if isinstance(v, np.ndarray) else v) for k, v in br.items()}
        other["obs"][:5] = np.random.default_rng(2).standard_normal((5, 6))
        other["action"][:5] = 0
        other["logp"][:5] = -0.1
        other["gold"][:5] = 9999
        p1, c1, _ = self.learn(self.games + [br])
        p2, c2, _ = self.learn(self.games + [other])
        for a, b in zip(list(p1.parameters()) + list(c1.parameters()), list(p2.parameters()) + list(c2.parameters())):
            self.assertTrue(torch.equal(a, b))
        # ... while a change after K does move them
        other["obs"][7] += 1.0
        p3, _, _ = self.learn(self.games + [other])
        self.assertFalse(all(torch.equal(a, b) for a, b in zip(p1.parameters(), p3.parameters())))

    def test_learning_from_the_whole_of_a_branch_game_is_learning_as_before(self):
        p1, c1, i1 = self.learn(self.games)
        p2, c2, i2 = self.learn([{**g, "learn_from": 0} for g in self.games])
        for a, b in zip(list(p1.parameters()) + list(c1.parameters()), list(p2.parameters()) + list(c2.parameters())):
            self.assertTrue(torch.equal(a, b))
        self.assertEqual(i1, i2)


class FakeResult(types.SimpleNamespace):
    def summary(self):
        return {}


@unittest.skipIf(torch is None, "torch is not installed here")
class Rounds(unittest.TestCase):
    """learn_round and play_round on a Run with no windows: rl.game, the replays and the drift
    are stood in for."""

    def setUp(self):
        self.dir = tempfile.mkdtemp()
        torch.manual_seed(1)
        self.policy = L.Policy(6, len(ACTIONS), 8)
        self.recs = {}

    def tearDown(self):
        shutil.rmtree(self.dir)

    def run_(self, **st):
        r = object.__new__(rl.Run)
        r.dir, r.name, r.st = self.dir, "t", {**rl.DEFAULTS, "epochs": 2, "batch": 8, **st}
        os.makedirs(os.path.join(self.dir, "rec"), exist_ok=True)
        r.spec = {"actions": ACTIONS, "obs": [f"o{i}" for i in range(6)], "n_obs": 6, "n_act": len(ACTIONS), "hash": 1}
        r.space = types.SimpleNamespace(types={50: {"name": "Hut", "cost": [5]}, 54: {"name": "Church", "cost": [0, 100]}})
        r.policy, r.critic, r.curious = self.policy, L.Critic(6, 8), L.Curiosity(6)
        r.opt, r.vopt = torch.optim.Adam(r.policy.parameters(), 1e-3), torch.optim.Adam(r.critic.parameters(), 1e-3)
        r.round, r.games, r.best, r.progress, r.device = 0, 0, None, None, "cpu"
        r.net, r.weights = os.path.join(self.dir, "net.pt"), os.path.join(self.dir, "w.bin")
        r.replay = lambda *a: None
        r.drift = lambda: {}
        return r

    def played(self, scores, branch=None):
        out = []
        for i, (gold, people) in enumerate(scores):
            rec = os.path.join(self.dir, "rec", f"g{i:07d}.rec")
            self.recs[rec] = fake_game(self.policy, seed=i)
            out.append(("play", 100 + i, rec, FakeResult(gold=gold, people=people, army=None, wealth=None, checks={}, trace=[])))
        if branch:
            rec = os.path.join(self.dir, "rec", "b00000-000.rec")
            self.recs[rec] = fake_game(self.policy, seed=7, forced=branch.get("at"), impossible=branch.get("impossible", False))
            out.append(("branch", 100, rec, FakeResult(gold=branch["gold"], people=branch["people"], army=None, wealth=None, checks={}, trace=[])))
        return out

    def learn_round(self, run, played):
        seen = []
        real = L.improve

        def improve(policy, critic, opt, b, **kw):
            seen.append(b)
            return real(policy, critic, opt, b, **kw)
        with mock.patch.object(rl, "game", lambda p: (None, self.recs[p])), mock.patch.object(rl.L, "improve", improve):
            line = run.learn_round(played)
        rows = [json.loads(x) for x in open(os.path.join(self.dir, "games.jsonl"))]
        return line, rows, seen[0]

    def test_no_branches_plays_and_learns_as_before(self):
        run = self.run_()
        self.assertEqual(run.st["branches"], 0)
        calls = []
        run.write_weights = lambda path=None: open(run.weights, "wb").write(b"w")
        run.play_jobs = lambda jobs: calls.append(jobs) or [(k, s, r, None) for k, s, r in jobs]
        run.branch_jobs = lambda *a: self.fail("no branch games with branches 0")
        run.play_round(4)
        self.assertEqual(len(calls), 1)
        self.assertEqual([j[0] for j in calls[0]], ["greedy"] + ["play"] * 4)
        self.assertTrue(all(len(j) == 3 for j in calls[0]))
        line, rows, b = self.learn_round(run, self.played([(5000, 100), (6000, 120)]))
        self.assertNotIn("use", b)
        self.assertNotIn("branches", line)
        self.assertEqual(len(b["obs"]), 20)
        self.assertFalse(any("branch" in r for r in rows))

    def test_branch_games_are_tagged_learned_after_k_and_kept_out_of_the_figures(self):
        run = self.run_(branches=1)
        run.forced = {os.path.join(self.dir, "rec", "b00000-000.rec"): {"of": 0, "k": 6, "tick": 700, "a": 6, "action": "tax 0", "drawn": "nothing", "reseed": 5}}
        line, rows, b = self.learn_round(run, self.played([(5000, 100), (6000, 120)], branch={"at": 6, "gold": 20000, "people": 300}))
        tagged = [r for r in rows if "branch" in r]
        self.assertEqual(len(rows), 3)
        self.assertEqual(len(tagged), 1)
        self.assertEqual(tagged[0]["branch"]["forced"], True)
        self.assertEqual(tagged[0]["branch"]["k"], 6)
        self.assertEqual(tagged[0]["ops"], ["branch"])
        # the branch game scored best by far, and is in no figure of the round
        mine = sorted([S.value(5000, 100), S.value(6000, 120)])
        self.assertEqual(line["mean"], round(float(np.mean(mine)), 2))
        self.assertEqual(line["top"][0], mine[-1])
        self.assertEqual(run.best[0], mine[-1])
        self.assertEqual(line["branches"], {"n": 1, "forced": 1, "not_possible": 0, "mean": S.value(20000, 300)})
        # learned from: both games whole, the branch game (last) after K: its decisions 7, 8, 9
        self.assertEqual(b["use"].tolist(), [1.0] * 20 + [0.0] * 7 + [1.0] * 3)

    def test_a_branch_whose_force_was_not_possible_is_not_learned_from(self):
        run = self.run_(branches=1)
        run.forced = {os.path.join(self.dir, "rec", "b00000-000.rec"): {"of": 0, "k": 3, "tick": 400, "a": 6, "action": "tax 0", "drawn": "nothing", "reseed": 5}}
        line, rows, b = self.learn_round(run, self.played([(5000, 100), (6000, 120)], branch={"at": None, "impossible": True, "gold": 1, "people": 4}))
        self.assertNotIn("use", b)
        self.assertEqual(len(b["obs"]), 20)
        self.assertEqual(line["branches"]["forced"], 0)
        self.assertEqual(line["branches"]["not_possible"], 1)
        self.assertEqual([r["branch"]["forced"] for r in rows if "branch" in r], [False])

    def test_branch_jobs_replay_a_rounds_game_with_one_neutral_force(self):
        run = self.run_(branches=3)
        played = self.played([(5000, 100), (6000, 120)])
        got = []
        run.play_jobs = lambda jobs: got.extend(jobs) or []
        with mock.patch.object(rl, "game", lambda p: (None, self.recs[p])):
            run.branch_jobs(played, 3)
        self.assertEqual(len(got), 3)
        for kind, seed, rec, (k, a, reseed) in got:
            self.assertEqual(kind, "branch")
            info = run.forced[rec]
            orig = [p for p in played if p[1] == seed][0][2]
            self.assertEqual(info["of"], int(os.path.basename(orig)[1:8]))
            self.assertEqual(self.recs[orig]["mask"][k][a], 1)            # possible in the original at K
            self.assertEqual((info["k"], info["a"], info["reseed"]), (k, a, reseed))
            self.assertIsNotNone(reseed)


if __name__ == "__main__":
    unittest.main()
