"""The learning side (shctrain.learn). Needs torch: run with the .venv-learn environment; with the
plain python3 (the pre-commit hook) these tests are skipped."""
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


if __name__ == "__main__":
    unittest.main()
