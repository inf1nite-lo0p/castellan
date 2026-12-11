"""The learning side (shctrain.learn). Needs torch: run with the .venv-learn environment; with the
plain python3 (the pre-commit hook) these tests are skipped."""
import os
import unittest

try:
    import torch
except ImportError:
    torch = None

if torch is not None:
    from shctrain import learn as L
    from shctrain import search as S


@unittest.skipIf(torch is None, "torch is not installed here")
class Rewards(unittest.TestCase):
    def test_the_value_is_the_score_rule(self):
        for gold, people in [(0, 0), (2999, 4), (13017, 304), (5000, 120), (-50, 30), (40000, 500)]:
            self.assertAlmostEqual(L.value(gold, people).item(), S.value(gold, people), places=2)

    def test_a_games_rewards_add_up_to_what_its_score_gained(self):
        gold, people = [2999, 2500, 2700, 3900], [4, 20, 35, 60]
        r = L.rewards(gold, people, 4886, 71)
        self.assertEqual(len(r), 4)
        self.assertAlmostEqual(r.sum().item() * L.SCALE, S.value(4886, 71) - S.value(2999, 4), delta=0.011)       # (the rule rounds to 2 places)
        self.assertAlmostEqual(r[0].item() * L.SCALE, S.value(2500, 20) - S.value(2999, 4), delta=0.011)

    def test_with_nothing_expected_the_advantage_is_what_came_after(self):
        rew = torch.tensor([1.0, 0.0, -2.0, 4.0])
        adv, ret = L.advantages(rew, torch.zeros(4), gamma=1.0, lam=1.0)
        self.assertEqual(adv.tolist(), [3.0, 2.0, 2.0, 4.0])
        self.assertEqual(ret.tolist(), adv.tolist())
        # what the value network already expected is no advantage
        adv, _ = L.advantages(rew, torch.tensor([3.0, 2.0, 2.0, 4.0]), gamma=1.0, lam=1.0)
        self.assertTrue(torch.allclose(adv, torch.zeros(4)))


@unittest.skipIf(torch is None, "torch is not installed here")
class Choosing(unittest.TestCase):
    def test_an_action_that_is_not_possible_is_never_chosen(self):
        torch.manual_seed(0)
        p = L.Policy(6, 9, hidden=16)
        mask = torch.zeros(500, 9)
        mask[:, [0, 4, 7]] = 1
        a = p.dist(torch.randn(500, 6), mask).sample()
        self.assertEqual(set(a.tolist()), {0, 4, 7})

    def test_a_new_network_has_no_favourite(self):
        torch.manual_seed(0)
        p = L.Policy(6, 9, hidden=16)
        probs = p.dist(torch.randn(50, 6), torch.ones(50, 9)).probs
        self.assertLess((probs - 1 / 9).abs().max().item(), 0.02)

    def test_a_quiet_network_mostly_does_nothing_at_first_and_favours_no_action(self):
        torch.manual_seed(0)
        p = L.Policy(6, 400, hidden=16, quiet=0.9)
        mask = torch.zeros(200, 400)
        mask[:, :190] = 1
        probs = p.dist(torch.randn(200, 6), mask).probs
        self.assertAlmostEqual(probs[:, 0].mean().item(), 0.9, delta=0.02)
        rest = probs[:, 1:190]
        self.assertLess((rest.max() / rest.min()).item(), 1.2)      # the rest: as likely as each other

    def test_the_layers_are_what_the_agent_needs(self):
        p = L.Policy(6, 9, hidden=16)
        self.assertEqual([(tuple(w.shape), tuple(b.shape)) for w, b in p.layers()], [((16, 6), (16,)), ((16, 16), (16,)), ((9, 16), (9,))])


@unittest.skipIf(torch is None, "torch is not installed here")
class Learning(unittest.TestCase):
    def test_imitation_learns_the_recorded_choice(self):
        torch.manual_seed(1)
        obs = torch.randn(4000, 5)
        action = (obs[:, 0] > 0).long() + 2 * (obs[:, 1] > 0).long()        # four cases, told apart by what is seen
        mask = torch.ones(4000, 6)
        p = L.Policy(5, 6, hidden=32)
        opt = torch.optim.Adam(p.parameters(), 3e-3)
        _, first = L.clone(p, opt, obs, mask, action)
        _, last = L.clone(p, opt, obs, mask, action, epochs=40)
        self.assertLess(first, 0.8)
        self.assertGreater(last, 0.95)

    def test_imitation_where_any_of_a_group_counts(self):
        torch.manual_seed(5)
        obs = torch.randn(3000, 4)
        ok = torch.zeros(3000, 6)
        ok[obs[:, 0] > 0, 0:2] = 1          # in one case either of actions 0, 1 is the recorded choice
        ok[obs[:, 0] <= 0, 4] = 1
        p = L.Policy(4, 6, hidden=32)
        opt = torch.optim.Adam(p.parameters(), 3e-3)
        for _ in range(30):
            _, hit = L.clone_any(p, opt, obs, torch.ones(3000, 6), ok)
        self.assertGreater(hit, 0.95)
        probs = p.dist(obs[obs[:, 0] > 0.5], torch.ones(1, 6)).probs
        self.assertGreater((probs[:, 0] + probs[:, 1]).mean().item(), 0.9)

    def test_playing_makes_the_better_action_more_likely(self):
        # Games of one decision: action 2 ends with more gold and people than the others.
        torch.manual_seed(2)
        p, c = L.Policy(3, 4, hidden=16), L.Critic(3, hidden=16)
        opt = torch.optim.Adam(list(p.parameters()) + list(c.parameters()), 1e-2)
        obs, mask = torch.ones(1, 3), torch.ones(1, 4)
        before = p.dist(obs, mask).probs[0, 2].item()
        for _ in range(30):
            games = []
            for _ in range(64):
                d = p.dist(obs, mask)
                a = d.sample()
                end = (6000, 100) if a.item() == 2 else (3000, 20)
                games.append({"obs": obs, "mask": mask, "action": a, "logp": d.log_prob(a).detach(), "gold": [2999], "people": [4], "end": end})
            info = L.improve(p, c, opt, L.batch(games, c))
        self.assertIn("kl", info)
        self.assertGreater(p.dist(obs, mask).probs[0, 2].item(), max(0.8, before))


