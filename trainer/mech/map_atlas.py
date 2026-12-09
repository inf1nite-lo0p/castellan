"""Assemble the Aw-Lub ground atlas from the placement scans and the memory dump.

    python3 -m mech.map_atlas          # writes atlas/mechanics/map_awlub.json (+ map_awlub.png)

Inputs (mech/data/): scan_TYPE_20-380_200-399_s1.json (the game's `check` at every anchor of
x 20..380, y 200..399 in a fresh game, tick ~280), the smaller scans of types 70/71/73/52/80, and
the per-tile arrays read from memory (map_mem.py: flags at map+0x165160, ground at map+0x1B3FE0,
building id at map+0x2029B0). Masks are run-length rows: rows[y] = [[x0, length], ...].
"""
from collections import deque
import json
import math
import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.map_mem import Tiles  # noqa: E402
from mech.map_scan import load  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "data")
OUT = os.path.join(HERE, "..", "atlas", "mechanics")
REG = "20-380_200-399_s1"
WINPY = "/mnt/c/Users/Mohammad/AppData/Local/Programs/Python/Python312/python.exe"

F_TREE, F_LINE, F_ROCK, F_STONE, F_IRON = 0x1000, 0x100000, 0x80, 0x20000, 0x80000
F_BLOCK = F_TREE | F_LINE | F_ROCK | 0x100 | 0x400 | 0x2
STOCKPILE = [(204, 325, 5)]
GRANARIES = [(194, 346, 4), (198, 346, 4)]
KEEP = (197, 323)


def rle(pred):
    rows = []
    for y in range(400):
        runs, x = [], 0
        while x < 400:
            if pred(x, y):
                s = x
                while x < 400 and pred(x, y):
                    x += 1
                runs.append([s, x - s])
            else:
                x += 1
        rows.append(runs)
    return rows


def scan(ty, reg=REG):
    return load(os.path.join(DATA, f"scan_{ty}_{reg}.json"))[1]


