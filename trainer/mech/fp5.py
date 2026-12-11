import sys, json, random, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G, mutate as M
from shctrain.space import Space
sp=Space(); g=M.random_genome(random.Random(1),sp); w=E.Window(9264)
U,ST=0x177F5A8,0x490
def once():
    w.prepare(); w.a(f"seed {w.seed}"); w.a("plan clear")
    cmds=["at 1 speed 100000"]+[f"at 1 {r}" for r in E.RULES]+G.commands(g)+["at 45 snapshot buildings","at 46 speed 20"]
    w.many(cmds); w.a("restart nowait")
    while w.a("state")["tick"]<46: time.sleep(0.05)
    n=600; ids=range(1,n)
    stamp=w.a("peek i32 "+" ".join(str(U+i*ST+0x358) for i in ids),timeout=60)["values"]
    kind=w.a("peek i16 "+" ".join(str(U+i*ST+0x34E) for i in ids),timeout=60)["values"]
    state=w.a("peek i16 "+" ".join(str(U+i*ST+0x34C) for i in ids),timeout=60)["values"]
    own=w.a("peek i16 "+" ".join(str(U+i*ST+0x340) for i in ids),timeout=60)["values"]
    res=w.a("results 0 100000")["results"]
    b=[r["reply"]["buildings"] for r in res if r["cmd"].startswith("snapshot")][0]
    bst=[x[5] for x in b if x[0]>=19]
    units=[(i,k,s,o,st) for i,k,s,o,st in zip(ids,kind,state,own,stamp) if st>298200]
    w.a("speed 20")
    return bst,units
seen={}
for i in range(8):
    bst,units=once(); print(i,bst,len(units),flush=True); seen.setdefault(tuple(bst),units)
vs=list(seen.values())
print('units created after game start (id, kind, state, owner, stamp):')
for v in vs: print(sorted(v,key=lambda u:u[4]))
