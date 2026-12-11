"""Religion coverage over time: same town as population_religion.py, one religious building at
tick 400; each game runs to tick U and reads the coverage fields (block+0x2B70 percent,
+0x2B6C people not blessed) right after. Run: python3 mech/population_religion_curve.py [TYPE] [hovels] [woodcutters] [X Y] [step]"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa
from mech.population_religion import town, B  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    typ = int(sys.argv[1]) if len(sys.argv) > 1 else 95
    nh = int(sys.argv[2]) if len(sys.argv) > 2 else 4
    nw = int(sys.argv[3]) if len(sys.argv) > 3 else 0
    x, y = (int(sys.argv[4]), int(sys.argv[5])) if len(sys.argv) > 5 else (217, 347)
    step = int(sys.argv[6]) if len(sys.argv) > 6 else 1000
    out = []
    for U in range(step, int(__import__("os").environ.get("UMAX", "10000")) + 1, step):
        run = rgame(lab, town(nh, nw) + [(400, f"build {typ} {x} {y}")], until=U, every=200)
        v = lab.a(f"peek i32 {TICK} {B + 0x2B70} {B + 0x2B6C}")["values"]
        s = run.at(U)
        out.append((U, v, s["state"]["people"], s["popularity"]["religion"], [f["error"] for f in run.failed]))
        print(typ, U, "tick,cov%,unblessed", v, "people", s["state"]["people"], "religion", s["popularity"]["religion"], [f["error"] for f in run.failed], flush=True)
    json.dump(out, open(f"/tmp/claude-1000/s/882669978045/scratchpad/relcurve_{typ}_{nh}_{nw}_{x}_{y}.json", "w"))
