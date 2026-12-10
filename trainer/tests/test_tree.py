"""The choice down the tree (shctrain.tree): the numpy reference, the torch version, the identities
at beta = 1, and the tree file (policy_io). The torch tests need the .venv-learn environment; with
the plain python3 (the pre-commit hook) they are skipped."""
import os
import random
import tempfile
import unittest

from shctrain import policy_io as P
from shctrain import tree as T

try:
    import numpy as np
except ImportError:
    np = None
try:
    import torch
except ImportError:
    torch = None

ACTIONS = (["nothing"] + [f"build {t} near {a}" for t in (54, 80, 90) for a in ("keep", "trees", "high")]
           + [f"tax {i}" for i in range(4)] + [f"rations {i}" for i in range(3)]
           + [f"market {s} {g} {n}" for s in ("buy", "sell") for g in ("wood", "bread") for n in (5, 10)]
           + [f"sleep {k} {o}" for k in (3, 19) for o in ("on", "off")])


def case(rng, A, K, M, B=None, p=0.5):
    shape = (B,) if B else ()
    leaf = rng.normal(0, 2, shape + (A,))
    kh, mh = rng.normal(0, 1, shape + (K,)), rng.normal(0, 1, shape + (M,))
    mask = rng.random(shape + (A,)) < p
    mask[..., 0] = True
    return leaf, kh, mh, mask


def flat(logits, mask):
    l = np.where(mask, logits, -np.inf)
    m = l.max(-1, keepdims=True)
    out = l - m - np.log(np.exp(l - m).sum(-1, keepdims=True))
    return np.where(mask, out, T.NEG)


@unittest.skipIf(np is None, "numpy is not installed here")
class Numpy(unittest.TestCase):
    def setUp(self):
        self.kind_of, self.mid_of, self.kinds, self.mids = T.groups(ACTIONS)
        self.K, self.M = len(self.kinds), len(self.mids)

    def test_the_tree_is_kinds_then_groups_in_list_order(self):
        self.assertEqual(self.kinds, ["nothing", "build", "tax", "rations", "market buy", "market sell", "sleep"])
        self.assertEqual(self.mids, ["build 54", "build 80", "build 90", "market buy wood", "market buy bread",
                                     "market sell wood", "market sell bread", "sleep 3", "sleep 19"])
        self.assertEqual(self.mid_of[ACTIONS.index("build 80 near high")], 1)
        self.assertEqual(self.mid_of[ACTIONS.index("tax 2")], self.M)

    def test_the_hand_computed_tree(self):
        # nothing | build 1 (keep, same) | build 2: logits 0, 0, ln 3, 0, beta 1/2, h 0 (the agent's test).
        ko, mo, kinds, mids = T.groups(["nothing", "build 1 near keep", "build 1 near same", "build 2 near keep"])
        r3 = 3 ** 0.5
        pb = r3 / (1 + r3)
        want = [1 / (1 + r3), pb * 2 / 3 / 4, pb * 2 / 3 * 3 / 4, pb / 3]
        got = T.joint([0, 0, np.log(3), 0], [0, 0], [0, 0], [1, 1, 1, 1], ko, mo, 0.5)
        np.testing.assert_allclose(np.exp(got), want, rtol=1e-9)
        got = T.joint([0, 0, np.log(3), 0], [np.log(2), 0], [0, 0], [1, 1, 1, 1], ko, mo, 0.5)
        self.assertAlmostEqual(np.exp(got[0]), 2 / (2 + r3), places=9)

    def test_at_beta_one_with_h_zero_it_is_the_flat_softmax(self):
        rng = np.random.default_rng(1)
        for _ in range(30):
            leaf, kh, mh, mask = case(rng, len(ACTIONS), self.K, self.M)
            got = T.joint(leaf, kh * 0, mh * 0, mask, self.kind_of, self.mid_of, 1.0)
            np.testing.assert_allclose(got, flat(leaf, mask), atol=1e-9)

    def test_at_beta_one_it_is_the_flat_softmax_of_the_summed_logits(self):
        rng = np.random.default_rng(2)
        mo = np.array(self.mid_of)
        for _ in range(30):
            leaf, kh, mh, mask = case(rng, len(ACTIONS), self.K, self.M)
            summed = leaf + kh[self.kind_of] + np.where(mo < self.M, np.append(mh, 0)[mo], 0)
            got = T.joint(leaf, kh, mh, mask, self.kind_of, self.mid_of, 1.0)
            np.testing.assert_allclose(got, flat(summed, mask), atol=1e-9)

    def test_a_group_with_no_allowed_move_is_not_allowed(self):
        rng = np.random.default_rng(3)
        leaf, kh, mh, mask = case(rng, len(ACTIONS), self.K, self.M, p=1.1)
        build = np.array([a.startswith("build") for a in ACTIONS])
        mask[build] = False
        got = T.joint(leaf, kh, mh + 100, mask, self.kind_of, self.mid_of, 0.0)
        self.assertTrue((got[build] == T.NEG).all())
        self.assertAlmostEqual(np.exp(got[mask]).sum(), 1.0, places=9)
        # With the build kind's groups gone, the rest is the tree without them.
        keep = [a for a in ACTIONS if not a.startswith("build")]
        ko, mo, _, _ = T.groups(keep)
        mh2 = np.delete(mh + 100, [0, 1, 2])
        kh2 = np.delete(kh, 1)
        np.testing.assert_allclose(got[~build], T.joint(leaf[~build], kh2, mh2, mask[~build], ko, mo, 0.0), atol=1e-9)

    def test_learn_groups_none_and_minus_one_mean_the_same(self):
        rng = np.random.default_rng(4)
        leaf, kh, mh, mask = case(rng, len(ACTIONS), self.K, self.M)
        mo = [-1 if m == self.M else m for m in self.mid_of]
        np.testing.assert_array_equal(T.joint(leaf, kh, mh, mask, self.kind_of, self.mid_of, 0.4),
                                      T.joint(leaf, kh, mh, mask, self.kind_of, mo, 0.4))


