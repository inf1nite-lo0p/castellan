"""Every placeable building type's kind and name, found by building each one once.

    python3 -m shctrain.type_table PID

Writes shctrain/types.json: {type: {"kind", "name", "size", "cost", "note"}}. Types the agent
cannot place yet (they need extra parameters: walls and the like) and types no site was found
for are listed with a note, so nothing is left out silently.
"""
import json
import os
import sys

from bench import PRESET, SEED
from shcbot import man

HERE = os.path.dirname(os.path.abspath(__file__))
BOX = (40, 330, 200, 399)


def main():
    pid = int(sys.argv[1])

    def raw(cmd, timeout=300):
        return man.call(f"agent {pid} {cmd}", timeout)

    def a(cmd):
        r = raw(cmd)
        if not r.get("ok"):
            sys.exit(f"{cmd}: {r.get('error', r)}")
        return r

    a("quit"); a("lobby"); a(f"setup raw {PRESET['raw']}"); a(f"seed {SEED}"); a("plan clear")
    for good, n in (("gold", 60000), ("wood", 3000), ("stone", 3000), ("iron", 500), ("pitch", 500)):
        a(f"at 1 pending 1 {good} {n}")
    a("at 1 families off"); a("at 1 speed 2000"); a("at 14000 speed 20")
    a("restart")
    import time
    while raw("state").get("tick", 0) < 14000:      # let the goods arrive (1 per 4 ticks)
        time.sleep(0.5)
    sizes = dict(map(tuple, a("types")["types"]))
    costs = {c[0]: {"name": c[1], "cost": c[2:7]} for c in a("costs")["costs"]}
    x0, x1, y0, y1 = BOX
    coarse = [(x, y) for x in range(x0, x1 + 1, 7) for y in range(y0, y1 + 1, 7)]
    out = {}
    for ty, size in sorted(sizes.items()):
        row = {"size": size}
        out[ty] = row
        site = None
        for step, tiles in ((7, coarse), (2, None)):
            tiles = tiles or [(x, y) for x in range(x0, x1 + 1, 2) for y in range(y0, y1 + 1, 2)]
            for i in range(0, len(tiles), 400):
                part = tiles[i:i + 400]
                rs = man.send([f"agent {pid} check {ty} {x} {y}" for x, y in part], timeout=300)
                hit = next((t for t, r in zip(part, rs) if r.get("can_build")), None)
                err = next((r.get("error") for r in rs if not r.get("ok")), None)
                if hit or err:
                    break
            if hit or err:
                site = hit
                break
        if err and not site:
            row["note"] = err
            print(ty, size, "->", err[:90], flush=True)
            continue
        if not site:
            why = next((r.get("why") for r in rs if r.get("why")), "no site found")
            row["note"] = f"no site found in the box: {why}"
            print(ty, size, "-> no site:", why[:80], flush=True)
            continue
        before = {b["id"] for b in a("buildings 1")["buildings"]}
        r = raw(f"build {ty} {site[0]} {site[1]}")
        if not r.get("ok"):
            row["note"] = r.get("error")
            print(ty, size, "-> build failed:", str(r.get("error"))[:90], flush=True)
            continue
        new = [b for b in a("buildings 1")["buildings"] if b["id"] not in before]
        kind = r.get("kind") or (new[0]["kind"] if new else None)
        c = costs.get(kind, {})
        row.update(kind=kind, name=c.get("name"), cost=c.get("cost"), records=len(new), built_at=list(site))
        print(ty, size, "-> kind", kind, c.get("name"), c.get("cost"), "records", len(new), flush=True)
        for b in new:                       # free the ground again
            raw(f"delete {b['id']}")
    json.dump(out, open(os.path.join(HERE, "types.json"), "w"), indent=1)
    print("wrote types.json:", sum(1 for r in out.values() if r.get("kind")), "of", len(out), "types placed")
    raw("quit")


if __name__ == "__main__":
    main()
