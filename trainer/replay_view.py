#!/usr/bin/env python3
"""Build a self-contained HTML replay viewer for a game recorded with record.py.

    python3 replay_view.py runs/human-1.jsonl runs/human-1-shots [out.html] [norush minutes, default 10]

Writes runs/human-1-replay.html by default (next to the .jsonl). The page embeds all data as JSON,
draws its own SVG charts and loads screenshots by relative path, so it works opened straight from
disk with no server and no internet.

Game boundaries:
  * record.py opens its output in append mode, so one file can hold several recording sessions.
    A session boundary is where "t" goes backwards (t restarts at 0).
  * Inside a session, a game is a run of states with ok and year > 0. A new game starts when the
    state goes from not-playing (menu, year 0) to playing, or when (year, month) goes backwards.
  * The main game is the one holding a "norush start" event; failing that, the longest.
  * Screenshot names are seconds into the *last* session (earlier sessions' shots get overwritten),
    so screenshots are only attached to games of the last session.
"""
import json, os, re, sys

GOODS = {2: "wood", 3: "hops", 4: "stone", 6: "iron", 7: "pitch", 9: "wheat", 10: "bread", 11: "cheese",
         12: "meat", 13: "apples", 14: "ale", 15: "gold", 16: "flour", 17: "bows", 18: "crossbows",
         19: "spears", 20: "pikes", 21: "maces", 22: "swords", 23: "leather armour", 24: "metal armour"}
BUILD = {54: "hovel", 51: "woodcutter", 52: "stockpile", 77: "marketplace", 80: "granary", 92: "inn",
         75: "bakery", 76: "brewery", 70: "wheat farm", 71: "hops farm", 72: "apple orchard", 73: "dairy",
         74: "mill", 56: "quarry", 90: "iron mine", 81: "armory", 50: "fletcher", 330: "well",
         175: "maypole", 176: "gallows", 95: "chapel", 96: "church", 97: "cathedral"}
BUILD.update({k: "garden" for k in range(160, 172)})
DECODED = {28, 29, 33, 34, 35, 37, 38, 43}


def describe(cid, p):
    """Human-readable text for a command; undecoded ids stay 'command N [params]'."""
    if cid == 28:
        name = BUILD.get(p[2], f"type {p[2]}")
        return f"build {name} at {p[0]},{p[1]}"
    if cid == 29:
        return f"delete building #{p[0]}"
    if cid == 33:
        return f"production choice: record {p[0]} = {p[1]}"
    if cid == 34:
        return f"tax set to {p[0]}"
    if cid == 35:
        return f"rations set to {p[0]}"
    if cid == 37:
        return f"gate {' '.join(map(str, p[:2]))}"
    if cid == 38:
        verb = {0: "buy", 1: "sell"}.get(p[0], f"market op {p[0]}")
        return f"{verb} {GOODS.get(p[1], f'good {p[1]}')}"
    if cid == 43:
        return f"sleep (ZZZ) building kind {p[0]}"
    return f"command {cid} [{', '.join(map(str, p))}]"


def load_sessions(path):
    sessions, prev = [[]], None
    with open(path) as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            r = json.loads(line)
            if prev is not None and r["t"] < prev:
                sessions.append([])
            prev = r["t"]
            sessions[-1].append(r)
    return sessions


def find_games(sessions):
    games = []
    for si, recs in enumerate(sessions):
        cur, last_ym = None, None
        for r in recs:
            st = r.get("state")
            if st is None:
                continue
            playing = bool(st.get("ok")) and st.get("year", 0) > 0
            ym = (st.get("year", 0), st.get("month", 0))
            if playing and (cur is None or (last_ym and ym < last_ym)):
                cur = {"session": si, "start": r["t"], "end": r["t"]}
                games.append(cur)
            elif not playing:
                cur = None
            if cur is not None:
                cur["end"] = r["t"]
            last_ym = ym if playing else None
    for g in games:
        g["norush"] = any(r.get("event") == "norush start" and abs(r["t"] - g["start"]) < 2
                          for r in sessions[g["session"]])
    return games


