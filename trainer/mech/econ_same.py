"""Does the economy build play a plan exactly as the build before it, and as fast?

Loads DLL into window PID, plays each genome N times with the trainer's evaluator (a wash first),
and writes per play: gold, people, trace, checkpoints, fingerprints, seconds.

    python3 mech/econ_same.py PID 'C:\\...\\x.dll' TAG OUT.json N genome.json [genome.json ...]
"""
import json
import sys
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.econ_lib import load  # noqa: E402
from shctrain import evaluator as E  # noqa: E402

if __name__ == "__main__":
    pid, dll, tag, out, n = int(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4], int(sys.argv[5])
    load(pid, dll, tag)
    w = E.Window(pid)
    rows = []
    for path in sys.argv[6:]:
        g = json.load(open(path))["genome"]
        for i in range(n):
            t0 = time.time()
            r = w.play(g)
            rows.append(dict(genome=path, i=i, gold=r.gold, people=r.people, trace=r.trace, checks=r.checks,
                             prints=r.prints, secs=r.secs, wall=time.time() - t0))
            print(path, i, r.gold, r.people, r.secs, flush=True)
    json.dump(rows, open(out, "w"))
