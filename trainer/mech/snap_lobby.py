"""Snapshot games, then back to the lobby and a lobby game, several rounds: the path that crashed
(a video on the way to the menu used the closed sound driver). python3 mech/snap_lobby.py PID ROUNDS"""
import random, sys, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import SnapWindow, LobbyWindow
from shctrain import evaluator as E
from shctrain.mutate import random_genome
from shctrain.space import Space
pid, rounds = int(sys.argv[1]), int(sys.argv[2])
sp = Space(); plans = [random_genome(random.Random(i), sp) for i in range(1, 4)]
w = SnapWindow(pid); lw = LobbyWindow(pid)
for k in range(rounds):
    w.ready = False
    for i in range(3):
        r = w.play(plans[i]); print("snap", i, r.score, r.secs, flush=True)
    for i in range(3):
        r = lw.play(plans[i]); print("lobby", i, r.score, r.secs, flush=True)
print("ok", w.a("sound"))
