"""Play the trivial plan N times, dumping the data section at given ticks; find where every stamp
of the start went.   python3 mech/det_dump.py PID N TICK...   (dumps: %TEMP%/shcdet/g{i}_t{T}.bin)"""
import sys, random, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G, mutate as M
from shctrain.space import Space
from mech.det_lib import inject
pid, n, ticks = int(sys.argv[1]), int(sys.argv[2]), [int(t) for t in sys.argv[3:]]
inject(pid, 'v1')
g = M.random_genome(random.Random(1), Space())
w = E.Window(pid)
orig = G.commands
out = []
for i in range(n):
    G.commands = lambda g_, i=i: orig(g_) + [f"at {t} dumpat p{pid}g{i}_t{t}" for t in ticks]
    r = w.play(g)
    tr = w.a('det')['trace']
    out.append({'i': i, 'gold': r.gold, 'people': r.people, 'v': r.prints[0][2][:6], 'trace': tr[:200]})
    print(i, r.gold, r.people, 'variant', r.prints[0][2][:6], 'c@5', tr[5], 'c@40', tr[40], flush=True)
G.commands = orig
json.dump(out, open(f'/tmp/claude-1000/s/882669978045/scratchpad/det_dump_{pid}.json', 'w'))
