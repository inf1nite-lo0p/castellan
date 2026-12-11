"""Play a plan N times dumping the data section at given ticks (tags r{i}_t{T}); for finding
what the raw fingerprint sees.   python3 mech/det_rawdump.py PID PLAN N TICK..."""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G
pid, plan, n, ticks = int(sys.argv[1]), sys.argv[2], int(sys.argv[3]), [int(t) for t in sys.argv[4:]]
g = json.load(open(__import__("shcbot.local", fromlist=["x"]).data() / "runs/research/mech-data/det_plans.json"))[plan]['genome']
w = E.Window(pid); orig = G.commands
_many = w.many
def _keep(c):
    if ' snapshot ' not in c:
        return c
    t, rest = c.split(' snapshot ', 1)
    return t + ' snapshot ' + ' '.join(x for x in rest.split() if x in ('buildings', 'works', 'detail', 'prints'))
w.many = lambda cmds: _many([_keep(c) for c in cmds])
G_orig = orig
orig = lambda g: [f"at {t} {c}" for t, c in g['steps']] if 'steps' in g else G_orig(g)
for i in range(n):
    G.commands = lambda g_, i=i: orig(g_) + [f"at {t} dumpat r{pid}_{i}_t{t}" for t in ticks]
    r = w.play(g)
    print(i, r.gold, r.people, [p[4] for p in r.prints if p[4] != '0'][:3], flush=True)
