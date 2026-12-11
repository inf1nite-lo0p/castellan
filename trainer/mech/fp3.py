import sys, json, random
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from shctrain import evaluator as E, genome as G, mutate as M
from shctrain.space import Space
sp=Space(); g=M.random_genome(random.Random(1),sp)
for pid in (9264,23844):
    w=E.Window(pid)
    for i in range(4):
        r=w.play(g)
        print(pid,i,[(t[0],t[1][:22],t[2]) for t in r.trace][:6], 'prints@200',r.prints[0][2][:6],r.prints[0][3][:6], '@400', r.prints[1][2][:6], flush=True)
