"""Find random plans that grow real towns (for the determinism tests): play random genomes once
and print final/peak people.   python3 mech/det_grow.py PID N OUT.json"""
import sys, json, random
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, mutate as M
from shctrain.space import Space
pid, n, out = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
sp = Space(); w = E.Window(pid); found = []
for s in range(100, 100 + n):
    g = M.random_genome(random.Random(s), sp, steps=random.Random(s).choice((60, 100, 150)))
    r = w.play(g)
    peak = max(c['people'] for c in r.checks.values())
    found.append({'seed': s, 'gold': r.gold, 'people': r.people, 'peak': peak, 'buildings': len(r.buildings), 'genome': g})
    print(s, r.gold, r.people, 'peak', peak, 'buildings', len(r.buildings), flush=True)
    json.dump(found, open(out, 'w'))