@unittest.skipIf(torch is None, "torch is not installed here")
class Curious(unittest.TestCase):
    def test_a_town_seen_often_stops_being_interesting_and_a_new_one_is(self):
        torch.manual_seed(3)
        c = L.Curiosity(8, lr=1e-3)
        usual = torch.randn(3000, 8) * 0.3
        new = torch.randn(200, 8) * 0.3 + torch.tensor([4.0, -4.0, 0, 0, 0, 0, 0, 0])
        first = c.error(usual).mean().item()
        for _ in range(60):
            c.learn(usual, share=1.0)
        self.assertLess(c.error(usual).mean().item(), first / 3)
        self.assertGreater(c.bonus(new).mean().item(), 3 * c.bonus(usual).mean().item())
        self.assertTrue(0.2 < c.bonus(usual).mean().item() < 1.5)   # (the usual size follows with a lag while he still learns fast)
        for _ in range(60):                                         # visited often, it is ordinary too
            c.learn(torch.cat([usual, new.repeat(8, 1)]), share=1.0)
        self.assertLess(c.bonus(new).mean().item(), 3)

    def test_the_bonus_is_added_for_learning_only_and_only_when_asked(self):
        torch.manual_seed(4)
        c, critic = L.Curiosity(3), L.Critic(3, hidden=8)
        game = {"obs": torch.randn(5, 3), "mask": torch.ones(5, 4), "action": torch.zeros(5), "logp": torch.zeros(5),
                "gold": [2999, 2800, 2700, 2900, 3100], "people": [4, 10, 20, 30, 40], "end": (3300, 50)}
        plain = L.batch([game], critic)
        self.assertTrue(torch.equal(L.batch([game], critic, curiosity=c, weight=0.0)["ret"], plain["ret"]))
        more = L.batch([game], critic, curiosity=c, weight=0.5)
        self.assertTrue((more["ret"][:-1] > plain["ret"][:-1]).all())
        self.assertTrue(torch.equal(more["ret"][-1], plain["ret"][-1]))
        self.assertAlmostEqual(L.rewards(game["gold"], game["people"], *game["end"]).sum().item() * L.SCALE, S.value(3300, 50) - S.value(2999, 4), delta=0.011)


@unittest.skipIf(torch is None, "torch is not installed here")
class Apart(unittest.TestCase):
    def test_value_network_learns_apart(self):
        """With its own optimiser the value network goes on for all the passes although the
        policy stops at once (a step limit of nothing), and the policy is left as it was."""
        torch.manual_seed(0)
        p, c = L.Policy(6, 5, 16), L.Critic(6, 16)
        opt, vopt = torch.optim.Adam(p.parameters(), 1e-2), torch.optim.Adam(c.parameters(), 1e-2)
        T = 40
        games = [{"obs": torch.rand(T, 6), "mask": torch.ones(T, 5), "action": torch.randint(0, 5, (T,)),
                  "logp": torch.full((T,), -1.6), "gold": torch.linspace(100, 900, T), "people": torch.linspace(4, 40, T), "end": (1000, 44)} for _ in range(8)]
        with torch.no_grad():
            for g in games:
                g["logp"] = p.dist(g["obs"], g["mask"]).log_prob(g["action"])
        b = L.batch(games, c)
        was = [x.clone() for x in p.parameters()]
        fit0 = L.explained(b, c)
        info = L.improve(p, c, opt, b, epochs=30, size=64, target_kl=0.0, vopt=vopt)
        self.assertEqual(info["steps"], 0)
        self.assertTrue(all(torch.equal(x, y) for x, y in zip(was, p.parameters())))
        self.assertGreater(L.explained(b, c), fit0 + 0.2)


@unittest.skipIf(torch is None, "torch is not installed here")
class RareMoves(unittest.TestCase):
    def test_a_rare_action_cannot_jump(self):
        """An action never chosen in the games gets a made-up push; the step limit, measured
        both ways round over all actions, holds its chance down."""
        torch.manual_seed(1)
        p, c = L.Policy(6, 8, 16), L.Critic(6, 16)
        with torch.no_grad():
            p.layers()[-1][1][7] -= 9.0                  # action 7: about 0.01% likely
        T = 60
        games = [{"obs": torch.rand(T, 6), "mask": torch.ones(T, 8), "action": torch.randint(0, 7, (T,)),
                  "gold": torch.linspace(100, 900, T), "people": torch.linspace(4, 40, T), "end": (1000, 44)} for _ in range(8)]
        with torch.no_grad():
            for g in games:
                g["logp"] = p.dist(g["obs"], g["mask"]).log_prob(g["action"])
        b = L.batch(games, c)
        chance = lambda: p.dist(b["obs"], b["mask"]).probs[:, 7].mean().item()
        was = chance()
        opt = torch.optim.SGD(p.parameters(), 0.5)
        hook = p.body[-1].bias.register_hook(lambda g: g - 50.0 * torch.nn.functional.one_hot(torch.tensor(7), 8))   # the push
        info = L.improve(p, c, opt, b, epochs=5, size=120, target_kl=0.01, vopt=torch.optim.Adam(c.parameters(), 1e-3))
        hook.remove()
        self.assertLessEqual(info["kl"], 0.01)
        self.assertLess(chance(), 0.01)
        self.assertGreater(was, 0)

