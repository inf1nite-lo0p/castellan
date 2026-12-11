"""savediff after one game played from a tick-1 save: which data-section words that hold heap
addresses differ between the save and the end of the game. python3 mech/snap_diff.py PID [soundoff]"""
import json, random, sys, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import SnapWindow
from shctrain import genome as G, evaluator as E
from shctrain.mutate import random_genome
from shctrain.space import Space
from bench import RULES

pid = int(sys.argv[1]); off = 'soundoff' in sys.argv
w = SnapWindow(pid)
w.prepare()
w.a(f"poke i32 {E.FRAME_TICKS_AT} {E.FRAME_TICKS}")
if off:
    print(w.a("sound off"))
w.a(f"seed {w.seed}"); w.a("plan clear")
g = random_genome(random.Random(1), Space())
w.many(["at 1 speed 100000"] + [f"at 1 {r}" for r in RULES] + ["at 1 tax 3", "at 1 save 0"] + G.commands(g) + [f"at {E.END} snapshot", f"at {E.END+1} speed 20"])
w.a("restart nowait")
while (lambda st: st["pending"] and (not st.get("next") or st["next"][0][0] <= E.END + 1))(w.a("plan", timeout=30)):
    time.sleep(0.2)
time.sleep(2)
d = w.a("savediff 0 400", timeout=120)
print("words", d["words"], "pointers", d["pointers"], "regions", d["regions"])
for f, l, n, a, b in d["groups"]:
    print(f"{f:#010x}..{l:#010x} {n:5d}  saved {a:#010x} now {b:#010x}")
