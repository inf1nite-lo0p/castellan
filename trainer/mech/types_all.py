"""Every building type the game accepts: what it is (kind, name, cost, workers), by placing one of each
in a game with plenty of goods. Writes atlas/mechanics/types_all.json.   python3 mech/types_all.py PID"""
import sys, json, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shcbot import man
from shctrain import scan_map as S
pid = int(sys.argv[1])
a = lambda c, t=60: man.call(f"agent {pid} {c}", t)
S.start(pid)
for g, n in (("gold", 200000), ("wood", 20000), ("stone", 20000), ("iron", 5000), ("pitch", 5000)):
    print(g, a(f"pending 1 {g} {n}").get("ok"))
time.sleep(8)
costs = {c[0]: (c[1], c[2:7]) for c in a("costs")["costs"]}
sites = json.load(open("shctrain/sites_awlub.json"))["by_size"]["13"]
spots = [(x, y) for x, y in sites if 60 <= x <= 330 and 150 <= y <= 330 and x % 16 == 0 and y % 16 == 0]
out, si = {}, 0
for ty in range(1, 400):
    r = a(f"check {ty} 230 350")
    if not r.get("ok") or r.get("size") is None:
        continue
    row = {"size": r["size"]}
    before = {b["id"]: b for b in a("buildings 1")["buildings"]}
    placed = None
    for _ in range(6):
        x, y = spots[si % len(spots)]; si += 1
        b = a(f"build {ty} {x} {y}")
        if b.get("ok"):
            placed = (x, y); break
        row["error"] = b.get("error")
    if placed:
        new = [b for b in a("buildings 1")["buildings"] if b["id"] not in before or b["stamp"] != before[b["id"]]["stamp"]]
        if new:
            k = new[0]["kind"]
            row.update(kind=k, name=costs.get(k, ("?",))[0], cost=costs.get(k, (0, None))[1], workers=new[0]["workers_need"], records=len(new))
            row.pop("error", None)
    out[ty] = row
    print(ty, row, flush=True)
json.dump(out, open("atlas/mechanics/types_all.json", "w"), indent=0)