@unittest.skipIf(torch is None, "torch is not installed here")
class ScoresAt(unittest.TestCase):
    """The wealth reward's score at each decision is wealth_score of the raw figures."""

    def test_the_score_at_each_decision_is_the_rule_on_the_raw_figures(self):
        import numpy as np
        from shctrain import rl
        names = ["tick", "wealth:goods", "people"]
        gold, goods, people = [3000, 5784, 0], [75.0, 6187.0, 0.0], [5, 401, 0]
        obs = np.zeros((3, 3), dtype=np.float32)
        obs[:, 1] = np.array(goods, dtype=np.float32) / 100000.0
        obs[:, 2] = 1.0     # (the people input is capped and scaled: never used for the score)
        g = {"obs": obs, "gold": np.array(gold), "people": np.array(people)}
        at = rl.scores_at(g, names)
        self.assertEqual(at, [rl.wealth_score(a + b, c) for a, b, c in zip(gold, goods, people)])
        self.assertEqual(at[1], 110.87)      # his best game's ending
        self.assertEqual(at[2], 0.0)

    def test_an_input_list_without_the_goods_value_is_an_error(self):
        import numpy as np
        from shctrain import rl
        g = {"obs": np.zeros((1, 1), dtype=np.float32), "gold": np.array([1]), "people": np.array([1])}
        with self.assertRaises(ValueError):
            rl.scores_at(g, ["tick"])

if __name__ == "__main__":
    unittest.main()


@unittest.skipIf(torch is None, "torch is not installed")
class Tree(unittest.TestCase):
    ACTS = ["nothing", "build 50 near keep", "build 50 near trees", "build 51 near keep", "tax 0", "tax 1", "rations 0",
            "market buy wood 1", "market buy wood 5", "market sell wood 1", "market buy stone 1", "sleep 1 on", "sleep 1 off"]

    def test_the_groups_are_the_kinds_and_what_they_act_on(self):
        kind_of, mid_of, kinds, mids = L.groups(self.ACTS)
        self.assertEqual(kinds, ["nothing", "build", "tax", "rations", "market buy", "market sell", "sleep"])
        self.assertEqual(mids, ["build 50", "build 51", "market buy wood", "market sell wood", "market buy stone", "sleep 1"])
        self.assertEqual(kind_of, [0, 1, 1, 1, 2, 2, 3, 4, 4, 5, 4, 6, 6])
        self.assertEqual(mid_of, [6, 0, 0, 1, 6, 6, 6, 2, 2, 3, 4, 5, 5])

    def test_a_new_tree_changes_nothing_and_folds_to_the_same_file(self):
        torch.manual_seed(0)
        flat = L.Policy(9, len(self.ACTS), 16)
        tree = L.Policy(9, len(self.ACTS), 16, tree=L.groups(self.ACTS))
        tree.load_state_dict(flat.state_dict(), strict=False)
        obs = torch.randn(40, 9)
        self.assertTrue(torch.equal(flat.logits(obs), tree.logits(obs)))
        for (w, b), (w2, b2) in zip(flat.layers(), tree.layers()):
            self.assertTrue(torch.equal(w, w2) and torch.equal(b, b2))

    def test_a_learned_tree_folds_to_the_logits_it_gives(self):
        torch.manual_seed(1)
        tree = L.Policy(9, len(self.ACTS), 16, tree=L.groups(self.ACTS))
        with torch.no_grad():
            for p in list(tree.kind.parameters()) + list(tree.mid.parameters()):
                p.normal_()
        obs = torch.randn(40, 9)
        (w1, b1), (w2, b2), (w3, b3) = tree.layers()
        folded = torch.tanh(torch.tanh(obs @ w1.T + b1) @ w2.T + b2) @ w3.T + b3
        self.assertTrue(torch.allclose(folded, tree.logits(obs), atol=1e-5))
        # what is learned about one buy moves every buy: the kind's own weights get a gradient
        mask = torch.ones(40, len(self.ACTS))
        tree.dist(obs, mask).log_prob(torch.full((40,), 7)).sum().backward()
        self.assertGreater(tree.kind.bias.grad.abs().sum().item(), 0)


@unittest.skipIf(torch is None, "torch is not installed")
class OwnScores(unittest.TestCase):
    def test_a_game_with_its_own_scores_is_rewarded_by_their_changes(self):
        r = L.rewards_of([0.0, 10.0, 10.0, 40.0])
        self.assertEqual([round(x, 4) for x in r.tolist()], [1.0, 0.0, 3.0])
        torch.manual_seed(0)
        critic = L.Critic(5, 8)
        g = {"obs": torch.randn(3, 5), "mask": torch.ones(3, 4), "action": [0, 1, 2], "logp": [0.0, 0.0, 0.0], "scores": [0.0, 10.0, 10.0, 40.0]}
        b = L.batch([g], critic, lam=1.0)
        self.assertEqual([round(x, 4) for x in b["ret"].tolist()], [4.0, 3.0, 3.0])       # (what is still to come, from each decision)


