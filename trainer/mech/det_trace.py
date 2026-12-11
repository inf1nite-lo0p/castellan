"""Play the trivial plan N times in one window; per game the creation counter (stamp) around every
tick of the start (agent `det`), printed where games differ.   python3 mech/det_trace.py PID N"""
import sys, random, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, mutate as M
from shctrain.space import Space
from mech.det_lib import inject
pid, n = int(sys.argv[1]), int(sys.argv[2])
inject(pid, 'v1')
g = M.random_genome(random.Random(1), Space())
w = E.Window(pid)
games = []
for i in range(n):
    r = w.play(g)
    tr = w.a('det')['trace']
    games.append((r, tr))
    print(i, 'gold', r.gold, 'people', r.people, 'print@200', r.prints[0][2][:6], 'hooks', len(tr), 'first', tr[:3], flush=True)
json.dump([[r.prints, tr] for r, tr in games], open(f'/tmp/claude-1000/s/882669978045/scratchpad/det_trace_{pid}.json', 'w'))
ref = games[0][1]
for i, (r, tr) in enumerate(games[1:], 1):
    for a, b in zip(ref, tr):
        if a != b:
            print('game', i, 'first differing hook row', a, b); break
