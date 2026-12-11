"""Does the tick of the effect-list rebuild change a game's result? Play plans with the rebuild
forced to start at different ticks (agent `steady on FIRST`; 0 = the fix, later = as the game does
when its minimap pass comes late, 30000 = never), twice each.   python3 mech/det_first.py PID OUT PLAN..."""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G
_cmds = G.commands
G.commands = lambda g: [f"at {t} {c}" for t, c in g['steps']] if 'steps' in g else _cmds(g)
pid, out, names = int(sys.argv[1]), sys.argv[2], sys.argv[3:]
plans = json.load(open(__import__("shcbot.local", fromlist=["x"]).data() / "runs/research/mech-data/det_plans.json"))
w = E.Window(pid)
with open(out, 'a') as f:
    for n in names:
        for first in (0, 200, 3000, 12000, 30000, 0, 200, 3000, 12000, 30000):
            w.a(f'steady on {first}')
            r = w.play(plans[n]['genome'])
            f.write(json.dumps({'plan': n, 'first': first, 'gold': r.gold, 'people': r.people, 'prints': r.prints}) + '\n'); f.flush()
            print(n, first, r.gold, r.people, r.prints[-1][1][:6], flush=True)
    w.a('steady on 0')
