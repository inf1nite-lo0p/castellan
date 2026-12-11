"""Seconds per game, lobby start vs snapshot start, same plans, all windows at once.
python3 mech/snap_speed.py N PID...  (each window: N lobby games, then N snapshot games, on the
soak's plans 0..N-1 shifted per window); prints per-window means and whether results agree."""
import json, sys, threading, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import LobbyWindow, SnapWindow0
from mech.snap_soak import plans
n = int(sys.argv[1]); pids = [int(p) for p in sys.argv[2:]]
pool = plans(); out = {}
def run(j, pid):
    ks = [(j * 7 + i) % len(pool) for i in range(n)]
    rows = {}
    for mode, W in (("lobby", LobbyWindow), ("snap", SnapWindow0)):
        w = W(pid); w.play(pool[ks[0]])            # warm-up (snap: makes the start save)
        t = time.time()
        rows[mode] = [(lambda r: (r.gold, r.people, tuple(map(tuple, r.prints))))(w.play(pool[k])) for k in ks]
        rows[mode + "_s"] = round((time.time() - t) / n, 2)
    out[pid] = rows
th = [threading.Thread(target=run, args=(j, p)) for j, p in enumerate(pids)]
[t.start() for t in th]; [t.join() for t in th]
for p, r in out.items():
    same = sum(a[:2] == b[:2] for a, b in zip(r["lobby"], r["snap"]))
    ident = sum(a == b and len(a[2]) > 0 for a, b in zip(r["lobby"], r["snap"]))
    print(json.dumps({"pid": p, "lobby_s": r["lobby_s"], "snap_s": r["snap_s"], "same_result": f"{same}/{n}",
                      "same_prints_every_200_ticks": f"{ident}/{n}"}))
L = sum(r["lobby_s"] for r in out.values()) / len(out); S = sum(r["snap_s"] for r in out.values()) / len(out)
print(json.dumps({"lobby_s": round(L, 2), "snap_s": round(S, 2), "windows": len(out), "games_each": n}))
