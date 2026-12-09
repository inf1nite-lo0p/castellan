"""Where each building can stand, over the whole map (not a box of it).

    python3 -m shctrain.scan_map PID [PID...] [--step 2]

Asks the game's own placement check at every STEP-th tile of the whole map, at the start of the
benchmark game. Buildings of one footprint size that go on ordinary ground share one scan; those
that need special ground (rock, ore, oil, oasis) are scanned on their own, and tile by tile around
every hit. Writes shctrain/sites_awlub.json: {"step", "by_size": {size: [[x, y]...]},
"by_type": {type: [[x, y]...]}}; shctrain/space.py reads it in place of the old box's sites.
"""
import argparse, json, os, sys, time
from concurrent.futures import ThreadPoolExecutor
from bench import PRESET, SEED
from shcbot import man

HERE = os.path.dirname(os.path.abspath(__file__))
RARE = (56, 90, 91, 70, 71, 72, 73)         # rock, ore, oil, oasis
SIZE = 400


def start(pid):
    def a(cmd):
        r = man.call(f"agent {pid} {cmd}", 300)
        if not r.get("ok"):
            sys.exit(f"{pid} {cmd}: {r.get('error', r)}")
    a("quit"); a("lobby"); a(f"setup raw {PRESET['raw']}"); a(f"seed {SEED}"); a("plan clear")
    a("at 1 families off"); a("at 2 speed 20"); a("restart")


def check(pid, ty, tiles):
    ok = []
    for i in range(0, len(tiles), 400):
        part = tiles[i:i + 400]
        rs = man.send([f"agent {pid} check {ty} {x} {y}" for x, y in part], timeout=600)
        ok += [list(t) for t, r in zip(part, rs) if r.get("can_build")]
    return ok


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("pid", type=int, nargs="+")
    ap.add_argument("--step", type=int, default=2)
    a_ = ap.parse_args()
    space = json.load(open(os.path.join(HERE, "space_awlub.json")))
    types = {int(t): v for t, v in space["types"].items()}
    grid = [(x, y) for x in range(0, SIZE, a_.step) for y in range(0, SIZE, a_.step)]
    jobs = []                                   # (name, type to check with, tiles)
    by_size = {}
    for ty, v in sorted(types.items()):
        # Not the stockpile or the granary: after the first, they fit only beside their own kind.
        if ty not in RARE and ty not in (52, 80):
            by_size.setdefault(v["size"], ty)
    jobs += [(("size", size), ty) for size, ty in sorted(by_size.items())]
    jobs += [(("type", ty), ty) for ty in RARE if ty in types]
    for pid in a_.pid:
        start(pid)
    out, t0 = {"step": a_.step, "by_size": {}, "by_type": {}}, time.time()
    todo = list(jobs)

    def work(pid):
        while todo:
            (what, key), ty = todo.pop(0)
            ok = check(pid, ty, grid)
            if what == "type":                  # special ground: every tile around each hit
                near = sorted({(x + dx, y + dy) for x, y in ok for dx in range(-a_.step, a_.step + 1)
                               for dy in range(-a_.step, a_.step + 1)} - set(map(tuple, ok)))
                ok = sorted(ok + check(pid, ty, near))
            out["by_" + what][str(key)] = ok
            print(f"{what} {key} (checked with type {ty}, {types[ty]['name']}): {len(ok)} sites ({time.time() - t0:.0f} s)", flush=True)
            json.dump(out, open(os.path.join(HERE, "sites_awlub.json.part"), "w"))

    with ThreadPoolExecutor(len(a_.pid)) as ex:
        list(ex.map(work, a_.pid))
    json.dump(out, open(os.path.join(HERE, "sites_awlub.json"), "w"))
    os.remove(os.path.join(HERE, "sites_awlub.json.part"))
    print("wrote sites_awlub.json")
    for pid in a_.pid:
        man.call(f"agent {pid} quit")


if __name__ == "__main__":
    main()
