"""Like det_dump, plus a dump in the lobby right before `restart` (tag ..._lobby).
    python3 mech/det_dump2.py PID N TICK..."""
import sys, random, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G, mutate as M
from shctrain.space import Space
from mech.det_lib import inject
pid, n, ticks = int(sys.argv[1]), int(sys.argv[2]), [int(t) for t in sys.argv[3:]]
inject(pid, 'v1')
g = M.random_genome(random.Random(1), Space())
w = E.Window(pid)
orig, orig_a = G.commands, w.a
cur = {}
def a(cmd, timeout=180):
    if cmd.startswith('restart') and 'i' in cur:
        orig_a(f"dump p{pid}g{cur['i']}_lobby")
    return orig_a(cmd, timeout)
w.a = a
for i in range(n):
    G.commands = lambda g_, i=i: orig(g_) + [f"at {t} dumpat p{pid}g{i}_t{t}" for t in ticks]
    cur['i'] = i
    r = w.play(g)
    tr = w.a('det')['trace']
    print(i, r.gold, r.people, 'variant', r.prints[0][2][:6], 'c@5', tr[5], 'c@40', tr[40], flush=True)
