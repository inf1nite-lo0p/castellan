"""Put an older run's training-chart file on today's ruler.

The charts' "kinds of town" and "games that found something" depend on how the archive tells
towns apart (search.cell_of). A run logged under an older key cannot be compared with a new one
on those two charts. This plays the run's log through today's archive again (each game's kind
worked out from its logged checkpoints) and writes its chart file (train-NAME.csv in the
manager's folder) with the kept and kinds columns as they would have been; scores, gold, people,
times and operators are untouched. The file as it was is kept in the run's folder.

It answers "how would today's archive have sorted these games", not "what would the search have
found with today's key": the old search chose its parents by its own key.

    python3 -m shctrain.fair econ2
"""
import json
import os
import shutil
import sys

from shcbot import man
from . import search as S


def main(name):
    run = os.path.join(S.RUNS, name)
    path = os.path.join(str(man.QUEUE), f"train-{name}.csv")
    times = {}
    if os.path.exists(path):
        keep = os.path.join(run, f"train-{name}.as-logged.csv")
        if not os.path.exists(keep):
            shutil.copy(path, keep)
        rows = open(keep).read().splitlines()
        head = rows[0].split(",")
        for r in rows[1:]:
            c = r.split(",")
            if len(c) > max(head.index("id"), head.index("time")):
                times[c[head.index("id")]] = c[head.index("time")]
    bad = set()
    if os.path.exists(os.path.join(run, "bad.json")):
        bad = set(json.load(open(os.path.join(run, "bad.json"))))
    archive, out, old = S.Archive(), ["id,time,score,gold,people,peak,got,cells,ops"], set()
    for e in S.log_lines(os.path.join(run, "games.jsonl")):
        old.add(tuple(e.get("cell") or ()))
        got = None if e["id"] in bad else archive.offer(S.Search._entry(e))
        s = e["score"][-2:]
        out.append(f"{e['id']},{times.get(str(e['id']), 0)},{S.value(*s)},{s[0]},{s[1]},{e['summary'].get('peak', s[1])},"
                   f"{ {'new': 2, 'better': 1}.get(got, 0)},{len(archive.cells)},{'|'.join(e['ops'])}")
    tmp = path + ".tmp"
    open(tmp, "w").write("\n".join(out) + "\n")
    os.replace(tmp, path)
    print(f"{name}: {len(out) - 1} games; kinds of town as logged {len(old)}, on today's key {len(archive.cells)}; wrote {path}")


if __name__ == "__main__":
    main(sys.argv[1])
