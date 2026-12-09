"""Control for the round-two fix: plan B right after plan A (a town that ends with a big tax day),
with the agent's books emptied at the start (`steady books on`) or not (`off`).

    python3 mech/det2_control.py PID A B PAIRS"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from shctrain import evaluator as E                                 # noqa: E402
from mech.det2_lib import logged, first_diff_core                    # noqa: E402

pid, a, b, pairs = int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
L = logged("runs/train/econ3", [a, b])
w = E.Window(pid)
for books in ["off", "on"] * pairs:
    print("steady books", books, w.a(f"steady books {books}"), flush=True)
    w.play(L[a]["genome"])
    r = w.play(L[b]["genome"])
    tick0 = [s for s in r.saws if s[0] == 0]
    print(books, b, r.gold, r.people, "log", L[b]["gold"], L[b]["people"], "vs_log", first_diff_core(r.prints, L[b]["prints"]), "tick-0 firings", tick0, flush=True)
w.a("steady books on")
