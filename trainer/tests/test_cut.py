"""Games cut short on purpose (rl.py "cut", learn.batch "tail", forecast.py). Needs torch."""
import types
import unittest

try:
    import torch
except ImportError:
    torch = None

if torch is not None:
    import numpy as np
    from shctrain import forecast as F
    from shctrain import learn as L
    from shctrain import rl


def full_game(T=40, d=12, n=6, seed=0):
    r = np.random.default_rng(seed)
    scores = np.cumsum(r.uniform(0, 3, T + 1)).astype(np.float32)
    return {"obs": r.normal(size=(T, d)).astype(np.float32), "mask": np.ones((T, n), np.float32), "action": r.integers(0, n, T),
            "logp": np.zeros(T, np.float32), "scores": scores}


@unittest.skipIf(torch is None, "torch is not installed here")
class CutGames(unittest.TestCase):
    def setUp(self):
        torch.manual_seed(0)
        self.critic, self.cur, self.w = L.Critic(12, 16), L.Curiosity(12), 0.5

    def returns(self, g, lam=1.0):
        return L.batch([g], self.critic, curiosity=self.cur, weight=self.w, lam=lam)

    def test_a_cut_game_given_the_true_rest_teaches_what_the_full_game_teaches(self):
        g = full_game()
        full = self.returns(g)
        i = 15                                                         # the decision at the cut
        bonus = self.cur.bonus(torch.as_tensor(g["obs"])).numpy()
        cut = {k: g[k][:i] for k in ("obs", "mask", "action", "logp")}
        # score at the cut + the score that really was still to come; and the curiosity really still to come
        cut["scores"] = np.append(g["scores"][:i], g["scores"][i] + (g["scores"][-1] - g["scores"][i]))
        cut["tail"] = self.w * float(bonus[i:].sum())
        got = self.returns(cut)
        self.assertEqual(len(got["ret"]), i)                           # the move at the cut is not learned from
        self.assertTrue(torch.allclose(got["ret"], full["ret"][:i], atol=1e-4))
        self.assertTrue(torch.allclose(got["adv"], full["adv"][:i], atol=1e-4))
        # each reward before the cut is the full game's own; only the last carries the rest
        r_full = L.rewards_of(g["scores"]); r_cut = L.rewards_of(cut["scores"])
        self.assertTrue(torch.allclose(r_cut[:-1], r_full[:i - 1], atol=1e-5))
        self.assertAlmostEqual(r_cut[-1].item(), r_full[i - 1:].sum().item(), places=4)

    def test_the_tail_counts_only_with_curiosity_and_a_game_without_one_is_unchanged(self):
        g = full_game(seed=1)
        a = L.batch([g], self.critic, curiosity=self.cur, weight=self.w, lam=0.9)
        b = L.batch([{**g, "tail": None}], self.critic, curiosity=self.cur, weight=self.w, lam=0.9)
        self.assertTrue(torch.equal(a["ret"], b["ret"]))
        plain = L.batch([g], self.critic, lam=0.9)
        tailed = L.batch([{**g, "tail": 5.0}], self.critic, lam=0.9)   # (no curiosity counted: the tail is not either)
        self.assertTrue(torch.equal(plain["ret"], tailed["ret"]))

    def test_the_run_cuts_at_the_decision_of_the_cuts_tick_and_gives_the_rest_from_the_round(self):
        d, every, tick = 12, 50, 300
        i = tick // every - 1
        fc = types.SimpleNamespace(tick=tick, gain=lambda obs, mood=None: 7.5)
        run = types.SimpleNamespace(st={"cut": {"tick": tick, "n": 2}, "every": every, "curiosity": self.w}, forecast=fc, curious=self.cur, device="cpu")
        g = full_game(T=i + 1, d=d, seed=2)
        rec = {**g, "gold": np.zeros(i + 1), "people": np.zeros(i + 1), "tick": np.arange(1, i + 2) * every, "n": i + 1}
        at = g["scores"][:i + 1]
        cut, facts = rl.Run.cut_game(run, rec, at, None)
        self.assertEqual(len(cut["obs"]), i)
        self.assertAlmostEqual(float(cut["scores"][-1]), float(at[i]) + 7.5, places=4)
        self.assertEqual(facts["forecast"], round(float(at[i]) + 7.5, 2))
        self.assertTrue(np.array_equal(cut["edge"], g["obs"][i]))
        with self.assertRaises(ValueError):                             # a record with no decision at the cut's tick
            rl.Run.cut_game(run, {**rec, "tick": rec["tick"] + every}, at, None)
        longer = full_game(T=i + 9, d=d, seed=2)                         # a record that ran on past the cut: the same game to learn from
        rec2 = {**longer, "gold": np.zeros(i + 9), "people": np.zeros(i + 9), "tick": np.arange(1, i + 10) * every, "n": i + 9}
        cut2, _ = rl.Run.cut_game(run, rec2, longer["scores"][:i + 9], None)
        self.assertEqual(len(cut2["obs"]), i)
        self.assertEqual(len(cut2["scores"]), i + 1)
        self.assertAlmostEqual(cut["at"], float(at[i]), places=4)
        b = lambda o: self.cur.bonus(torch.as_tensor(o)).numpy()
        fulls = [full_game(T=20, d=d, seed=s) for s in (3, 4)]             # few full games: their average
        rl.Run.tails(run, fulls + [cut])
        want = self.w * (float(b(g["obs"][i][None])[0]) + np.mean([b(f["obs"][i + 1:]).sum() for f in fulls]))
        self.assertAlmostEqual(cut["tail"], want, places=4)
        self.assertNotIn("tail", fulls[0])
        many = [full_game(T=20, d=d, seed=s) for s in range(10, 40)]       # enough: a line on score and bonus at the cut
        rl.Run.tails(run, many + [cut])
        X = np.array([[1.0, float(f["scores"][i]), float(b(f["obs"][i][None])[0])] for f in many])
        y = np.array([b(f["obs"][i + 1:]).sum() for f in many])
        line = np.linalg.lstsq(X, y, rcond=None)[0]
        e = float(b(g["obs"][i][None])[0])
        self.assertAlmostEqual(cut["tail"], self.w * (e + max(float(line @ [1.0, float(at[i]), e]), 0.0)), places=3)

    def test_which_games_are_cut_is_settled_from_the_seeds_alone_and_never_a_mood_game(self):
        moody = lambda seed: (np.ones(3) if seed % 4 == 0 else None)
        run = types.SimpleNamespace(st={"seed": 8}, round=361, games=47000, dir="/x", mood_of=moody)
        jobs = rl.Run.cut_jobs(run, 128, 32)
        self.assertEqual(jobs, rl.Run.cut_jobs(run, 128, 32))                        # the same every time
        cut = [j for j in jobs if j[0] == "cut"]; full = [j for j in jobs if j[0] == "play"]
        self.assertEqual((len(cut), len(full)), (32, 96))
        self.assertTrue(all(moody(j[1]) is None for j in cut))
        self.assertEqual(sum(moody(j[1]) is not None for j in full), 32)             # every mood game plays in full
        self.assertEqual(len({j[1] for j in jobs}), 128)
        self.assertEqual([j[2] for j in full], [f"/x/rec/g{47000 + k:07d}.rec" for k in range(96)])
        other = rl.Run.cut_jobs(types.SimpleNamespace(st={"seed": 8}, round=362, games=47096, dir="/x", mood_of=moody), 128, 32)
        self.assertFalse({j[1] for j in jobs} & {j[1] for j in other})               # no seed twice

    def test_a_forecaster_fits_keeps_and_reads_back(self):
        import os, tempfile
        r = np.random.default_rng(0)
        X = r.normal(size=(600, 8)).astype(np.float32)
        Y = (20 + 6 * X[:, 0] - 4 * X[:, 3]).astype(np.float32)
        fit, tune = np.arange(600) < 400, np.arange(600) >= 400
        f = F.fit(X, Y, fit, tune, tick=6000, seeds=2, log=lambda *_: None)
        self.assertLess(np.abs(f.gain(X[tune]) - Y[tune]).mean(), np.abs(Y[fit].mean() - Y[tune]).mean() / 2)
        self.assertIsInstance(f.gain(X[0]), float)
        p = os.path.join(tempfile.mkdtemp(), "f.pt")
        f.save(p)
        g = F.Forecast.load(p)
        self.assertEqual(g.tick, 6000)
        self.assertTrue(np.allclose(g.gain(X[:5]), f.gain(X[:5]), atol=1e-5))

    def test_a_forecaster_fitted_with_moods_reads_the_mood(self):
        r = np.random.default_rng(1)
        town, mood = r.normal(size=(800, 6)).astype(np.float32), np.zeros((800, 3), np.float32)
        mood[::2] = r.normal(size=(400, 3))                              # every other game has a mood
        Y = (30 + 5 * town[:, 0] - 7 * mood[:, 0] + 4 * mood[:, 2]).astype(np.float32)     # the mood moves the ending
        fit, tune = np.arange(800) < 600, np.arange(800) >= 600
        f = F.fit(np.concatenate([town, mood], 1), Y, fit, tune, tick=6000, seeds=2, log=lambda *_: None, extra=3)
        self.assertEqual(f.extra, 3)
        with_mood, without = f.gain(town[tune], mood[tune]), f.gain(town[tune])
        moody = np.abs(mood[tune]).sum(1) > 0
        self.assertLess(np.abs(with_mood - Y[tune])[moody].mean(), np.abs(without - Y[tune])[moody].mean() / 2)
        self.assertTrue(np.allclose(with_mood[~moody], without[~moody], atol=1e-5))    # no mood given = no mood
        self.assertIsInstance(f.gain(town[0], mood[0]), float)


if __name__ == "__main__":
    unittest.main()
