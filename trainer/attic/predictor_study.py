"""Offline: how well can a game's final score be predicted from its plan alone?
Trained on earlier games, tested on later ones (as a pre-screen would be used). No games are played."""
import json, math, sys
import numpy as np
from sklearn.ensemble import HistGradientBoostingRegressor
from scipy.stats import spearmanr
TYPES=[54,51,52,55,56,90,70,71,72,73,74,75,76,77,78,80,81,92,95,96,97,50,82,83,84,85,93,65]
def val(g,p): return 100*math.sqrt(max(g,0)/13017*min(p,300)/300)
def feats(g):
    steps=[(li,i,s) for li,lane in enumerate(g['lanes']) for i,s in enumerate(lane)]
    timed=g.get('timed',[])
    f=[len(g['lanes']), len(steps), len(timed)]
    builds=[(li,i,s) for li,i,s in steps if s[0]=='build']
    for t in TYPES:
        mine=[(li,i) for li,i,s in builds if s[1]==t]
        f += [len(mine), min((i for _,i in mine), default=99)]
    f.append(sum(1 for _,_,s in builds if s[1] not in TYPES))
    for k in ('tax','rations','market','sleep','wait','delete','choose'):
        f.append(sum(1 for _,_,s in steps if s[0]==k)+sum(1 for _,s in timed if s[0]==k))
    tax=[s[1] for _,_,s in steps if s[0]=='tax']+[s[1] for _,s in timed if s[0]=='tax']
    f += [np.mean(tax) if tax else -1, max(tax) if tax else -1]
    sells=sum(s[3] for _,_,s in steps if s[0]=='market' and s[1]=='sell')+sum(s[3] for _,s in timed if s[0]=='market' and s[1]=='sell')
    buys=sum(s[3] for _,_,s in steps if s[0]=='market' and s[1]=='buy')+sum(s[3] for _,s in timed if s[0]=='market' and s[1]=='buy')
    f += [sells, buys]
    # where things are: mean position of houses and of woodcutters
    for t in (54,51):
        xy=[(s[2],s[3]) for _,_,s in builds if s[1]==t]
        f += [np.mean([p[0] for p in xy]) if xy else -1, np.mean([p[1] for p in xy]) if xy else -1]
    return f
X=[];y=[];par=[];ids=[]
score={}
for l in open('runs/train/econ2/games.jsonl'):
    e=json.loads(l); g,p=e['score'][-2:]; s=val(g,p); score[e['id']]=s
    X.append(feats(e['genome'])); y.append(s); par.append(score.get(e.get('parent'),-1)); ids.append(e['id'])
X=np.array(X,float); y=np.array(y); par=np.array(par)
n=len(y); cut=int(n*0.8)
print(n,'games; train on the first',cut,'test on the last',n-cut)
def report(name,pred,yt):
    r=spearmanr(pred,yt).correlation
    k=len(yt); top=np.argsort(-yt)[:k//10]; chosen=set(np.argsort(-pred)[:k//5])
    hit=sum(1 for i in top if i in chosen)/len(top)
    chosen2=set(np.argsort(-pred)[:k//2]); hit2=sum(1 for i in top if i in chosen2)/len(top)
    print(f"{name}: rank correlation {r:.3f}; playing only the top 20% by this would keep {hit:.0%} of the real top 10%; the top 50% would keep {hit2:.0%}")
m=HistGradientBoostingRegressor(max_iter=300,learning_rate=0.06).fit(X[:cut],y[:cut])
report('plan features only', m.predict(X[cut:]), y[cut:])
Xp=np.column_stack([X,par]); m2=HistGradientBoostingRegressor(max_iter=300,learning_rate=0.06).fit(Xp[:cut],y[:cut])
report('plan features + parent score', m2.predict(Xp[cut:]), y[cut:])
report('parent score alone', par[cut:], y[cut:])
# the harder question: does it tell which children beat their parent?
has=par[cut:]>=0; gain=(y[cut:]-par[cut:])[has]; pg=(m2.predict(Xp[cut:])-par[cut:])[has]
r=spearmanr(pg,gain).correlation; k=len(gain); better=gain>0
chosen=np.argsort(-pg)[:k//5]
print(f"predicting the gain over the parent: rank correlation {r:.3f}; {better.mean():.1%} of all children beat their parent, {better[chosen].mean():.1%} of the model's top 20%")
