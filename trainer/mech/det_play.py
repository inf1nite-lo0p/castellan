"""Play test plans (mech/data/det_plans.json) repeatedly in one window and log each game.

    python3 mech/det_play.py PID DLLTAG REPEATS OUT PLAN [PLAN...]

Plans are played in a shuffled order (REPEATS times each). One JSON line per game in OUT: plan,
gold, people, the fingerprint rows (`prints`), and the agent's `det` record when the build has it
(trace of the first ticks, and the ticks where the ambient-effect list changed)."""
import json, random, sys, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E
from mech.det_lib import inject
from shctrain import genome as G
_cmds = G.commands
# A plan may be a replay's timed steps ("steps": [[tick, cmd]]): played as `at TICK CMD`.
G.commands = lambda g: [f"at {t} {c}" for t, c in g['steps']] if 'steps' in g else _cmds(g)

pid, tag, reps, out = int(sys.argv[1]), sys.argv[2], int(sys.argv[3]), sys.argv[4]
names = sys.argv[5:]
import os
plans = json.load(open(os.environ.get('DET_PLANS') or (__import__("shcbot.local", fromlist=["x"]).data() / "runs/research/mech-data/det_plans.json")))
if tag != '-':
    inject(pid, tag)
w = E.Window(pid)
# The trainer's evaluator keeps asking for new snapshot parts; the det build may not have them:
# keep only the parts a Result needs (prints at the end).
_many = w.many
def _keep(c):
    if ' snapshot ' not in c:
        return c
    t, rest = c.split(' snapshot ', 1)
    return t + ' snapshot ' + ' '.join(x for x in rest.split() if x in ('buildings', 'works', 'detail', 'prints'))
w.many = lambda cmds: _many([_keep(c) for c in cmds])
import os
if os.environ.get('STEADY'):
    print('steady', w.a('steady ' + os.environ['STEADY']), flush=True)
order = [n for n in names for _ in range(reps)]
random.Random(pid).shuffle(order)
with open(out, 'a') as f:
    for k, n in enumerate(order):
        t = time.time()
        try:
            r = w.play(plans[n]['genome'])
        except E.WindowError as e:
            print('ERROR', n, e, flush=True)
            if w.dead:
                break
            continue
        try:
            d = w.a('det')
        except E.WindowError:
            d = {}
        rec = {'pid': pid, 'plan': n, 'k': k, 'gold': r.gold, 'people': r.people, 'prints': r.prints,
               'trace': d.get('trace', [])[:120], 'events': d.get('events', []), 'secs': round(time.time() - t, 2), 'win': r.win}
        f.write(json.dumps(rec) + '\n'); f.flush()
        print(k, n, r.gold, r.people, 'p200', r.prints[0][2][:6] if r.prints else None, 'events', len(rec['events']), rec['secs'], flush=True)
