"""What differs between two saves of the same game at the same tick (two lobby starts, same seed):
nothing of the match, so every difference is state outside it (heap addresses, timers, handles)
that a load writes back. python3 mech/snap_diff2.py PID TICK [soundoff]"""
import sys, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import LobbyWindow
from shctrain import evaluator as E
pid, tick = int(sys.argv[1]), int(sys.argv[2])
w = LobbyWindow(pid)
for slot in (0, 1):
    w.prepare()
    w.a(f"poke i32 {E.FRAME_TICKS_AT} {E.FRAME_TICKS}")
    if 'soundoff' in sys.argv:
        w.a("sound off")
    w.a(f"seed {w.seed}"); w.a("plan clear")
    w.many([f"at {tick} save {slot}", "at 1 speed 100000", "at 3000 snapshot", "at 3001 speed 20"])
    w.a("restart nowait")
    while w.a("plan")["pending"]:
        time.sleep(0.1)
d = w.a("savediff 0 300 1", timeout=120)
print("words", d["words"], "pointer-like", d["pointers"])
for f, l, n, a, b in d["groups"]:
    print(f"{f:#010x}..{l:#010x} {n:4d}  {a:#010x} {b:#010x}")
