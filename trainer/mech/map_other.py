"""Start another map (same preset otherwise) to see what Aw-Lub lacks: water, pitch, wild
animals. Saves `map` and `nature` at tick UNTIL and dumps the per-tile arrays.

    python3 -m mech.map_other PID "MAP NAME" [UNTIL]
"""
import json, os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from bench import PRESET, SEED  # noqa: E402
from mech.lab import Lab  # noqa: E402
from mech.map_dump import DIR, dump  # noqa: E402


def main(pid, name, until):
    lab = Lab(pid)
    for c in ("quit", "lobby", f"setup raw {PRESET['raw']}", f"setup map {name}", f"seed {SEED}", "plan clear",
              "at 1 speed 100000", f"at 1 norush {until + 1000}", f"at {until // 2} snapshot nature", f"at {until} snapshot map nature units", f"at {until + 1} speed 20"):
        lab.a(c)
    lab.a("restart nowait")
    while lab.a("plan")["pending"]:
        time.sleep(0.1)
    snap = [r for r in lab.a("results 0 1000")["results"] if r["cmd"].startswith("snapshot")][-1]["reply"]
    tag = name.replace(" ", "_")
    json.dump(snap, open(os.path.join(DIR, f"other_{tag}.json"), "w"))
    dump(lab, tag)
    return snap


if __name__ == "__main__":
    s = main(int(sys.argv[1]), sys.argv[2], int(sys.argv[3]) if len(sys.argv) > 3 else 2000)
    m, n = s["map"], s["nature"]
    print({k: len(v) for k, v in m.items() if isinstance(v, list)}, m["players"])
    print({k: v for k, v in n.items() if k not in ("columns", "series", "animal_list")})
    print(n["animal_list"][:10])
