"""Does a plan's result depend on the game played before it in the window? Snapshot starts
(tick-0 save). python3 mech/snap_history.py PID PLAN PRED..."""
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import SnapWindow0
from mech.snap_soak import plans
pool = plans(); pid, k = int(sys.argv[1]), int(sys.argv[2])
w = SnapWindow0(pid)
for p in [int(x) for x in sys.argv[3:]]:
    a = w.play(pool[p]); b = w.play(pool[k])
    print("after", p, a.score, "->", k, b.score, flush=True)