def main():
    T = Tiles()
    one = scan(58)
    fl = lambda x, y: T.get(0x165160, x, y)  # noqa: E731
    gr = lambda x, y: T.get(0x1B3FE0, x, y)  # noqa: E731
    bid = lambda x, y: T.get(0x2029B0, x, y)  # noqa: E731

    def mem_free(x, y):
        return T.ok(x, y) and bid(x, y) == 0 and not fl(x, y) & F_BLOCK

    # the memory rule against the game's own size-1 check (reason 17 = near the enemy: not ground)
    agree = dis = 0
    for (x, y), v in one.items():
        if v == 17:
            continue
        if mem_free(x, y) == (v == 255):
            agree += 1
        else:
            dis += 1

    def free(x, y):
        v = one.get((x, y))
        return v == 255 if v is not None and v != 17 else mem_free(x, y)

    tree = lambda x, y: T.ok(x, y) and bool(fl(x, y) & F_TREE)  # noqa: E731
    stone_core = lambda x, y: T.ok(x, y) and bool(fl(x, y) & F_STONE)  # noqa: E731
    iron_core = lambda x, y: T.ok(x, y) and bool(fl(x, y) & F_IRON)  # noqa: E731
    anchors = {}
    for ty in (54, 51, 72, 56, 90, 91):
        c = scan(ty)
        anchors[ty] = sorted(p for p, v in c.items() if v == 255)
    for ty, reg in ((70, "150-265_345-392_s1"), (71, "150-265_345-392_s1"), (73, "150-265_345-392_s1"),
                    (52, "150-260_290-365_s1"), (80, "150-260_290-365_s1")):
        c = scan(ty, reg)
        anchors[ty] = sorted(p for p, v in c.items() if v == 255)
    farm_plots = [[x, y, 11] for x, y in anchors[72]]
    plot_tiles = {(x + i, y + j) for x, y, s in farm_plots for i in range(s) for j in range(s)}
    stone_cores = sorted(p for p in ((x, y) for y in range(400) for x in range(400)) if stone_core(*p))
    iron_cores = sorted(p for p in ((x, y) for y in range(400) for x in range(400)) if iron_core(*p))
    trees = sorted((x, y) for y in range(400) for x in range(400) if tree(x, y))
    near_enemy = sorted(p for p, v in one.items() if v == 17)

    # ---- walking distance: 8-connected, every step the same time (measured: map_detour.py), corner
    # cutting allowed; a BFS over free tiles (buildings, trees, walls, rock are obstacles)
    def bfs(sources):
        dist = {s: 0 for s in sources}
        q = deque(sources)
        while q:
            x, y = q.popleft()
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    n = (x + dx, y + dy)
                    if (dx or dy) and n not in dist and free(*n):
                        dist[n] = dist[(x, y)] + 1
                        q.append(n)
        return dist

    def ring(x, y, s):
        """Free tiles touching a footprint (8-neighbourhood): where a walker enters/leaves."""
        out = []
        for i in range(-1, s + 1):
            for j in range(-1, s + 1):
                if 0 <= i < s and 0 <= j < s:
                    continue
                if free(x + i, y + j):
                    out.append((x + i, y + j))
        return out

    def near(tiles):
        """Free tiles next to a set of (possibly blocked) target tiles."""
        out = set()
        for x, y in tiles:
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    if free(x + dx, y + dy):
                        out.add((x + dx, y + dy))
        return out

    targets = {
        "oasis_farm_plot": [(x, y) for x, y in plot_tiles],
        "tree": trees,
        "stone_quarry_anchor_footprint": sorted({(x + i, y + j) for x, y in anchors[56] for i in range(6) for j in range(6)}),
        "iron_mine_anchor_footprint": sorted({(x + i, y + j) for x, y in anchors[90] for i in range(4) for j in range(4)}),
    }
    sources = {"stockpile_204_325": STOCKPILE[0], "granary_194_346": GRANARIES[0], "granary_198_346": GRANARIES[1]}
    distances = {}
    for sname, (sx, sy, ss) in sources.items():
        src_tiles = [(sx + i, sy + j) for i in range(ss) for j in range(ss)]
        src_ring = ring(sx, sy, ss)
        dist = bfs(src_ring)
        row = {}
        for tname, tt in targets.items():
            if not tt:
                row[tname] = None
                continue
            ends = near(tt) if tname == "tree" else set(tt) | near(tt)
            # straight line (no obstacles) between the same end points: Chebyshev, the walk metric
            sl = min((max(abs(a - c), abs(b - d)), (c, d)) for a, b in src_ring for c, d in ends)
            w = min(((dist[e], e) for e in ends if e in dist), default=(None, None))
            row[tname] = {"straight_tiles": sl[0], "walk_tiles": w[0],
                          "detour": None if not w[0] else round(w[0] / max(sl[0], 1), 3),
                          "reached_at": None if w[1] is None else list(w[1]),
                          "euclid_footprint_to_target": round(min(math.hypot(a - c, b - d) for a, b in src_tiles
                                                                   for c, d in tt), 1)}
        distances[sname] = row

    tree_groves = {}
    for x, y in trees:
        side = "west" if x < 200 else "east"
        half = "south" if y >= 200 else "north"
        g = tree_groves.setdefault(f"{half}_{side}", [])
        g.append([x, y])

    atlas = {
        "map": "aw lub watchers", "size": [400, 400],
        "coords": "x, y tile coordinates as `build`/`check` take them; the playable map is a diamond: "
                  "tile valid iff mask 'valid' (|x-199.5|+|y-199.5| <~ 200); a building at anchor (X,Y) "
                  "with size S covers x X..X+S-1, y Y..Y+S-1",
        "when": "fresh benchmark game (preset, seed 1181), tick ~280, before any of your own building",
        "method": {
            "placement": "the game's own placement check (`check TYPE X Y`) at every anchor of x 20..380, "
                         "y 200..399 for types 58 (size 1), 54, 51, 72, 56, 90, 91; smaller boxes for 70, 71, 73, 52, 80",
            "ground": "per-tile arrays read from game memory: flags u32 at map(0xFBB5E8)+0x165160, ground u8 "
                      "at +0x1B3FE0, building id i16 at +0x2029B0; tile index = rows[y].start + x (table 0xB32340)",
            "memory_rule_vs_check": {"rule": "free iff valid and building id 0 and not flags & 0x101582 "
                                             "(0x1000 tree, 0x100000 wall/cliff line, 0x80 rock, 0x100/0x400/0x2 "
                                             "stockpile/keep parts)",
                                     "agree": agree, "disagree": dis},
            "trees": "flag 0x1000 (a tree trunk tile); confirmed: exactly the tiles inside the groves where the "
                     "size-1 check refuses, spaced every 3 tiles; flag 0x2000 marks the grove floor "
                     "(placeable, walkable)",
            "walk": "BFS over free tiles, 8 directions, every step one tile (a diagonal step takes as long as a "
                    "straight one: measured), corner cutting allowed; from the free tiles touching the source "
                    "footprint to the free tiles touching (or on) the target. Checked against a woodcutter's real "
                    "walk: 76 vs 76 steps (open ground) and 94 predicted vs 95 walked (around a row of hovels)",
        },
        "masks": {
            "valid": rle(T.ok),
            "free": rle(free),
            "tree": rle(tree),
            "line_wall_cliff": rle(lambda x, y: T.ok(x, y) and bool(fl(x, y) & F_LINE)),
            "rock": rle(lambda x, y: T.ok(x, y) and bool(fl(x, y) & F_ROCK)),
            "building_at_start": rle(lambda x, y: T.ok(x, y) and bid(x, y) != 0),
            "oasis_ground": rle(lambda x, y: T.ok(x, y) and gr(x, y) == 16 and not (165 <= x <= 180 and 320 <= y <= 350)
                                and not (165 <= x <= 180 and 40 <= y <= 80)),
            "oasis_farm_plots": rle(lambda x, y: (x, y) in plot_tiles),
            "near_enemy_refused": rle(lambda x, y, s=set(near_enemy): (x, y) in s),
            "anchor_hovel_54": rle(lambda x, y, s=set(anchors[54]): (x, y) in s),
            "anchor_woodcutter_51": rle(lambda x, y, s=set(anchors[51]): (x, y) in s),
        },
        "mask_region_note": "anchor_* masks cover only the scanned box x 20..380, y 200..399; 'free' uses "
                            "the check inside the box and the memory rule outside it",
        "anchors": {
            "apple_orchard_72": anchors[72], "wheat_farm_70": anchors[70], "hops_farm_71": anchors[71],
            "dairy_farm_73": anchors[73], "quarry_56": anchors[56], "iron_mine_90": anchors[90],
            "pitch_rig_91": anchors[91], "stockpile_52_next_to_start_pile": anchors[52],
            "granary_80_count_in_box": len(anchors[80]),
        },
        "resources": {
            "farm_plots": {"note": "oasis is laid out as 11x11 plots with 1-tile lanes between; a farm fits only "
                                   "wholly on one plot, so at most one farm per plot whatever its size",
                           "plots_xy_size": farm_plots},
            "stone_cores": stone_cores, "iron_cores": iron_cores,
            "pitch": "no pitch-rig anchor anywhere in x 20..380, y 200..399 (and none on a 4-step grid of the whole map)",
            "trees": tree_groves,
        },
        "distances": distances,
    }
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, "map_awlub.json")
    json.dump(atlas, open(path, "w"), separators=(",", ":"))
    print(path, "memory rule agree/disagree", agree, dis)
    print(json.dumps(distances, indent=1))
    picture(T, free, tree, plot_tiles, stone_cores, iron_cores, near_enemy)
    return atlas


