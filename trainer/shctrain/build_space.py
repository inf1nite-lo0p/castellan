"""Make the action space file from the game itself.

    python3 -m shctrain.build_space PID [--step 3] [--out shctrain/space_awlub.json]

Starts the benchmark game in window PID and asks the game's own placement check, for every town
building type, at every STEP-th tile of the player's side of the map, whether it can be placed
there at the start. Types and costs come from the game (`types`, `costs`) and from the measured
type table (atlas/mechanics/map.json) when it exists.
"""
import argparse
import json
import os
import sys
import time

from bench import PRESET, SEED
from shcbot import man

HERE = os.path.dirname(os.path.abspath(__file__))
# Economy buildings only (the user's rule): housing, raw materials, farms and food, storage and
# trade, workshops whose goods sell, religion, inn, apothecary, wells, good things and bad things.
# No walls, gates, towers, traps or troop buildings. By build-menu type; kind, size and cost come
# from the measured table (shctrain/types.json, made by building each type once).
ECONOMY = [54,                              # hovel
           51, 56, 55, 90, 91,              # woodcutter, quarry, ox tether, iron mine, pitch rig
           70, 71, 72, 73, 78,              # wheat, hops, orchard, dairy, hunter
           74, 75, 76, 92,                  # mill, bakery, brewery, inn
           52, 80, 81, 77,                  # stockpile, granary, armory, marketplace
           50, 82, 83, 84, 85,              # fletcher, poleturner, blacksmith, armorer, tanner
           95, 96, 97, 93,                  # chapel, church, cathedral, apothecary
           160, 161, 162, 163, 164, 165, 166, 167, 168, 169, 170, 171,   # gardens
           175, 176, 177]                   # maypole, gallows, stocks
# Not in: 57 (tunnel entrance) and 59 (signpost) are not economy; 190-194 and 210/211 (kinds 80-87) have no
# name in the game's text and changed no popularity factor when built (atlas/mechanics/population.md).
# Wells (330, kind 27, size 3, 30 gold, 1 worker) and water pots (342, kind 70, size 4, 60 gold, 3 workers)
# were added to space_awlub.json by hand on 2026-12-09 (the type table does not place them): add them
# again after regenerating.
NAMES = {52: "Stockpile", 91: "Pitch rig"}
KIND_OF = {91: 6}                           # not placed by the table run (no oil in its box)
# Placed next to their own kind after the first: the spacing of their lattice.
LATTICE = {52: 5, 80: 4}
RARE = (56, 90, 91, 70, 71, 72, 73)       # rock, ore, oil, oasis: few sites
FINE_BELOW = 60                             # types with fewer sites than this get a tile-by-tile scan
GOODS = ["wood", "stone", "iron", "pitch", "hops", "wheat", "flour", "bread", "cheese", "meat", "apples", "ale",
         "bows", "crossbows", "spears", "pikes", "maces", "swords", "leather_armor", "metal_armor"]