@unittest.skipIf(torch is None, "torch is not installed")
class Moods(unittest.TestCase):
    ACTIONS = ["nothing", "build 50 near keep", "build 50 near trees", "build 54 near keep", "tax 0", "tax 1",
               "market buy wood 1", "market buy wood 5", "market sell wood 1", "sleep 3 on", "sleep 3 off"]

    def test_a_mood_folded_into_the_file_is_the_mood_given_to_the_network(self):
        torch.manual_seed(1)
        p = L.Policy(6, len(self.ACTIONS), 8, tree=L.groups(self.ACTIONS))
        for q in (p.kind, p.mid):
            nn_init = torch.nn.init.normal_
            nn_init(q.weight, std=0.3), nn_init(q.bias, std=0.3)
        mood = torch.randn(p.moods())
        obs = torch.randn(5, 6)
        want = p.logits(obs, mood.expand(5, -1))
        layers = p.layers(mood)
        h = obs
        for i, (w, b) in enumerate(layers):
            h = h @ w.T + b
            if i < len(layers) - 1:
                h = torch.tanh(h)
        self.assertLess((h - want).abs().max().item(), 1e-5)
        self.assertGreater((p.logits(obs) - want).abs().max().item(), 1e-3)       # (and it is not no mood)

    def test_games_with_and_without_a_mood_learn_together(self):
        torch.manual_seed(2)
        n = len(self.ACTIONS)
        p = L.Policy(6, n, 8, tree=L.groups(self.ACTIONS))
        c = L.Critic(6, 8, extra=p.moods())
        games = []
        for i in range(4):
            obs, mask = torch.randn(7, 6), torch.ones(7, n)
            mood = torch.randn(p.moods()) if i % 2 else None
            with torch.no_grad():
                d = p.dist(obs, mask, None if mood is None else mood.expand(7, -1))
                a = d.sample()
            games.append({"obs": obs, "mask": mask, "action": a, "logp": d.log_prob(a), "scores": torch.arange(8.0) * (i + 1), "mood": mood})
        b = L.batch(games, c)
        self.assertEqual(tuple(b["mood"].shape), (28, p.moods()))
        self.assertEqual(float(b["mood"][:7].abs().sum()), 0.0)
        # The recorded chances are the mood's own: before any step nothing is off.
        with torch.no_grad():
            r = torch.exp(p.dist(b["obs"], b["mask"], b["mood"]).log_prob(b["action"]) - b["logp"])
        self.assertLess((r - 1).abs().max().item(), 1e-5)
        opt, vopt = torch.optim.Adam(p.parameters(), 1e-3), torch.optim.Adam(c.parameters(), 1e-3)
        info = L.improve(p, c, opt, b, epochs=2, size=8, target_kl=0.05, vopt=vopt)
        self.assertLessEqual(info["kl"], 0.05)
        self.assertTrue(all(v == v for v in info.values()))



@unittest.skipIf(torch is None, "torch is not installed")
class Levelled(unittest.TestCase):
    def test_fit_changes_no_answer_and_folds_into_the_file(self):
        torch.manual_seed(3)
        acts = ["nothing", "build 54 near keep", "build 54 near trees", "tax 3", "market buy wood 5", "market sell wood 5"]
        for tree in (None, L.groups(acts)):
            p, c = L.Policy(12, len(acts), 16, tree=tree), L.Critic(12, 16, extra=2)
            torch.nn.init.normal_(p.body[-1].weight, std=0.5)
            x = torch.rand(400, 12) * torch.tensor([1, 5, 0.01, 30, 1, 1, 0, 2, 1, 1, 1, 1.0]) + 3
            mood = torch.randn(400, 2)
            l0, v0 = p.logits(x).detach(), c(x, mood).detach()
            for _ in range(3):
                p.fit(x[torch.randint(0, 400, (200,))])
                c.fit(x[torch.randint(0, 400, (200,))])
            self.assertGreater(float((p.sd - 1).abs().max()), 0.5)
            self.assertLess(float((p.logits(x) - l0).abs().max()), 2e-3)
            self.assertLess(float((c(x, mood) - v0).abs().max()), 2e-3)
            # The agent's file: plain layers on plain inputs give the same logits.
            h, layers = x, p.layers()
            for i, (w, b) in enumerate(layers):
                h = h @ w.T + b
                if i < len(layers) - 1:
                    h = torch.tanh(h)
            self.assertLess(float((h - l0).abs().max()), 2e-3)
            # A network saved before there was scaling still loads.
            old = {k: v for k, v in L.Policy(12, len(acts), 16, tree=tree).state_dict().items() if k not in ("mu", "sd", "fitted")}
            L.Policy(12, len(acts), 16, tree=tree).load_state_dict(old)


