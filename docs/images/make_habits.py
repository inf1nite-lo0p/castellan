"""Draws docs/images/econ8-habits.svg: four habits through the run, one small chart each.

    python3 docs/images/make_habits.py RUN_DIR MAP_JSON

RUN_DIR: the run's folder (its games.jsonl). MAP_JSON: the agent's `map` reply saved as JSON (for
the trees). Standard library only. Practice games are left out.
"""
import json, statistics as S, sys, os

run, mapf = sys.argv[1], sys.argv[2]
trees = [(o[1], o[2]) for o in json.load(open(mapf))["objects"]]
near = lambda x, y: min(max(abs(x - a), abs(y - b)) for a, b in trees)
by = {}
for l in open(os.path.join(run, "games.jsonl")):
    r = json.loads(l)
    if r.get("learn_from") or r.get("branch") or "genome" not in r:
        continue
    T = r["genome"]["timed"]
    huts = [near(s[2], s[3]) for t, s in T if s[0] == "build" and s[1] == 51][:5]
    tax = [s[1] for t, s in T if s[0] == "tax"]
    by.setdefault(r["round"], []).append((
        sum(1 for t, s in T if s[0].startswith("delete")),
        100.0 * any(s[0] == "market" and s[1] == "buy" and s[2] == "wood" and t <= 3000 for t, s in T),
        S.mean(huts) if huts else None,
        100.0 * bool(tax and tax[-1] >= 9)))
rounds = sorted(by)
def series(i, f=S.mean):
    out = []
    for k in rounds:
        v = [g[i] for g in by[k] if g[i] is not None]
        out.append(f(v) if v else None)
    return out
panels = [("Deletions a game", "tears his own town down, then stops", series(0), ""),
          ("Buys wood in the first 75 seconds", "share of games", series(1), "%"),
          ("First huts to the nearest tree", "tiles, median of a round", series(2, S.median), ""),
          ("Ends the game on top taxes", "share of games", series(3), "%")]

W, H, PW, PH = 960, 470, 380, 130
INK, MUTED, GRID, BLUE = "#191919", "#666666", "#e6e8ec", "#257de0"
o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" font-family="-apple-system,Segoe UI,Helvetica,Arial,sans-serif">',
     f'<rect width="{W}" height="{H}" fill="#ffffff"/>',
     f'<text x="24" y="30" font-size="16" font-weight="600" fill="{INK}">Four habits through the run (econ8)</text>',
     f'<text x="24" y="50" font-size="12.5" fill="{MUTED}">Each point is one training round of 128 games. Nothing here was taught or rewarded directly.</text>']
xmax = rounds[-1]
for n, (title, sub, ys, unit) in enumerate(panels):
    x0, y0 = 70 + (n % 2) * 470, 100 + (n // 2) * 195
    top = max(v for v in ys if v is not None)
    top = 100 if unit == "%" else (10 * (int(top) // 10 + 1))
    o.append(f'<text x="{x0}" y="{y0 - 22}" font-size="13.5" font-weight="600" fill="{INK}">{title}</text>')
    o.append(f'<text x="{x0}" y="{y0 - 7}" font-size="11.5" fill="{MUTED}">{sub}</text>')
    for f in (0, 0.5, 1):
        y = y0 + PH - f * PH
        o.append(f'<line x1="{x0}" y1="{y:.1f}" x2="{x0 + PW}" y2="{y:.1f}" stroke="{GRID}" stroke-width="1"/>')
        o.append(f'<text x="{x0 - 8}" y="{y + 4:.1f}" font-size="11" fill="{MUTED}" text-anchor="end">{top * f:g}{unit}</text>')
    for t in (0, 100, 200, 300):
        x = x0 + PW * t / xmax
        o.append(f'<text x="{x:.1f}" y="{y0 + PH + 16}" font-size="11" fill="{MUTED}" text-anchor="middle">{t}</text>')
    pts = " ".join(f"{x0 + PW * k / xmax:.1f},{y0 + PH - PH * v / top:.1f}" for k, v in zip(rounds, ys) if v is not None)
    o.append(f'<polyline points="{pts}" fill="none" stroke="{BLUE}" stroke-width="2" stroke-linejoin="round"/>')
    last = [v for v in ys if v is not None][-8:]
    o.append(f'<text x="{x0 + PW + 6}" y="{y0 + PH - PH * S.mean(last) / top + 4:.1f}" font-size="11.5" fill="{INK}">{S.mean(last):.0f}{unit}</text>')
o.append(f'<text x="{W / 2}" y="{H - 8}" font-size="11.5" fill="{MUTED}" text-anchor="middle">training round</text>')
o.append("</svg>")
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "econ8-habits.svg")
open(out, "w").write("\n".join(o))
print(out, [(p[0], round(p[2][0], 1), round(S.mean([v for v in p[2] if v is not None][-8:]), 1)) for p in panels])
