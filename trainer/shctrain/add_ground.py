"""Add what is on the ground to the action space: where the trees and the stone are and where the
starting stockpile stands (from the measured map, atlas/mechanics/map_awlub.json). The search uses
it for one thing only, the length of a worker's walk (space.Space.walk).

    python3 -m shctrain.add_ground
"""
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    path = os.path.join(HERE, "space_awlub.json")
    space = json.load(open(path))
    m = json.load(open(os.path.join(HERE, "..", "atlas", "mechanics", "map_awlub.json")))
    x0, x1, y0, y1 = space["box"]                                   # this player's side
    inside = lambda p: x0 <= p[0] <= x1 and y0 <= p[1] <= y1
    trees = [p for grove in m["resources"]["trees"].values() for p in grove if inside(p)]
    stone = [p for p in m["resources"]["stone_cores"] if inside(p)]
    # The starting stockpile: 204..208 x 325..329 (map.md).
    space["ground"] = {"start_stockpile": [204, 325, 5], "trees": trees, "stone": stone}
    json.dump(space, open(path, "w"))
    print(f"{len(trees)} trees, {len(stone)} stone tiles")


if __name__ == "__main__":
    main()