# Production choice values per workshop kind (game command 33), from atlas/mechanics/trade.json when measured.
CHOICES = {12: [17, 18], 14: [19, 20], 13: [21, 22]}   # fletcher bows|crossbows, poleturner spears|pikes, blacksmith maces|swords
BOX = (40, 330, 200, 399)       # x0, x1, y0, y1: the player's side of Aw-Lub, generously


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("pid", type=int, nargs="+", help="one window, or several to split the scan across")
    ap.add_argument("--share", default=None, help="I/N: scan only every N-th type starting at I (used by the split)")
    ap.add_argument("--step", type=int, default=3)
    ap.add_argument("--out", default=os.path.join(HERE, "space_awlub.json"))
    a_ = ap.parse_args()
    if len(a_.pid) > 1:
        return split(a_)
    a_.pid = a_.pid[0]

    def a(cmd, timeout=300):
        r = man.call(f"agent {a_.pid} {cmd}", timeout)
        if not r.get("ok"):
            sys.exit(f"{cmd}: {r.get('error', r)}")
        return r

    table = json.load(open(os.path.join(HERE, "types.json")))
    a("quit"); a("lobby"); a(f"setup raw {PRESET['raw']}"); a(f"seed {SEED}"); a("plan clear")
    a("at 1 families off"); a("at 2 speed 20")
    a("restart")
    sizes = dict(map(tuple, a("types")["types"]))
    costs = {c[0]: {"name": c[1], "cost": c[2:7]} for c in a("costs")["costs"]}
    types = {}
    for ty in ECONOMY:
        row = table.get(str(ty), {})
        kind = row.get("kind") if row.get("kind") is not None else KIND_OF.get(ty)
        if kind is None or ty not in sizes:
            print("left out (not placed by the type table):", ty, row.get("note"))
            continue
        c = costs.get(kind, {})
        name = NAMES.get(ty) or c.get("name") or f"kind {kind}"
        if name.isdigit():
            name = f"kind {kind} (good or bad thing)"
        types[ty] = {"name": name, "kind": kind, "size": sizes[ty], "cost": c.get("cost") or [0, 0, 0, 0, 0]}
    x0, x1, y0, y1 = BOX
    tiles = [(x, y) for x in range(x0, x1 + 1, a_.step) for y in range(y0, y1 + 1, a_.step)]
    sites, t0 = {}, time.time()
    # Gardens are one kind in twelve looks: one scan per size serves them all.
    same = {}
    todo = [ty for ty in types if same.setdefault((types[ty]["kind"], types[ty]["size"]), ty) == ty]
    todo.sort(key=lambda ty: (ty not in RARE, ty))          # the slow ones first, spread over the windows
    if a_.share:
        i, n = map(int, a_.share.split("/"))
        todo = todo[i::n]
    for ty in todo:
        ok = []
        for i in range(0, len(tiles), 400):
            part = tiles[i:i + 400]
            rs = man.send([f"agent {a_.pid} check {ty} {x} {y}" for x, y in part], timeout=300)
            ok += [list(t) for t, r in zip(part, rs) if r.get("can_build")]
        if len(ok) < FINE_BELOW and a_.step > 1:      # rare ground (oasis, rock, ore, oil): every tile
            ok = []
            fine = [(x, y) for x in range(x0, x1 + 1) for y in range(y0, y1 + 1)]
            for i in range(0, len(fine), 400):
                part = fine[i:i + 400]
                rs = man.send([f"agent {a_.pid} check {ty} {x} {y}" for x, y in part], timeout=300)
                ok += [list(t) for t, r in zip(part, rs) if r.get("can_build")]
        sites[ty] = ok
        print(f"{types[ty]['name']:24} type {ty:3} size {types[ty]['size']:2}: {len(ok):5} sites ({time.time() - t0:.0f} s)", flush=True)
    if not a_.share:
        for ty in types:
            sites.setdefault(ty, sites[same[(types[ty]["kind"], types[ty]["size"])]])
    json.dump({"map": "aw lub watchers", "box": BOX, "step": a_.step, "types": types, "sites": sites,
               "lattice": LATTICE, "goods": GOODS,
               "choices": CHOICES}, open(a_.out, "w"))
    print("wrote", a_.out)
    man.call(f"agent {a_.pid} quit")


def split(a_):
    """One scan per window, each on its share of the types; then one file."""
    import subprocess
    n = len(a_.pid)
    parts = [f"{a_.out}.part{i}" for i in range(n)]
    procs = [subprocess.Popen([sys.executable, "-u", "-m", "shctrain.build_space", str(pid), "--step", str(a_.step),
                               "--share", f"{i}/{n}", "--out", parts[i]]) for i, pid in enumerate(a_.pid)]
    if any(p.wait() for p in procs):
        sys.exit("a scan failed; the parts that finished are kept: " + " ".join(parts))
    out = json.load(open(parts[0]))
    for f in parts[1:]:
        out["sites"].update(json.load(open(f))["sites"])
    types, same = out["types"], {}
    for ty in types:
        first = same.setdefault((types[ty]["kind"], types[ty]["size"]), ty)
        out["sites"].setdefault(ty, out["sites"][first])
    json.dump(out, open(a_.out, "w"))
    for f in parts:
        os.remove(f)
    print("wrote", a_.out, {types[t]["name"]: len(v) for t, v in out["sites"].items()})


if __name__ == "__main__":
    main()