@unittest.skipIf(torch is None, "torch is not installed")
class CountWeight(unittest.TestCase):
    ACTS = ["nothing", "build 54 near keep", "build 54 near trees", "build 55 near keep", "tax 3", "tax 4",
            "market buy wood 5", "market buy wood 20", "market buy stone 5", "market sell wood 5"]

    def test_at_one_the_choice_is_the_flat_one_and_at_nought_kinds_start_alike(self):
        torch.manual_seed(1)
        x, mask = torch.rand(6, 9), torch.ones(6, len(self.ACTS))
        mask[:, 3] = 0
        flat = L.Policy(9, len(self.ACTS), 16, tree=L.groups(self.ACTS))
        one = L.Policy(9, len(self.ACTS), 16, tree=L.groups(self.ACTS), beta=1.0)
        one.load_state_dict(flat.state_dict())
        self.assertLess(float((flat.dist(x, mask).probs - one.dist(x, mask).probs).abs().max()), 1e-6)
        p = L.Policy(9, len(self.ACTS), 16, tree=L.groups(self.ACTS), beta=0.0)
        with torch.no_grad():
            p.body[-1].weight.zero_()
        pr = p.dist(x, mask).probs
        kinds = L.groups(self.ACTS)[0]
        by = torch.stack([pr[:, [a for a in range(len(self.ACTS)) if kinds[a] == k]].sum(-1) for k in range(5)], -1)
        self.assertLess(float((by - 0.2).abs().max()), 1e-5)          # five kinds, a fifth each
        self.assertLess(float(pr[:, 3].abs().max()), 1e-8)            # (the masked build stays impossible)
        self.assertLess(float((p.dist(x[0], mask[0]).probs - pr[0]).abs().max()), 1e-6)     # one row alone

    def test_quiet_holds_with_a_count_weight_and_the_tree_file_has_the_mood(self):
        p = L.Policy(9, len(self.ACTS), 16, tree=L.groups(self.ACTS), beta=0.0, quiet=0.9, usual=len(self.ACTS))
        with torch.no_grad():
            p.body[-1].weight.zero_()
        pr = p.dist(torch.rand(3, 9), torch.ones(3, len(self.ACTS))).probs
        self.assertLess(float((pr[:, 0] - 0.9).abs().max()), 1e-4)
        mood = torch.arange(p.moods(), dtype=torch.float32)
        layers, (wg, bg) = p.tree_layers(mood)
        self.assertEqual(tuple(wg.shape), (p.moods(), 16))
        self.assertLess(float((bg - torch.cat([p.kind.bias, p.mid.bias]) - mood).abs().max()), 1e-6)
        self.assertEqual(tuple(layers[-1][0].shape), (len(self.ACTS), 16))


@unittest.skipIf(torch is None, "torch is not installed here")
class MoodStep(unittest.TestCase):
    """The game-level step: slopes along the moods' leans, from mood games; clear ones move the groups' numbers."""

    ACTIONS = ["nothing", "build 1 keep", "build 1 trees", "build 2 keep", "build 3 keep", "tax 4", "tax 5", "market buy wood 5", "market sell wood 5"]

    def run_with(self, tmp, games):
        import json, os
        from shctrain import rl
        run = rl.Run.__new__(rl.Run)
        run.st = {**rl.DEFAULTS, "moods": 0.5, "moody": 1.0, "mood_step": 0.01, "mood_cap": 0.02, "mood_z": 3.0, "mood_rounds": 5}
        run.dir, run.round, run.moodlog = tmp, 4, None
        run.spec = {"actions": self.ACTIONS}
        run.policy = L.Policy(6, len(self.ACTIONS), 8, tree=L.groups(self.ACTIONS))
        with open(os.path.join(tmp, "games.jsonl"), "w") as f:
            for i, (seed, score, mood) in enumerate(games):
                f.write(json.dumps({"id": i, "round": i % 5, "seed": seed, "score": [score, 0, 0], **({"mood": True} if mood else {})}) + "\n")
        return run

    def test_a_clear_slope_moves_only_its_group(self):
        import tempfile
        import numpy as np
        _, _, kinds, mids = L.groups(self.ACTIONS)
        n, which = len(kinds) + len(mids), len(kinds) + mids.index("build 2")
        games = [(10_000 + i, 50.0, False) for i in range(40)]
        for i in range(400):
            rng = np.random.default_rng(i)
            rng.random()
            z = rng.standard_normal(n)
            games.append((i, 50.0 - 6.0 + 3.0 * z[which] + 0.5 * np.random.default_rng(90_000 + i).standard_normal(), True))
        with tempfile.TemporaryDirectory() as tmp:
            run = self.run_with(tmp, games)
            before = torch.cat([run.policy.kind.bias, run.policy.mid.bias]).detach().clone()
            did = run.mood_step()
            moved = (torch.cat([run.policy.kind.bias, run.policy.mid.bias]).detach() - before).numpy()
        self.assertEqual(list(did["moved"]), ["build 2"])
        step, slope, z = did["moved"]["build 2"]
        self.assertAlmostEqual(slope, 6.0, delta=0.3)             # 3 points a unit of lean, the spread 0.5: 6 a logit
        self.assertEqual(step, 0.02)                              # 0.01 x 6 = 0.06, held to the cap
        self.assertAlmostEqual(float(moved[which]), 0.02, places=6)
        self.assertEqual(int((moved != 0).sum()), 1)

    def test_noise_moves_nothing_and_few_games_do_nothing(self):
        import tempfile
        import numpy as np
        noise = [(i, 50.0 + 5.0 * np.random.default_rng(70_000 + i).standard_normal(), i % 4 != 0) for i in range(400)]
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(self.run_with(tmp, noise).mood_step()["moved"], {})
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(self.run_with(tmp, noise[:16]).mood_step()["moved"], {})


