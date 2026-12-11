import sys, json, random
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G, mutate as M
from shctrain.space import Space
sp=Space(); w=E.Window(9264)
g=M.random_genome(random.Random(1),sp)
orig=G.commands
G.commands=lambda g_: orig(g_)+["at 200 snapshot units buildings","at 2 snapshot units buildings"]
import shctrain.evaluator as EV
snaps=[]
real=EV.Result.__init__
def init(self, genome, results, *a, **k):
    snaps.append({r["tick"]: r["reply"] for r in results if r["cmd"].startswith("snapshot units")})
    real(self, genome, results, *a, **k)
EV.Result.__init__=init
rs=[w.play(g) for _ in range(4)]
for i in range(1,4):
    print('play',i,'vs 0:',E.differs(rs[0],rs[i]))
    for t in (2,200):
        a,b=snaps[0].get(t),snaps[i].get(t)
        if not a or not b: print('  no snap',t); continue
        for key in ('units','buildings'):
            A,B=a[key],b[key]; d=[(x,y) for x,y in zip(A,B) if x!=y]
            print(f'  tick {t} {key}: {len(A)} vs {len(B)} rows, {len(d)} differ', d[:3])
