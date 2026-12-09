"""Are the units of no player (owner 0, kind 51 on Aw-Lub) the animals a hunter hunts?
A hunter's post (type 78) beside them at (190,45); the units of owner 0 and the hunter are read
every 40 ticks (`units 0` through snapshots of `nature`, and `workers`).

    python3 -m mech.map_animals PID [UNTIL]
"""
import json, os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.map_dump import DIR  # noqa: E402


def main(pid, until):
    lab = Lab(pid)
    plan = [(10, "build 78 190 45")] + [(t, "snapshot workers nature") for t in range(200, until + 1, 40)]
    run = lab.game(plan, until=until)
    lab.a("speed 20")
    rows = []
    for r in run.results:
        if r["cmd"].startswith("snapshot") and r["ok"]:
            rep = r["reply"]
            if "nature" not in rep:
                continue
            hunters = [w for w in rep.get("workers", []) if w[12] == 7]
            rows.append({"tick": r["tick"], "animals": rep["nature"]["animal_list"], "hunter": hunters,
                         "food": rep["state"].get("stock", {})})
    json.dump({"rows": rows, "failed": run.failed}, open(os.path.join(DIR, "animals.json"), "w"))
    return rows, run.failed


if __name__ == "__main__":
    rows, failed = main(int(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 16000)
    print(failed[:2])
    last = None
    for r in rows:
        key = (len(r["animals"]), tuple(tuple(h[1:12]) for h in r["hunter"])[:1])
        if r["tick"] % 400 == 0:
            print(r["tick"], len(r["animals"]), r["animals"][:3], [h[:12] for h in r["hunter"]], r["food"].get("meat"))
