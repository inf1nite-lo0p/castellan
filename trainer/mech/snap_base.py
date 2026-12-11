"""Lobby-start games (evaluator.Window, as the trainer plays now) in several windows at once:
seconds per game and results. python3 mech/snap_base.py N PID..."""
import random, sys, time, threading, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E
from mech.snap_lib import LobbyWindow
from shctrain.mutate import random_genome
from shctrain.space import Space
n = int(sys.argv[1]); pids = [int(p) for p in sys.argv[2:]]
sp = Space(); plans = [random_genome(random.Random(i), sp) for i in range(1, 4)]
out = {}
def run(pid):
    w = LobbyWindow(pid); w.play(plans[0]); rows = []
    for i in range(n):
        t = time.time(); r = w.play(plans[i % 3]); rows.append((i % 3, r.gold, r.people, round(time.time() - t, 2)))
    out[pid] = rows
th = [threading.Thread(target=run, args=(p,)) for p in pids]
t0 = time.time(); [t.start() for t in th]; [t.join() for t in th]
for p, rows in out.items():
    print(p, "mean s/game", round(sum(r[3] for r in rows) / len(rows), 2), rows)
print("games", sum(len(r) for r in out.values()), "wall", round(time.time() - t0, 1))
