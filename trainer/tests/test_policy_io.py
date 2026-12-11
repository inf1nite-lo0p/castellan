"""The policy mode's files (shctrain/policy_io.py) against the agent's layout: no game window needed.

The golden record is the agent's own unit test's (crates/shc-agent/src/policy/core.rs,
`records_encode_and_decode`): the same bytes, so the two sides agree on every offset.
"""
import math
import os
import tempfile
import unittest

from shctrain import policy_io as P
from shctrain import space

GOLDEN = bytes.fromhex(
    "53484352020000004000000030000000efbeadde030000000a00000002000000640000000100000002000000010000006400000000000000"
    "0000000000000000"
    "2c010000fbffffff2a00000009000000"
    "0000c0bf01000400d200ffff02062500"
    "0000803e000080bf00006040"
    "09020000")


class TestRecords(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()

    def path(self, name, data=None):
        p = os.path.join(self.dir, name)
        if data is not None:
            with open(p, "wb") as f:
                f.write(data)
        return p

    def test_the_golden_record_reads_as_the_agent_wrote_it(self):
        h, recs = P.read_records(self.path("g.rec", GOLDEN))
        self.assertEqual(h, {"version": 2, "hash": 0xDEADBEEF, "n_obs": 3, "n_act": 10, "record_size": 48, "every": 100,
                             "teacher": True, "seed": 0x1_0000_0002, "home": 100, "greedy": False})
        self.assertEqual(len(recs), 1)
        r = recs[0]
        self.assertEqual((r["tick"], r["gold"], r["people"], r["action"], r["logp"]), (300, -5, 42, 9, -1.5))
        self.assertEqual((r["source"], r["accepted"], r["refusal"]), ("teacher", False, "not_placed"))
        self.assertEqual((r["x"], r["y"], r["dropped"], r["flags"], r["anchor_off"]), (210, -1, 2, 6, 37))
        self.assertEqual(r["obs"], [0.25, -1.0, 3.5])
        self.assertEqual([i for i, m in enumerate(r["mask"]) if m], [0, 3, 9])

    def test_columns_and_records_agree_and_a_cut_off_record_is_left_out(self):
        two = GOLDEN + GOLDEN[64:] + GOLDEN[64:80]
        p = self.path("two.rec", two)
        h, recs = P.read_records(p)
        h2, cols = P.columns(p)
        self.assertEqual(len(recs), 2)
        self.assertEqual(cols["n"], 2)
        self.assertEqual(list(cols["tick"]), [300, 300])
        self.assertEqual(list(cols["obs"]), [0.25, -1.0, 3.5] * 2)
        self.assertEqual(cols["mask"], bytes([9, 2, 9, 2]))
        self.assertEqual(list(cols["code"]), [4, 4])
        self.assertEqual(list(cols["anchor_off"]), [37, 37])

    def test_a_version_1_file_reads_with_no_anchor_off(self):
        v1 = bytearray(GOLDEN)
        v1[4] = 1
        v1[64 + 30:64 + 32] = b"\0\0"
        h, recs = P.read_records(self.path("v1.rec", bytes(v1)))
        self.assertEqual(h["version"], 1)
        self.assertIsNone(recs[0]["anchor_off"])
        self.assertEqual(recs[0]["obs"], [0.25, -1.0, 3.5])
        not_build = bytearray(GOLDEN)
        not_build[64 + 30:64 + 32] = b"\xff\xff"
        self.assertIsNone(P.read_records(self.path("nb.rec", bytes(not_build)))[1][0]["anchor_off"])

    def test_another_file_is_refused(self):
        with self.assertRaises(ValueError):
            P.read_records(self.path("bad.rec", b"SHCW" + GOLDEN[4:]))


class TestWeights(unittest.TestCase):
    def test_weights_round_trip_and_forward_is_the_hand_computed_one(self):
        # The agent's test network (core.rs `the_forward_pass_is_the_hand_computed_one`).
        layers = [([[1, 0], [0, -1]], [0, 0.5]), ([[1, 1], [0.5, 0]], [0, 0]), ([[1, 0], [0, 1], [-1, -1]], [0, 0, 1])]
        p = os.path.join(tempfile.mkdtemp(), "w.bin")
        P.write_weights(p, layers, spec_hash=1234)
        self.assertEqual(os.path.getsize(p), 28 + 4 * 21)
        h, back = P.read_weights(p)
        self.assertEqual(h, 1234)
        self.assertEqual(back, [([[float(v) for v in r] for r in w], [float(v) for v in b]) for w, b in layers])
        a = math.tanh(0.5)
        c = math.tanh(0.5 * a)
        for got, want in zip(P.forward(back, [0.5, 1.0]), [0.0, c, 1.0 - c]):
            self.assertAlmostEqual(got, want, places=6)
        with open(p, "rb") as f:
            self.assertEqual(f.read(28), bytes.fromhex("5348435701000000d2040000020000000200000002000000" "03000000"))

    def test_layers_that_do_not_chain_are_refused(self):
        with self.assertRaises(ValueError):
            P.write_weights(os.path.join(tempfile.mkdtemp(), "w.bin"),
                            [([[1, 0]], [0]), ([[1, 1]], [0]), ([[1]], [0])])

    def test_random_weights_have_the_asked_sizes(self):
        p = os.path.join(tempfile.mkdtemp(), "r.bin")
        P.random_weights(p, n_obs=5, n_act=7, h1=4, h2=3, seed=1, spec_hash=9)
        h, layers = P.read_weights(p)
        self.assertEqual(h, 9)
        self.assertEqual([(len(w), len(w[0]), len(b)) for w, b in layers], [(4, 5, 4), (3, 4, 3), (7, 3, 7)])


class TestSpace(unittest.TestCase):
    def test_the_space_command_lists_types_with_kinds_goods_and_sleep_kinds(self):
        old = space.TWINS
        space.TWINS = False
        try:
            sp = space.Space()
        finally:
            space.TWINS = old
        line = P.space_command(sp)
        words = line.split()
        self.assertEqual(words[:3], ["policy", "space", "types"])
        types = words[3].split(",")
        self.assertEqual(len(types), 48)
        self.assertIn("54:1", types)
        self.assertEqual(words[4], "goods")
        self.assertEqual(words[5].split(","), sp.goods)
        self.assertEqual(words[6], "sleep")


if __name__ == "__main__":
    unittest.main()


class TestSetupView(unittest.TestCase):
    """policy_play.setup's view argument as the agent's command (a stand-in window keeps what it is told)."""

    def test_view_off_all_or_named_anchors_become_one_command(self):
        try:
            from shctrain import policy_play as PP
        except Exception as err:        # (evaluator needs the manager's modules)
            self.skipTest(f"policy_play does not import here: {err}")

        class W:
            def __init__(self):
                self.said = []

            def a(self, cmd):
                self.said.append(cmd)
                return {"ok": True}

        sp = space.Space()
        for view, want in [(False, "policy view off"), (True, "policy view on"),
                           (["keep", "stockpile", "trees", "last"], "policy view on keep stockpile trees last")]:
            w = W()
            PP.setup(w, sp, view=view)
            self.assertEqual([c for c in w.said if c.startswith("policy view") and " every " not in c], [want])

    def test_every_is_always_said_zero_by_default(self):
        try:
            from shctrain import policy_play as PP
        except Exception as err:
            self.skipTest(f"policy_play does not import here: {err}")

        class W:
            def __init__(self):
                self.said = []

            def a(self, cmd):
                self.said.append(cmd)
                return {"ok": True}

        for kw, want in [({}, ["policy view every 0", "policy layout every 0"]),
                         ({"view_every": 200, "layout_every": 100}, ["policy view every 200", "policy layout every 100"])]:
            w = W()
            PP.setup(w, space.Space(), **kw)
            self.assertEqual([c for c in w.said if c.startswith(("policy view every", "policy layout every"))], want)


class TestSetupGround(unittest.TestCase):
    """policy_play.setup's ground argument: `policy ground on|off` always said; off is said only to
    an agent that has it (an older one answers "policy takes ..."), on to one without it fails."""

    def test_ground_is_said_on_or_off_and_an_older_agent_may_lack_it_only_when_off(self):
        try:
            from shctrain import policy_play as PP
            from shctrain import evaluator as E
        except Exception as err:
            self.skipTest(f"policy_play does not import here: {err}")

        class W:
            def __init__(self, old=False):
                self.said, self.old = [], old

            def a(self, cmd):
                if self.old and cmd.startswith("policy ground"):
                    raise E.WindowError('policy takes space, spec, ... or spotcheck, not "ground"')
                self.said.append(cmd)
                return {"ok": True}

        for ground, want in [(False, ["policy ground off"]), (True, ["policy ground on"])]:
            w = W()
            PP.setup(w, space.Space(), ground=ground)
            self.assertEqual([c for c in w.said if c.startswith("policy ground")], want)
            self.assertEqual(w.said[-1], "policy spec")
        w = W(old=True)
        PP.setup(w, space.Space())
        self.assertEqual(w.said[-1], "policy spec")
        with self.assertRaises(E.WindowError):
            PP.setup(W(old=True), space.Space(), ground=True)

    def test_a_run_has_it_off_by_default(self):
        try:
            from shctrain import rl
        except Exception as err:
            self.skipTest(f"rl does not import here: {err}")
        self.assertIs(rl.DEFAULTS["ground"], False)
