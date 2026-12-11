"""Religion's top step, tick by tick: the town of mech/community_religion_top.py run flat out to
tick T, then polled at speed 50 for W ticks: real popularity (block+0xCE4), coverage (+0x2B70),
people not blessed (+0x2B6C), people. Run: python3 mech/community_religion_window.py PID 7600 1600"""
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
import mech.population_lib as PL
from mech.population_religion import town
PL.FIELDS["unbl"] = 0x2B6C
lab = PL.Lab(int(sys.argv[1])); T, W = int(sys.argv[2]), int(sys.argv[3])
steps = town(4, 0) + [(400, "build 95 217 347 near 8"), (410, "build 95 205 352 near 8"), (420, "build 95 228 352 near 8"), (8000, "tax 8")]
rows, run = PL.window(lab, steps, T, W, names=("pop", "f_rel", "unbl", "people"))
prev = None
for t in sorted(rows):
    r = rows[t]
    key = (r["pop"], r["f_rel"], r["unbl"], r["people"])
    if key != prev:
        print(t, r, flush=True)
        prev = key
print("last tick", max(rows))
