import sys, json, random
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G, mutate as M
import shctrain.evaluator as EV
from shctrain.space import Space
sp=Space(); g=M.random_genome(random.Random(1),sp)
orig=G.commands
G.commands=lambda g_: orig(g_)+[f"at {t} snapshot units buildings" for t in (10,30,100,200)]
snaps=[]; real=EV.Result.__init__
def init(self, genome, results, *a, **k):
    snaps.append({r["tick"]: r["reply"] for r in results if r["cmd"].startswith("snapshot units")}); real(self, genome, results, *a, **k)
EV.Result.__init__=init
w=E.Window(9264); seen={}
for i in range(8):
    r=w.play(g); v=r.prints[0][2][:6]; s=snaps[-1]
    print(i,'variant',v,'buildings at end',len(r.buildings),{t:(len(s[t]['buildings']),len(s[t]['units'])) for t in sorted(s)}, 'people@2400',r.checks[2400]['people'],flush=True)
    seen.setdefault(v,s)
if len(seen)==2:
    A,B=seen.values()
    for t in sorted(A):
        for key in ('buildings','units'):
            a={tuple(x) for x in A[t][key]}; b={tuple(x) for x in B[t][key]}
            if a!=b: print('tick',t,key,'only A',sorted(a-b)[:6],'only B',sorted(b-a)[:6])