@unittest.skipIf(torch is None, "torch is not installed here")
class MoodVector(unittest.TestCase):
    def test_without_spikes_it_is_the_draw_it_always_was(self):
        import numpy as np
        from shctrain import rl
        st = {"moods": 0.5, "moody": 0.25}
        some = 0
        for seed in range(8_000_000, 8_000_200):
            rng = np.random.default_rng(seed)
            old = None if rng.random() >= 0.25 else (rng.standard_normal(150) * 0.5).astype(np.float32)
            new = rl.mood_vector(seed, 150, 12, st, 7)
            self.assertEqual(old is None, new is None)
            if old is not None:
                some += 1
                self.assertTrue(np.array_equal(old, new))
        self.assertGreater(some, 20)

    def test_spikes_are_the_seeds_own_and_only_from_their_round_on(self):
        import numpy as np
        from shctrain import rl
        plain = {"moods": 0.5, "moody": 1.0}
        st = {**plain, "mood_spikes": 2, "mood_spike": 2.5, "mood_spiky": 0.5, "mood_spikes_from": 100}
        spiked, where = 0, set()
        for seed in range(400):
            base = rl.mood_vector(seed, 150, 12, plain, 100)
            self.assertTrue(np.array_equal(rl.mood_vector(seed, 150, 12, st, 99), base))      # (an older round's game: as it was)
            m = rl.mood_vector(seed, 150, 12, st, 100)
            self.assertTrue(np.array_equal(m, rl.mood_vector(seed, 150, 12, st, 250)))        # (the seed's own)
            d = np.nonzero(m != base)[0]
            if len(d):
                spiked += 1
                self.assertEqual(len(d), 2)
                self.assertTrue((d >= 12).all())                                              # (middle groups only)
                self.assertTrue(np.allclose((m - base)[d], 2.5, atol=1e-5))
                where.update(d.tolist())
        self.assertTrue(150 < spiked < 250)             # (about half of the mood games)
        self.assertGreater(len(where), 120)             # (any group's turn comes)


@unittest.skipIf(torch is None, "torch is not installed here")
class MoodStepLeavesSpikesOut(MoodStep):
    def test_spike_games_have_no_say_in_the_slopes(self):
        import tempfile
        import numpy as np
        from shctrain import rl
        _, _, kinds, mids = L.groups(self.ACTIONS)
        n, nk = len(kinds) + len(mids), len(kinds)
        which = nk + mids.index("build 2")
        spiky = {"moods": 0.5, "moody": 1.0, "mood_spikes": 1, "mood_spike": 2.5, "mood_spiky": 0.5, "mood_spikes_from": 0}
        games, spiked = [(10_000 + i, 50.0, False) for i in range(40)], 0
        for i in range(600):
            m = rl.mood_vector(i, n, nk, spiky, 3)
            small = rl.mood_vector(i, n, nk, {**spiky, "mood_spikes": 0}, 3)
            if np.array_equal(m, small):        # a small lean: 6 points a logit
                games.append((i, float(44.0 + 6.0 * small[which]), True))
            else:                               # a spike game: a disaster whatever it leaned to
                spiked += 1
                games.append((i, 5.0, True))
        self.assertGreater(spiked, 200)
        with tempfile.TemporaryDirectory() as tmp:
            run = self.run_with(tmp, games)
            run.st.update(spiky)
            did = run.mood_step()
        self.assertEqual(list(did["moved"]), ["build 2"])
        self.assertAlmostEqual(did["moved"]["build 2"][1], 6.0, delta=0.4)        # (the fit is held a little toward 0)


@unittest.skipIf(torch is None, "torch is not installed here")
class Elite(unittest.TestCase):
    """Self-imitation: his best games' choices become more likely, inside the round's distance limit."""

    def setup(self):
        torch.manual_seed(3)
        n = 9
        p, c = L.Policy(6, n, 16), L.Critic(6, 16)
        games = []
        for i in range(6):
            obs, mask = torch.randn(20, 6), torch.ones(20, n)
            with torch.no_grad():
                d = p.dist(obs, mask)
                a = d.sample()
            games.append({"obs": obs, "mask": mask, "action": a, "logp": d.log_prob(a), "scores": torch.zeros(21)})   # (no reward: PPO has nothing to say)
        eo = torch.randn(40, 6)
        elite = {"obs": eo, "mask": torch.ones(40, n), "action": torch.full((40,), 4), "w": torch.ones(40)}
        return p, c, L.batch(games, c), elite

    def chance(self, p, elite):
        with torch.no_grad():
            return p.dist(elite["obs"], elite["mask"]).log_prob(elite["action"]).mean().item()

    def test_their_choices_become_more_likely_and_the_limit_holds(self):
        p, c, b, elite = self.setup()
        before = self.chance(p, elite)
        info = L.improve(p, c, torch.optim.Adam(p.parameters(), 3e-3), b, epochs=4, size=32, target_kl=0.02, vopt=torch.optim.Adam(c.parameters(), 1e-3), elite=elite, elite_weight=1.0)
        with_them = self.chance(p, elite) - before
        self.assertLessEqual(info["kl"], 0.02)
        self.assertIn("elite_logp", info)
        # The same round without them: what the ordinary step alone does to those choices.
        p, c, b, elite = self.setup()
        info = L.improve(p, c, torch.optim.Adam(p.parameters(), 3e-3), b, epochs=4, size=32, target_kl=0.02, vopt=torch.optim.Adam(c.parameters(), 1e-3))
        self.assertNotIn("elite_logp", info)
        self.assertGreater(with_them, self.chance(p, elite) - before + 0.05)
        self.assertGreater(with_them, 0.05)


