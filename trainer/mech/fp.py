import sys, json, random, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G, mutate as M
from shctrain.space import Space
sp=Space(); ws=[E.Window(9264),E.Window(23844)]
import pickle
def plays(g, n=3):
    out=[]
    for w in ws:
        for i in range(n):
            t=time.time(); r=w.play(g); out.append((w.pid,r,round(time.time()-t,1)))
    return out
for seed in (1,2):
    g=M.random_genome(random.Random(seed),sp)
    rs=plays(g); ref=rs[0][1]
    print('plan',seed,'size',G.size(g),'rows',len(ref.prints),'secs',[s for _,_,s in rs])
    for pid,r,_ in rs: print('  ',pid,r.gold,r.people,'vs first:',E.differs(ref,r))
    raws=[[row[4] for row in r.prints if row[4]!='0'][:3] for _,r,_ in rs]; print('   raw',raws[0],raws[1],raws[3])
