import unittest

from shctrain import openings as O


class Openings(unittest.TestCase):
    NAMES = {1: "Hovel", 2: "Orchard", 3: "Hut", 4: "Granary"}

    def game(self, score, builds):
        return {"score": [score, 0, 0], "genome": {"timed": [[t, ["build", ty, 0, 0]] for t, ty in builds] + [[50, ["tax", 3]]]}}

    def test_an_opening_is_the_kinds_built_most_early_whatever_their_order(self):
        a = [(100, 1), (200, 2), (300, 2), (400, 3), (500, 4), (600, 4), (5000, 1), (5100, 1)]
        b = [(100, 4), (150, 4), (200, 3), (300, 2), (900, 2), (2999, 1)]
        self.assertEqual(O.opening(self.game(1, a)["genome"]["timed"], self.NAMES), "Granary + Hovel + Orchard")
        self.assertEqual(O.opening(self.game(1, b)["genome"]["timed"], self.NAMES), "Granary + Hovel + Orchard")
        self.assertEqual(O.opening([[100, ["tax", 2]], [4000, ["build", 1, 0, 0]]], self.NAMES), "nothing built")

    def test_families_count_share_and_score(self):
        games = [self.game(10, [(1, 1)]), self.game(30, [(1, 1)]), self.game(50, [(1, 2)]), self.game(5, [])]
        rows = O.families(games, self.NAMES, keep=2)
        self.assertEqual([(r["name"], r["n"], r["share"], r["mean"], r["best"]) for r in rows[:2]],
                         [("Hovel", 2, 0.5, 20.0, 30.0), ("Orchard", 1, 0.25, 50.0, 50.0)])
        self.assertEqual((rows[2]["name"], rows[2]["n"], rows[2]["kinds"]), ("others", 1, 1))


if __name__ == "__main__":
    unittest.main()
