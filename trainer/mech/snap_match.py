"""Does a game loaded from the tick-0 save (SnapWindow0) end as the usual lobby start does
(LobbyWindow), plan by plan? python3 mech/snap_match.py N PID... (plans split over the windows)"""
import json, random, sys, threading
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import SnapWindow0, LobbyWindow
from mech.snap_soak import plans
n = int(sys.argv[1]); pids = [int(p) for p in sys.argv[2:]]
pool = plans(); pick = random.Random(3).sample(range(len(pool)), n)
rows, lock = [], threading.Lock()
def run(i, pid):
    s, l = SnapWindow0(pid), LobbyWindow(pid)
    for k in pick[i::len(pids)]:
        a = l.play(pool[k]); b = s.play(pool[k]); c = s.play(pool[k]); d = l.play(pool[k])
        with lock:
            rows.append((k, a.score, b.score, c.score, a.secs, b.secs, c.secs, d.score))
            print(k, "lobby", a.score, d.score, "snap0", b.score, c.score, "same" if a.score == b.score == c.score else "DIFFERENT", flush=True)
th = [threading.Thread(target=run, args=(i, p)) for i, p in enumerate(pids)]
[t.start() for t in th]; [t.join() for t in th]
same = sum(r[1] == r[2] == r[3] for r in rows)
print(json.dumps({"plans": len(rows), "same": same, "snap_repeats": sum(r[2] == r[3] for r in rows),
                  "lobby_repeats": sum(r[1] == r[7] for r in rows), "near_1pct": sum(abs(r[1][0] - r[2][0]) <= 0.01 * r[1][0] for r in rows), "lobby_s": round(sum(r[4] for r in rows) / len(rows), 2),
                  "snap_s": round(sum(r[5] + r[6] for r in rows) / 2 / len(rows), 2)}))
