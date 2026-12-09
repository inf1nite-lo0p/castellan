"""Add the good and bad things the type table missed (build types above 255: statues, shrines, the
dancing bear, cesspits, stakes, gibbets...; atlas/mechanics/fear.md) to the action space.

    python3 -m shctrain.add_things PID

One type per kind is scanned with the game's placement check; the other looks of that kind (same
building, another picture) share its sites.
"""
import json
import os
import sys

from bench import PRESET, SEED
from shcbot import man
from shctrain.build_space import BOX

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    pid = int(sys.argv[1])
    path = os.path.join(HERE, "space_awlub.json")
    space = json.load(open(path))
    fear = json.load(open(os.path.join(HERE, "..", "atlas", "mechanics", "fear.json")))["things"]

    def a(cmd):
        r = man.call(f"agent {pid} {cmd}", 300)
        if not r.get("ok"):
            sys.exit(f"{cmd}: {r.get('error', r)}")
        return r

    a("quit"); a("lobby"); a(f"setup raw {PRESET['raw']}"); a(f"seed {SEED}"); a("plan clear")
    a("at 1 families off"); a("at 2 speed 20"); a("restart")
    sizes = dict(map(tuple, a("types")["types"]))       # each type's footprint, from the game
    x0, x1, y0, y1 = BOX
    tiles = [(x, y) for x in range(x0, x1 + 1, 3) for y in range(y0, y1 + 1, 3)]
    for side in ("good", "bad"):
        for thing in fear[side]:
            types = [t for t in thing["types"] if str(t) not in space["types"]]
            if not types:
                continue
            ok = []
            for i in range(0, len(tiles), 400):
                part = tiles[i:i + 400]
                rs = man.send([f"agent {pid} check {types[0]} {x} {y}" for x, y in part], timeout=300)
                ok += [list(t) for t, r in zip(part, rs) if r.get("can_build")]
            print(f"{thing['name']:16} ({side}) types {types}: {len(ok)} sites", flush=True)
            if not ok:
                continue
            for t in types:
                space["types"][str(t)] = {"name": f"{thing['name'].title()} ({side} thing)", "kind": thing["kind"],
                                          "size": sizes.get(t, 2), "cost": [0, 0, 0, 0, thing["gold"]]}
                space["sites"][str(t)] = ok
    json.dump(space, open(path, "w"))
    print("wrote", path, len(space["types"]), "types")
    man.call(f"agent {pid} quit")


if __name__ == "__main__":
    main()