@unittest.skipIf(torch is None or np is None, "torch is not installed here")
class Torch(unittest.TestCase):
    def setUp(self):
        self.kind_of, self.mid_of, self.kinds, self.mids = T.groups(ACTIONS)
        self.K, self.M = len(self.kinds), len(self.mids)

    def run_t(self, leaf, kh, mh, mask, beta):
        f = lambda x: torch.tensor(x, dtype=torch.float64)
        return T.joint_t(f(leaf), f(kh), f(mh), torch.tensor(mask), self.kind_of, self.mid_of, beta).numpy()

    def test_torch_is_the_numpy_reference(self):
        rng = np.random.default_rng(5)
        for beta in (0.0, 0.3, 0.5, 1.0, 1.7):
            leaf, kh, mh, mask = case(rng, len(ACTIONS), self.K, self.M, B=64, p=0.3)
            mask[::7, 1:] = False                       # (rows with nothing but "nothing")
            want = T.joint(leaf, kh, mh, mask, self.kind_of, self.mid_of, beta)
            np.testing.assert_allclose(self.run_t(leaf, kh, mh, mask, beta), want, atol=1e-9)

    def test_the_identities_hold_in_torch(self):
        rng = np.random.default_rng(6)
        leaf, kh, mh, mask = case(rng, len(ACTIONS), self.K, self.M, B=32)
        np.testing.assert_allclose(self.run_t(leaf, kh * 0, mh * 0, mask, 1.0), flat(leaf, mask), atol=1e-9)
        mo = np.array(self.mid_of)
        summed = leaf + kh[:, self.kind_of] + np.where(mo < self.M, np.concatenate([mh, np.zeros((32, 1))], 1)[:, mo], 0)
        np.testing.assert_allclose(self.run_t(leaf, kh, mh, mask, 1.0), flat(summed, mask), atol=1e-9)

    def test_gradients_are_finite_when_whole_groups_are_hidden(self):
        rng = np.random.default_rng(7)
        leaf, kh, mh, mask = case(rng, len(ACTIONS), self.K, self.M, B=16)
        for a, name in enumerate(ACTIONS):
            if name.startswith(("build", "market buy")):
                mask[:, a] = False
        mask[0, 1:] = False
        ts = [torch.tensor(x, dtype=torch.float32, requires_grad=True) for x in (leaf, kh, mh)]
        out = T.joint_t(ts[0], ts[1], ts[2], torch.tensor(mask), self.kind_of, self.mid_of, torch.tensor(0.5, requires_grad=True))
        ok = torch.tensor(mask)
        p = out.exp() * ok
        # The PPO-like pieces: a chosen move's logp and the entropy over the allowed moves.
        loss = -(out[:, 0].sum()) - (p * out.masked_fill(~ok, 0)).sum()
        loss.backward()
        for t in ts:
            self.assertTrue(torch.isfinite(t.grad).all())
        self.assertTrue(torch.isfinite(out).all())
        self.assertTrue(torch.allclose(p.sum(1), torch.ones(16), atol=1e-5))

    def test_a_large_batch_runs_without_a_loop(self):
        rng = np.random.default_rng(8)
        A, K, M = 598, 7, 124
        kind_of_mid = rng.integers(1, K, M)
        mo = np.where(rng.random(A) < 0.1, -1, rng.integers(0, M, A))
        mo[0] = -1
        ko = np.where(mo < 0, 0, kind_of_mid[mo])
        leaf = torch.randn(20000, A)
        mask = torch.rand(20000, A) < 0.3
        out = T.joint_t(leaf, torch.randn(20000, K), torch.randn(20000, M), mask, ko, mo, 0.5)
        self.assertEqual(tuple(out.shape), (20000, A))
        self.assertTrue(torch.allclose(torch.where(mask, out.exp(), torch.zeros(())).sum(1)[mask.any(1)], torch.ones(()), atol=1e-4))


class TreeFile(unittest.TestCase):
    def test_a_tree_file_reads_back_and_a_flat_one_is_as_before(self):
        r = random.Random(9)
        m = lambda rows, cols: [[r.uniform(-1, 1) for _ in range(cols)] for _ in range(rows)]
        layers = [(m(3, 4), [r.uniform(-1, 1) for _ in range(3)]), (m(2, 3), [0.0, 1.0]), (m(5, 2), [0.0] * 5)]
        group = (m(6, 2), [r.uniform(-1, 1) for _ in range(6)])
        with tempfile.TemporaryDirectory() as d:
            P.write_tree_weights(os.path.join(d, "t.bin"), layers, group, 0.5, spec_hash=77)
            h, back, g, beta = P.read_tree_weights(os.path.join(d, "t.bin"))
            self.assertEqual((h, beta), (77, 0.5))
            for row, want in zip(g[0], group[0]):
                for x, y in zip(row, want):
                    self.assertAlmostEqual(x, y, places=6)
            self.assertEqual(len(back), 3)
            self.assertEqual(os.path.getsize(os.path.join(d, "t.bin")), 36 + 4 * (12 + 3 + 6 + 2 + 10 + 5 + 12 + 6))
            P.write_weights(os.path.join(d, "f.bin"), layers, spec_hash=77)
            h, back2, g, beta = P.read_tree_weights(os.path.join(d, "f.bin"))
            self.assertEqual((g, beta), (None, 1.0))
            self.assertEqual(open(os.path.join(d, "f.bin"), "rb").read()[4:8], (1).to_bytes(4, "little"))


if __name__ == "__main__":
    unittest.main()
