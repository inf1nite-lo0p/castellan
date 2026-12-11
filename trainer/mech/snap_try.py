"""A few snapshot-start games in one window: timing and repeatability. python3 mech/snap_try.py PID N"""
import random, sys, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import SnapWindow
from shctrain.mutate import random_genome
from shctrain.space import Space
pid, n = int(sys.argv[1]), int(sys.argv[2])
sp = Space(); plans = [random_genome(random.Random(i), sp) for i in range(1, 4)]
w = SnapWindow(pid)
t = time.time(); w.start(); w.ready = True; print("start", round(time.time() - t, 1), "s", w.a("sound"))
for i in range(n):
    k = i % 3; t = time.time(); r = w.play(plans[k])
    print(k, r.gold, r.people, r.failed, round(time.time() - t, 2), "s", flush=True)