def build_game(g, sessions, shots, last_session):
    recs, t0 = sessions[g["session"]], g["start"]
    states, cmds, nbuild = [], [], []
    for r in recs:
        if not (g["start"] - 0.01 <= r["t"] <= g["end"] + 1.0):
            continue
        gt = round(r["t"] - t0, 2)
        if "state" in r:
            s = r["state"]
            if not (s.get("ok") and s.get("year", 0) > 0):
                continue
            states.append([gt, s["year"], s["month"], s.get("gold", 0), s.get("gold_shown", 0),
                           s.get("people", 0), s.get("popularity", 0), s.get("tax", 0),
                           s.get("rations", 0), s.get("housing", 0), s.get("stock", {})])
        elif "commands" in r:
            for c in r["commands"]:
                p = (list(c.get("params", [])) + [0] * 6)[:6]
                cmds.append([gt, c["id"], describe(c["id"], p), p, c.get("seq")])
        elif "buildings" in r and r["buildings"] is not None:
            nbuild.append([gt, r["buildings"]])
    # drop single-sample bad reads: people briefly reads 0 or far too low between two normal samples
    def glitch(i):
        if not 0 < i < len(states) - 1:
            return False
        a, b, c = states[i - 1][5], states[i][5], states[i + 1][5]
        return b < 0.8 * min(a, c) and abs(a - c) <= max(3, 0.05 * a)
    states = [s for i, s in enumerate(states) if not glitch(i)]
    # player's own building count: owner == state "player" (first state of the game)
    first = next(r["state"] for r in recs if "state" in r and r["t"] >= g["start"])
    me = first.get("player", 1)
    bcount = [[gt, sum(1 for b in bl if b.get("owner") == me)] for gt, bl in nbuild]
    sh = []
    if g["session"] == last_session:
        for name, st, blank in shots:
            gt = st - t0
            if -2 <= gt <= g["end"] - t0 + 16:
                sh.append([round(gt, 2), name, int(blank)])
    return {"session": g["session"], "startT": t0, "duration": round(g["end"] - t0, 2),
            "norush": g["norush"], "states": states, "commands": cmds, "shots": sh,
            "buildings": bcount}


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    jsonl, shots_dir = sys.argv[1], sys.argv[2]
    out = sys.argv[3] if len(sys.argv) > 3 else re.sub(r"\.jsonl$", "", jsonl) + "-replay.html"
    norush_min = float(sys.argv[4]) if len(sys.argv) > 4 else 10
    sessions = load_sessions(jsonl)
    games = find_games(sessions)
    if not games:
        sys.exit("no game found (no state with year > 0)")
    rel = os.path.relpath(shots_dir, os.path.dirname(os.path.abspath(out)) or ".").replace(os.sep, "/")
    shots = []
    if os.path.isdir(shots_dir):
        for fn in sorted(os.listdir(shots_dir)):
            m = re.fullmatch(r"(\d+)\.png", fn)
            if m:
                # tiny files are blank frames (game window minimised / hidden): flag them
                blank = os.path.getsize(os.path.join(shots_dir, fn)) < 20000
                shots.append((f"{rel}/{fn}", int(m.group(1)), blank))
    built = [build_game(g, sessions, shots, len(sessions) - 1) for g in games]
    main_i = next((i for i, g in enumerate(games) if g["norush"]), None)
    if main_i is None:
        main_i = max(range(len(built)), key=lambda i: built[i]["duration"])
    for i, b in enumerate(built):
        s0, s1 = b["states"][0], b["states"][-1]
        b["label"] = (f"Game {i + 1}: session {b['session'] + 1}, {MONTHS[s0[2]]} {s0[1]} to "
                      f"{MONTHS[s1[2]]} {s1[1]}, {fmt(b['duration'])}" + (" (benchmark)" if i == main_i else ""))
    data = {"title": os.path.basename(jsonl), "games": built, "main": main_i, "norush": norush_min * 60,
            "decoded": sorted(DECODED)}
    blob = json.dumps(data, separators=(",", ":")).replace("</", "<\\/")
    html = TEMPLATE.replace("__TITLE__", os.path.basename(jsonl)).replace("__DATA__", blob)
    with open(out, "w", encoding="utf-8") as f:
        f.write(html)
    print(f"wrote {out}")
    print(f"sessions: {len(sessions)}; games: {len(games)}")
    for i, (g, b) in enumerate(zip(games, built)):
        print(f"  {'*' if i == main_i else ' '} {b['label']}  (session t {g['start']}..{g['end']}, "
              f"{len(b['states'])} states, {len(b['commands'])} commands, {len(b['shots'])} shots)")
    b = built[main_i]
    at = [s for s in b["states"] if s[0] <= norush_min * 60]
    if at:
        s = at[-1]
        print(f"  at {fmt(norush_min * 60)}: {MONTHS[s[2]]} {s[1]}, gold {s[3]} (shown {s[4]}), people {s[5]}, "
              f"popularity {s[6]}, tax {s[7]}, rations {s[8]}")


MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]


def fmt(sec):
    sec = int(sec)
    return f"{sec // 60:02d}:{sec % 60:02d}"


TEMPLATE = r"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Replay: __TITLE__</title>
<style>
:root{--bg:#121417;--panel:#1b1e23;--line:#2a2f37;--fg:#e4e6ea;--dim:#8b929c;--acc:#e0b354;
  --gold:#e0b354;--people:#6cb6ff;--pop:#7fd18b;--mark:#ff7a6b}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.4 system-ui,"Segoe UI",sans-serif}
header{display:flex;gap:16px;align-items:center;padding:10px 16px;border-bottom:1px solid var(--line);flex-wrap:wrap}
header h1{font-size:16px;margin:0;font-weight:600}
header .sub{color:var(--dim);font-size:13px}
select,button{background:var(--panel);color:var(--fg);border:1px solid var(--line);border-radius:6px;padding:4px 9px;font:inherit;cursor:pointer}
button:hover{border-color:var(--dim)}
button.on{background:var(--acc);color:#1a1a1a;border-color:var(--acc)}
main{display:grid;grid-template-columns:minmax(0,1fr) 380px;gap:12px;padding:12px 16px;height:calc(100vh - 54px)}
#left{display:flex;flex-direction:column;gap:10px;min-height:0}
#shotwrap{flex:1;min-height:0;background:#000;border-radius:8px;position:relative;display:flex;align-items:center;justify-content:center;overflow:hidden}
#shot{max-width:100%;max-height:100%;object-fit:contain}
#shotlabel{position:absolute;left:8px;top:8px;background:rgba(0,0,0,.65);padding:2px 8px;border-radius:4px;font-size:12px;color:var(--dim)}
#noshot{color:var(--dim)}
#controls{display:flex;gap:8px;align-items:center;flex-wrap:wrap}
#clock{font:600 20px/1 ui-monospace,Consolas,monospace;min-width:90px}
#gamedate{color:var(--dim);min-width:80px}
#timeline{position:relative;height:30px}
#timeline input{width:100%;margin:0;position:absolute;top:8px;left:0;accent-color:var(--acc)}
.tlmark{position:absolute;top:0;height:30px;border-left:2px dashed var(--mark);pointer-events:none}
.tlmark span{position:absolute;top:-2px;left:4px;font-size:11px;color:var(--mark);white-space:nowrap}
.tlband{position:absolute;top:13px;height:6px;background:rgba(224,179,84,.18);pointer-events:none;border-radius:3px}
#charts{display:grid;grid-template-columns:repeat(3,1fr);gap:10px;height:150px}
.chart{background:var(--panel);border-radius:8px;padding:6px 8px;position:relative;cursor:crosshair;min-width:0}
.chart .hd{display:flex;justify-content:space-between;font-size:12px;color:var(--dim)}
.chart .hd b{color:var(--fg);font-weight:600}
.chart svg{width:100%;height:118px;display:block}
#right{display:flex;flex-direction:column;gap:10px;min-height:0}
.box{background:var(--panel);border-radius:8px;padding:10px 12px}
.box h2{font-size:12px;text-transform:uppercase;letter-spacing:.06em;color:var(--dim);margin:0 0 8px;font-weight:600}
#stats{display:grid;grid-template-columns:repeat(3,1fr);gap:8px 10px}
.stat .k{font-size:11px;color:var(--dim)}.stat .v{font:600 18px/1.2 ui-monospace,Consolas,monospace}
#goods{display:grid;grid-template-columns:repeat(4,1fr);gap:2px 10px;margin-top:10px;font-size:12px}
#goods div{display:flex;justify-content:space-between;color:var(--dim)}#goods b{color:var(--fg);font-weight:500;font-family:ui-monospace,Consolas,monospace}
#goods .zero b{color:#555b64}
#logbox{flex:1;min-height:0;display:flex;flex-direction:column}
#logbox .bar{display:flex;justify-content:space-between;align-items:center;margin-bottom:6px}
#logbox label{font-size:12px;color:var(--dim);cursor:pointer}
#log{overflow-y:auto;flex:1;font:12.5px/1.35 ui-monospace,Consolas,monospace}
#log div{padding:2px 6px;border-radius:4px;cursor:pointer;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
#log div:hover{background:#252a31}
#log div.future{opacity:.45}
#log div.cur{background:#3a3220;color:#fff;opacity:1}
#log div.raw{color:var(--dim)}
#log .t{color:var(--dim);margin-right:8px}
#log .n{color:var(--acc)}
#log .k-build{color:#9fc6ff}#log .k-market{color:#e6c67a}#log .k-delete{color:#ff9b8f}#log .k-policy{color:#9be3a6}
.at10{color:var(--mark);font-size:13px}
kbd{background:#2a2f37;border-radius:3px;padding:0 4px;font-size:11px}
</style>
</head>
<body>
<header>
  <h1>Stronghold Crusader replay</h1>
  <span class="sub" id="sub"></span>
  <select id="gamesel"></select>
  <span class="at10" id="at10"></span>
  <span class="sub" style="margin-left:auto"><kbd>Space</kbd> play/pause &nbsp;<kbd>&larr;</kbd><kbd>&rarr;</kbd> 1 s &nbsp;<kbd>Shift</kbd>+arrows 15 s</span>
</header>
<main>
  <section id="left">
    <div id="shotwrap"><img id="shot" alt=""><span id="shotlabel"></span><span id="noshot" hidden>no screenshot</span></div>
    <div id="controls">
      <button id="prevcmd" title="previous command">&#x23EE;</button>
      <button id="back" title="back 15 s">-15s</button>
      <button id="back1" title="back 1 s">-1s</button>
      <button id="play" style="min-width:70px">&#x25B6; Play</button>
      <button id="fwd1" title="forward 1 s">+1s</button>
      <button id="fwd" title="forward 15 s">+15s</button>
      <button id="nextcmd" title="next command">&#x23ED;</button>
      <span style="width:8px"></span>
      <span class="sub">speed</span>
      <span id="speeds"></span>
      <span style="flex:1"></span>
      <span id="gamedate"></span>
      <span id="clock">00:00</span>
    </div>
    <div id="timeline"><input type="range" id="scrub" min="0" max="1" step="0.1" value="0"></div>
    <div id="charts"></div>
  </section>
  <section id="right">
    <div class="box"><h2>Town at this moment</h2><div id="stats"></div><div id="goods"></div></div>
    <div class="box" id="logbox">
      <div class="bar"><h2 style="margin:0">Commands</h2>
        <label><input type="checkbox" id="showraw" checked> show undecoded ids</label></div>
      <div id="log"></div>
    </div>
  </section>
</main>
<script>
const DATA = __DATA__;
const MONTHS=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];
const $=id=>document.getElementById(id);
const fmt=s=>{const neg=s<0;s=Math.abs(Math.floor(s+1e-6));return (neg?"-":"")+String(Math.floor(s/60)).padStart(2,"0")+":"+String(s%60).padStart(2,"0")};
const num=n=>n.toLocaleString("en-US");
let G, cur=0, playing=false, speed=1, lastFrame=0, rows=[], curRow=-1;

// binary search: last index with arr[i][0] <= t
function idxAt(arr,t){let lo=0,hi=arr.length-1,r=-1;while(lo<=hi){const m=(lo+hi)>>1;if(arr[m][0]<=t+1e-6){r=m;lo=m+1}else hi=m-1}return r}
function stateAt(t){const i=idxAt(G.states,t);return G.states[Math.max(0,i)]}

function kindOf(id){return id===28?"build":id===38?"market":id===29?"delete":[33,34,35,37,43].includes(id)?"policy":"raw"}

function buildRows(){
  const showRaw=$("showraw").checked; rows=[];
  for(const c of G.commands){
    const raw=!DATA.decoded.includes(c[1]);
    if(raw&&!showRaw) continue;
    const last=rows[rows.length-1];
    if(last&&last.text===c[2]){last.n++;last.tEnd=c[0];continue}
    rows.push({t:c[0],tEnd:c[0],text:c[2],n:1,kind:kindOf(c[1]),raw});
  }
  const log=$("log"); log.innerHTML="";
  rows.forEach((r,i)=>{
    const d=document.createElement("div");
    d.className="k-"+r.kind+(r.raw?" raw":"");
    d.innerHTML=`<span class="t">${fmt(r.t)}</span>${r.text.replace(/</g,"&lt;")}${r.n>1?` <span class="n">×${r.n}</span>`:""}`;
    d.title=r.n>1?`${fmt(r.t)} to ${fmt(r.tEnd)}`:fmt(r.t);
    d.onclick=()=>seek(r.t);
    r.el=d; log.appendChild(d);
  });
  curRow=-2; render();
}

const SERIES=[["gold","Gold",3,"--gold"],["people","People",5,"--people"],["pop","Popularity",6,"--pop"]];
const W=400,H=118,PL=40,PR=6,PT=6,PB=14;
function niceMax(v){if(v<=0)return 1;const p=Math.pow(10,Math.floor(Math.log10(v)));for(const m of [1,1.2,1.5,2,2.5,3,4,5,6,8,10])if(m*p>=v)return m*p;return v}
function buildCharts(){
  const box=$("charts"); box.innerHTML="";
  const T=G.duration, X=t=>PL+(W-PL-PR)*t/T;
  for(const [key,label,col,color] of SERIES){
    const vals=G.states.map(s=>s[col]); const max=niceMax(Math.max(...vals));
    const Y=v=>PT+(H-PT-PB)*(1-v/max);
    let d="";
    G.states.forEach((s,i)=>{const x=X(s[0]).toFixed(1),y=Y(s[col]).toFixed(1);d+=(i?"L":"M")+x+" "+y});
    const ten=DATA.norush<=T?`<line x1="${X(DATA.norush)}" x2="${X(DATA.norush)}" y1="${PT}" y2="${H-PB}" stroke="var(--mark)" stroke-dasharray="3 3"/>`:"";
    let grid="";
    for(const f of [0,.5,1]){const y=Y(max*f);grid+=`<line x1="${PL}" x2="${W-PR}" y1="${y}" y2="${y}" stroke="#2a2f37"/><text x="${PL-4}" y="${y+3}" fill="#8b929c" font-size="10" text-anchor="end">${num(Math.round(max*f))}</text>`}
    let xt=""; for(let m=0;m*60<=T;m+=(T>1500?10:5)){xt+=`<text x="${X(m*60)}" y="${H-2}" fill="#8b929c" font-size="10" text-anchor="middle">${m}m</text>`}
    const div=document.createElement("div"); div.className="chart";
    div.innerHTML=`<div class="hd"><span>${label}</span><b id="cv-${key}"></b></div>
      <svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">${grid}${xt}${ten}
      <path d="${d}" fill="none" stroke="var(${color})" stroke-width="1.6" vector-effect="non-scaling-stroke"/>
      <line id="cur-${key}" y1="${PT}" y2="${H-PB}" stroke="#fff" stroke-width="1" vector-effect="non-scaling-stroke"/>
      <circle id="dot-${key}" r="3" fill="var(${color})"/></svg>`;
    const svg=div.querySelector("svg");
    svg.addEventListener("click",e=>{const r=svg.getBoundingClientRect();const x=(e.clientX-r.left)/r.width*W;seek((x-PL)/(W-PL-PR)*T)});
    box.appendChild(div);
    div._Y=Y;div._key=key;div._col=col;
  }
  box._X=X;
}

function buildTimeline(){
  const tl=$("timeline"); tl.querySelectorAll(".tlmark,.tlband").forEach(e=>e.remove());
  const s=$("scrub"); s.max=G.duration;
  const T=G.duration;
  if(DATA.norush<=T){
    const pct=DATA.norush/T*100;
    const band=document.createElement("div");band.className="tlband";band.style.left="0";band.style.width=pct+"%";tl.appendChild(band);
    const m=document.createElement("div");m.className="tlmark";m.style.left=`calc(${pct}% - 1px)`;
    m.innerHTML=`<span>${fmt(DATA.norush)} no-rush end</span>`;tl.appendChild(m);
  }
}

function render(){
  const s=stateAt(cur);
  $("clock").textContent=fmt(cur);
  $("gamedate").textContent=`${MONTHS[s[2]]} ${s[1]}`;
  $("scrub").value=cur;
  // screenshot nearest current time
  const sh=G.shots;
  if(sh.length){
    let i=idxAt(sh,cur); if(i<0)i=0; if(i+1<sh.length&&Math.abs(sh[i+1][0]-cur)<Math.abs(sh[i][0]-cur))i++;
    let note="";
    if(sh[i][2]){ // blank frame: show the nearest real one instead and say so
      let best=-1; for(let j=0;j<sh.length;j++) if(!sh[j][2]&&(best<0||Math.abs(sh[j][0]-cur)<Math.abs(sh[best][0]-cur))) best=j;
      if(best>=0){note=` \u2014 game window was hidden at ${fmt(sh[i][0])}`; i=best}
    }
    const img=$("shot"); if(img.dataset.src!==sh[i][1]){img.dataset.src=sh[i][1];img.src=sh[i][1]}
    $("shotlabel").textContent=`screenshot at ${fmt(sh[i][0])} (${sh[i][1].split("/").pop()})${note}`;
    $("shotlabel").style.color=note?"var(--mark)":"";
    $("noshot").hidden=true; img.hidden=false;
  } else {$("shot").hidden=true;$("noshot").hidden=false;$("shotlabel").textContent=""}
  // stats
  const bi=idxAt(G.buildings,cur), nb=bi>=0?G.buildings[bi][1]:"-";
  const st=[["Gold",num(s[3])],["People",`${s[5]} / ${s[9]}`],["Popularity",s[6]],
            ["Tax",s[7]],["Rations",s[8]],["Buildings",nb],["Gold (UI)",num(s[4])],["Month",`${MONTHS[s[2]]} ${s[1]}`],["Time",fmt(cur)]];
  $("stats").innerHTML=st.map(([k,v])=>`<div class="stat"><div class="k">${k}</div><div class="v">${v}</div></div>`).join("");
  $("goods").innerHTML=Object.entries(s[10]).filter(([k])=>k!=="gold").map(([k,v])=>`<div class="${v?"":"zero"}">${k}<b>${num(v)}</b></div>`).join("");
  // charts
  const box=$("charts"),X=box._X;
  for(const div of box.children){
    const x=X(Math.min(cur,G.duration)),v=s[div._col];
    const l=div.querySelector(`#cur-${div._key}`);l.setAttribute("x1",x);l.setAttribute("x2",x);
    const c=div.querySelector(`#dot-${div._key}`);c.setAttribute("cx",x);c.setAttribute("cy",div._Y(v));
    div.querySelector(`#cv-${div._key}`).textContent=num(v);
  }
  // log
  let ri=-1; for(let i=0;i<rows.length;i++){if(rows[i].t<=cur+1e-6)ri=i;else break}
  if(ri!==curRow){
    rows.forEach((r,i)=>{r.el.classList.toggle("cur",i===ri);r.el.classList.toggle("future",i>ri)});
    if(ri>=0){const el=rows[ri].el,log=$("log");const top=el.offsetTop-log.offsetTop;
      if(top<log.scrollTop||top>log.scrollTop+log.clientHeight-30)log.scrollTop=top-log.clientHeight/2}
    else $("log").scrollTop=0;
    curRow=ri;
  }
}

function seek(t){cur=Math.max(0,Math.min(G.duration,t));render()}
function setPlaying(p){playing=p;$("play").innerHTML=p?"&#x23F8; Pause":"&#x25B6; Play";if(p){if(cur>=G.duration)cur=0;lastFrame=performance.now();requestAnimationFrame(tick)}}
function tick(now){if(!playing)return;const dt=(now-lastFrame)/1000;lastFrame=now;cur+=dt*speed;
  if(cur>=G.duration){cur=G.duration;render();setPlaying(false);return}render();requestAnimationFrame(tick)}
function jumpCmd(dir){
  if(!rows.length)return;
  if(dir>0){const r=rows.find(r=>r.t>cur+0.05);if(r)seek(r.t)}
  else{let r=null;for(const x of rows){if(x.t<cur-0.05)r=x;else break}seek(r?r.t:0)}
}

function loadGame(i){
  G=DATA.games[i]; cur=0; setPlaying(false);
  const s0=G.states[0],s1=G.states[G.states.length-1];
  $("sub").textContent=`${DATA.title}: ${MONTHS[s0[2]]} ${s0[1]} to ${MONTHS[s1[2]]} ${s1[1]}, ${fmt(G.duration)} of play, ${G.commands.length} commands`;
  const a=G.states[Math.max(0,idxAt(G.states,DATA.norush))];
  $("at10").textContent=G.duration>=DATA.norush?`at ${fmt(DATA.norush)}: gold ${num(a[3])}, people ${a[5]}, popularity ${a[6]}`:"";
  buildCharts(); buildTimeline(); buildRows(); render();
}

// wire up
DATA.games.forEach((g,i)=>{const o=document.createElement("option");o.value=i;o.textContent=g.label;$("gamesel").appendChild(o)});
$("gamesel").value=DATA.main; if(DATA.games.length<2)$("gamesel").hidden=true;
$("gamesel").onchange=e=>loadGame(+e.target.value);
for(const sp of [1,2,5,10]){const b=document.createElement("button");b.textContent=sp+"x";b.onclick=()=>{speed=sp;document.querySelectorAll("#speeds button").forEach(x=>x.classList.toggle("on",x===b))};if(sp===1)b.classList.add("on");$("speeds").appendChild(b)}
$("play").onclick=()=>setPlaying(!playing);
$("back").onclick=()=>seek(cur-15);$("fwd").onclick=()=>seek(cur+15);
$("back1").onclick=()=>seek(cur-1);$("fwd1").onclick=()=>seek(cur+1);
$("prevcmd").onclick=()=>jumpCmd(-1);$("nextcmd").onclick=()=>jumpCmd(1);
$("scrub").oninput=e=>seek(+e.target.value);
$("showraw").onchange=buildRows;
document.addEventListener("keydown",e=>{
  if(e.target.tagName==="SELECT")return;
  if(e.code==="Space"){e.preventDefault();setPlaying(!playing)}
  else if(e.key==="ArrowLeft"){e.preventDefault();seek(cur-(e.shiftKey?15:1))}
  else if(e.key==="ArrowRight"){e.preventDefault();seek(cur+(e.shiftKey?15:1))}
});
loadGame(DATA.main);
</script>
</body>
</html>
"""

if __name__ == "__main__":
    main()