@unittest.skipIf(torch is None, "torch is not installed here")
class Widen(unittest.TestCase):
    """rl.Run.load of a saved run made for fewer inputs (the same list with new names at its end):
    every network answers as before, whatever the new inputs are, and goes on learning."""

    ACTIONS = ["nothing", "build 1 keep", "build 1 trees", "build 2 keep", "tax 4", "tax 5", "market buy wood 5"]
    N, K, H = 6, 3, 16

    def made(self, tmp, n, hash_):
        from shctrain import rl
        r = rl.Run.__new__(rl.Run)
        r.dir, r.net, r.device = tmp, os.path.join(tmp, "net.pt"), "cpu"
        r.st = {**rl.DEFAULTS, "tree": True, "moods": 0.5, "norm": True, "hidden": self.H}
        r.spec = {"obs": [f"o{i}" for i in range(n)], "actions": self.ACTIONS, "n_obs": n, "n_act": len(self.ACTIONS), "hash": hash_}
        r.was = None
        r.policy = L.Policy(n, len(self.ACTIONS), self.H, tree=L.groups(self.ACTIONS))
        r.critic = L.Critic(n, self.H, extra=r.policy.moods())
        r.curious = L.Curiosity(n)
        r.opt, r.vopt = torch.optim.Adam(r.policy.parameters(), 1e-3), torch.optim.Adam(r.critic.parameters(), 1e-3)
        r.round, r.games, r.best = 7, 900, [50.0, 1, 2, 3]
        return r

    def answers(self, r, obs, mood):
        mask = torch.ones(len(obs), len(self.ACTIONS))
        mask[:, 2] = 0
        with torch.no_grad():
            return r.policy.dist(obs, mask).probs, r.critic(obs, mood), r.curious.bonus(obs), r.policy.layers()[0]

    def test_a_widened_run_answers_as_before_and_goes_on_learning(self):
        import json, tempfile
        torch.manual_seed(11)
        with tempfile.TemporaryDirectory() as tmp:
            old = self.made(tmp, self.N, 1)
            # Trained a little: levelled, its optimisers and the curiosity with a history.
            data = torch.randn(200, self.N) * 3 + 1
            old.policy.fit(data)
            old.critic.fit(data)
            old.curious.learn(data)
            mood = torch.randn(50, old.policy.moods())
            for o, net in ((old.opt, lambda x: old.policy.logits(x).pow(2).mean()), (old.vopt, lambda x: old.critic(x, mood[:1].expand(len(x), -1)).pow(2).mean())):
                for _ in range(3):
                    o.zero_grad()
                    net(data[:64]).backward()
                    o.step()
            old.save()
            import shutil
            shutil.copyfile(old.net, os.path.join(tmp, "net-best.pt"))
            json.dump(old.spec, open(os.path.join(tmp, "spec-1.json"), "w"))
            obs = torch.randn(50, self.N) * 2
            p0, v0, c0, _ = self.answers(old, obs, mood)

            new = self.made(tmp, self.N + self.K, 2)
            new.spec["obs"] = old.spec["obs"] + ["under_stone:54", "under_iron:54", "under_farm:54"]
            new.load()
            for extra in (torch.zeros(50, self.K), torch.randn(50, self.K) * 5, torch.rand(50, self.K)):
                p1, v1, c1, (w1, _) = self.answers(new, torch.cat([obs, extra], 1), mood)
                self.assertLess(float((p1 - p0).abs().max()), 1e-6)
                self.assertLess(float((v1 - v0).abs().max()), 1e-5)
                self.assertLess(float((c1 - c0).abs().max()), 1e-5)
                self.assertEqual(float(w1[:, self.N:].abs().max()), 0.0)       # (the agent's file: the new inputs have no say)
            self.assertEqual((new.round, new.games, new.best), (7, 900, [50.0, 1, 2, 3]))
            # Levelling: the new inputs start at "no change" and take their own figures at the next fit.
            self.assertEqual(new.policy.mu[self.N:].tolist(), [0.0] * self.K)
            self.assertEqual(new.policy.sd[self.N:].tolist(), [1.0] * self.K)
            seen = torch.cat([torch.randn(300, self.N) * 3 + 1, torch.rand(300, self.K) * 0.2 + 0.5], 1)
            x = torch.cat([obs, torch.rand(50, self.K)], 1)
            before = self.answers(new, x, mood)
            new.policy.fit(seen)
            new.critic.fit(seen)
            after = self.answers(new, x, mood)
            self.assertLess(float((after[0] - before[0]).abs().max()), 1e-5)
            self.assertLess(float((after[1] - before[1]).abs().max()), 1e-4)
            self.assertTrue(torch.allclose(new.policy.mu[self.N:], seen[:, self.N:].mean(0), atol=1e-6))
            self.assertFalse(torch.allclose(new.policy.mu[:self.N], seen[:, :self.N].mean(0), atol=1e-3))   # (the old ones still blend)
            # The optimisers went on (one step each works), and the files: the old ones kept, the
            # safety net's copy widened, net.pt saved for the new list.
            self.assertEqual(tuple(new.opt.state[new.policy.body[0].weight]["exp_avg"].shape), (self.H, self.N + self.K))
            self.assertEqual(tuple(new.vopt.state[new.critic.body[0].weight]["exp_avg_sq"].shape), (self.H, self.N + self.K + new.policy.moods()))
            for o, f in ((new.opt, lambda: new.policy.logits(seen[:64]).pow(2).mean()), (new.vopt, lambda: new.critic(seen[:64]).pow(2).mean())):
                o.zero_grad()
                f().backward()
                o.step()
            new.curious.learn(seen)
            for f in ("net-1.pt", "net-best-1.pt"):
                self.assertEqual(torch.load(os.path.join(tmp, f), weights_only=False)["hash"], 1)
            for f in ("net.pt", "net-best.pt"):
                s = torch.load(os.path.join(tmp, f), weights_only=False)
                self.assertEqual(s["hash"], 2)
                self.assertEqual(tuple(s["policy"]["body.0.weight"].shape), (self.H, self.N + self.K))
            # Going back to the safety net's copy fits the widened networks.
            b = torch.load(os.path.join(tmp, "net-best.pt"), weights_only=False)
            new.policy.load_state_dict(b["policy"])
            new.critic.load_state_dict(new.wide(b["critic"])[0])

    def test_a_list_that_is_not_the_old_one_plus_names_at_its_end_is_refused(self):
        import json, tempfile
        with tempfile.TemporaryDirectory() as tmp:
            old = self.made(tmp, self.N, 1)
            old.save()
            json.dump(old.spec, open(os.path.join(tmp, "spec-1.json"), "w"))
            new = self.made(tmp, self.N + 1, 2)
            new.spec["obs"] = ["new"] + old.spec["obs"]
            with self.assertRaises(SystemExit):
                new.load()