def picture(T, free, tree, plot_tiles, stone_cores, iron_cores, near_enemy):
    """map_awlub.png, 2 px per tile, via the Windows Python (numpy + cv2)."""
    col = {0: (0, 0, 0), 1: (200, 190, 150), 2: (90, 90, 90), 3: (30, 110, 30), 4: (120, 200, 90),
           5: (160, 160, 175), 6: (200, 90, 40), 7: (180, 60, 180), 8: (60, 60, 200)}
    grid = []
    ne = set(near_enemy)
    sc = set(stone_cores)
    for y in range(400):
        row = []
        for x in range(400):
            if not T.ok(x, y):
                v = 0
            elif (x, y) in ne:
                v = 7
            elif tree(x, y):
                v = 3
            elif T.get(0x165160, x, y) & F_STONE or (x, y) in sc:
                v = 5
            elif T.get(0x165160, x, y) & F_IRON:
                v = 6
            elif T.get(0x2029B0, x, y):
                v = 8
            elif not free(x, y):
                v = 2
            elif (x, y) in plot_tiles:
                v = 4
            else:
                v = 1
            row.append(v)
        grid.append(row)
    src = os.path.join(DATA, "picture.json")
    json.dump({"grid": grid, "palette": {str(k): v for k, v in col.items()}}, open(src, "w"))
    render = os.path.join(DATA, "render.py")
    open(render, "w").write(
        "import sys, json, numpy as np, cv2\n"
        "d = json.load(open(sys.argv[1])); g = np.array(d['grid'])\n"
        "img = np.zeros(g.shape + (3,), np.uint8)\n"
        "for k, (r, gg, b) in d['palette'].items(): img[g == int(k)] = (b, gg, r)\n"
        "img = cv2.resize(img, (800, 800), interpolation=cv2.INTER_NEAREST)\n"
        "cv2.imwrite(sys.argv[2], img)\n")
    w = lambda p: subprocess.run(["wslpath", "-w", p], capture_output=True, text=True).stdout.strip()  # noqa: E731
    out = os.path.abspath(os.path.join(OUT, "map_awlub.png"))
    subprocess.run([WINPY, w(render), w(src), w(out)], check=True)
    print(out)


if __name__ == "__main__":
    main()
