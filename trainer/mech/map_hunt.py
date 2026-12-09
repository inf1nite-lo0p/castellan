"""On Marshy Mayhem (wild animals, kind 47): does a hunter hunt the units of no player that belong
to no building? A hunter's post at (85,150) beside a herd and a granary; the herd and the meat
read every 100 ticks. Writes DIR/hunt.json.

    python3 -m mech.map_hunt PID [UNTIL]
"""
import json, os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from bench import PRESET, SEED  # noqa: E402
from mech.lab import Lab  # noqa: E402
from mech.map_dump import DIR  # noqa: E402


def main(pid, until, granary):
    lab = Lab(pid)
    plan = ["at 1 speed 100000", f"at 1 norush {until + 1000}", "at 1 families off", "at 10 build 78 85 150", f"at 15 build 80 {granary[0]} {granary[1]}"]
    plan += [f"at {t} snapshot nature workers" for t in range(100, until + 1, 100)] + [f"at {until + 1} speed 20"]
    for c in ("quit", "lobby", f"setup raw {PRESET['raw']}", "setup map Marshy Mayhem", f"seed {SEED}", "plan clear", *plan):
        lab.a(c)
    lab.a("restart nowait")
    while lab.a("plan")["pending"]:
        time.sleep(0.1)
    res = lab.a("results 0 100000")["results"]
    rows = []
    for r in res:
        if r["cmd"].startswith("snapshot") and r["ok"] and "nature" in r["reply"]:
            rep = r["reply"]
            rows.append({"tick": r["tick"], "wild": rep["nature"]["animals"],
                         "near": [a for a in rep["nature"]["animal_list"] if abs(a[2] - 86) < 40 and abs(a[3] - 151) < 40],
                         "hunter": [w for w in rep["workers"] if w[12] == 7], "meat": rep["state"]["stock"]["meat"]})
    json.dump({"rows": rows, "failed": [r for r in res if not r["ok"]][:5]}, open(os.path.join(DIR, "hunt.json"), "w"))
    return rows, [r for r in res if not r["ok"]][:5]


if __name__ == "__main__":
    rows, failed = main(int(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 8000, (50, 230))
    print(failed)
    for r in rows[::5]:
        print(r["tick"], r["wild"], r["meat"], r["near"][:3], [h[1:12] for h in r["hunter"]])