@unittest.skipIf(torch is None, "needs torch")
class DroppedDraws(unittest.TestCase):
    """A decision's dropped draws are rows of their own: its town and advantage, their own mask."""

    def test_each_drop_is_a_row_with_its_decisions_town_and_advantage(self):
        from shctrain import learn as L
        import numpy as np
        torch.manual_seed(0)
        T, D, N = 5, 4, 6
        obs = torch.randn(T, D).numpy()
        mask = np.ones((T, N), dtype=np.float32)
        mask[:, 2] = 0.0                       # (the final masks: the dropped build is hidden)
        g = {"obs": obs, "mask": mask, "action": np.array([0, 1, 3, 0, 1]), "logp": np.full(T, -1.0, dtype=np.float32),
             "scores": np.arange(T + 1, dtype=np.float32)}
        critic = lambda o, m=None: torch.zeros(len(o))
        plain = L.batch([g], critic)
        drops = {"at": np.array([1, 3, 3]), "mask": np.ones((3, N), dtype=np.float32), "action": np.array([2, 2, 4]),
                 "logp": np.array([-0.5, -0.6, -0.7], dtype=np.float32)}
        b = L.batch([{**g, "drops": drops}], critic)
        self.assertEqual(len(b["obs"]), T + 3)
        for k in plain:                        # the decisions' own rows are unchanged
            self.assertTrue(torch.equal(b[k][:T], plain[k]), k)
        self.assertTrue(torch.equal(b["obs"][T:], plain["obs"][[1, 3, 3]]))
        self.assertTrue(torch.equal(b["adv"][T:], plain["adv"][[1, 3, 3]]))
        self.assertEqual(b["action"][T:].tolist(), [2, 2, 4])
        self.assertTrue(bool((b["mask"][T:] == 1).all()))
        self.assertTrue(torch.allclose(b["logp"][T:], torch.tensor([-0.5, -0.6, -0.7])))

    def test_a_record_file_with_dropped_rows_reads_as_decisions_and_drops(self):
        import os, struct, tempfile
        from shctrain import policy_io as P, rl
        n_obs, n_act = 3, 10
        size = P.record_size(n_obs, n_act)
        head = P.HEADER.pack(b"SHCR", 2, 64, size, 7, n_obs, n_act, (n_act + 7) // 8, 50, 0, 1, 100, 0, b"\0" * 8)
        def rec(tick, action, logp, source, flags, bits):
            b = P.FIXED.pack(tick, 5, 6, action, logp, source, int(source == 0), 0, -1, -1, 0, flags, 0xFFFF)
            b += struct.pack("<3f", tick, 0.0, 1.0) + struct.pack("<H", bits)
            return b.ljust(size, b"\0")
        rows = [rec(50, 1, -1.0, 0, 0, 0x3FF), rec(100, 4, -2.0, 3, 32, 0x3FF), rec(100, 5, -2.5, 3, 32, 0x3EF),
                rec(100, 2, -0.5, 0, 0, 0x3CF), rec(150, 0, -0.1, 0, 0, 0x3FF), rec(200, 7, -3.0, 3, 32, 0x3FF)]
        with tempfile.TemporaryDirectory() as d:
            f = os.path.join(d, "g.rec")
            open(f, "wb").write(head + b"".join(rows))
            _, g = rl.game(f)
        self.assertEqual((g["n"], g["tick"].tolist(), g["action"].tolist()), (3, [50, 100, 150], [1, 2, 0]))
        self.assertEqual(g["obs"].shape, (3, 3))
        d = g["drops"]                        # (the last one has no decision after it: left out)
        self.assertEqual((d["at"].tolist(), d["action"].tolist()), ([1, 1], [4, 5]))
        self.assertEqual(d["mask"].sum(1).tolist(), [10.0, 9.0])
