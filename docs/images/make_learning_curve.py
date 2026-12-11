"""Draw docs/images/econ8-learning-curve.svg from a run's rounds.jsonl (standard library only).

    python3 docs/images/make_learning_curve.py [RUN]        # RUN defaults to econ8

The data folder is SHC_DATA, or the one line of trainer/data.path.
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
run = sys.argv[1] if len(sys.argv) > 1 else "econ8"
data = os.environ.get("SHC_DATA") or open(os.path.join(HERE, "..", "..", "trainer", "data.path")).read().strip()
folder = os.path.join(data, "runs", "train", run)
rounds = [json.loads(line) for line in open(os.path.join(folder, "rounds.jsonl"))]
score = json.load(open(os.path.join(folder, "settings.json")))["score"]
human = score["you"]
pts = [(r["games"], r["mean"]) for r in rounds if r.get("mean") is not None]
best = max((r["best"] for r in rounds if r.get("best")), key=lambda b: b[0])
best_at = next(r["games"] for r in rounds if r.get("best") and r["best"][0] == best[0])

W, H, L, R, T, B = 960, 420, 56, 150, 64, 48
x_max = max(50_000, (pts[-1][0] // 10_000 + 1) * 10_000)
y_max = 120
x = lambda g: L + (W - L - R) * g / x_max
y = lambda s: H - B - (H - T - B) * s / y_max
INK, DIM, GRID, BLUE, SURFACE = "#191919", "#666666", "#e6e6e6", "#257de0", "#ffffff"

o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" font-family="Segoe UI, Helvetica, Arial, sans-serif" role="img" '
     f'aria-label="{run}: average score of each training round against games played, with the human game as a reference line">',
     f'<rect width="{W}" height="{H}" fill="{SURFACE}"/>',
     f'<text x="{L}" y="28" font-size="16" font-weight="600" fill="{INK}">Score per training round ({run})</text>',
     f'<text x="{L}" y="47" font-size="12.5" fill="{DIM}">Average wealth score of each round of games, against games played. One fresh network, no strategy given.</text>']
for s in range(0, y_max + 1, 20):
    o.append(f'<line x1="{L}" y1="{y(s):.1f}" x2="{W - R}" y2="{y(s):.1f}" stroke="{GRID}" stroke-width="1"/>')
    o.append(f'<text x="{L - 8}" y="{y(s) + 4:.1f}" font-size="12" fill="{DIM}" text-anchor="end">{s}</text>')
for g in range(0, x_max + 1, 10_000):
    o.append(f'<text x="{x(g):.1f}" y="{H - B + 20}" font-size="12" fill="{DIM}" text-anchor="middle">{g // 1000}k</text>')
o.append(f'<text x="{(L + W - R) / 2:.0f}" y="{H - 8}" font-size="12" fill="{DIM}" text-anchor="middle">games played</text>')
# The human game: a reference, not a series.
o.append(f'<line x1="{L}" y1="{y(human):.1f}" x2="{W - R}" y2="{y(human):.1f}" stroke="{DIM}" stroke-width="1.5" stroke-dasharray="6 4"/>')
o.append(f'<text x="{W - R + 8}" y="{y(human) + 4:.1f}" font-size="12.5" fill="{INK}">human game {human:g}</text>')
o.append(f'<polyline fill="none" stroke="{BLUE}" stroke-width="2" stroke-linejoin="round" points="' + " ".join(f"{x(g):.1f},{y(s):.1f}" for g, s in pts) + '"/>')
o.append(f'<circle cx="{x(pts[-1][0]):.1f}" cy="{y(pts[-1][1]):.1f}" r="4" fill="{BLUE}" stroke="{SURFACE}" stroke-width="2"/>')
o.append(f'<text x="{W - R + 8}" y="{y(pts[-1][1]) + 18:.1f}" font-size="12.5" fill="{INK}">round average {pts[-1][1]:.0f}</text>')
o.append(f'<circle cx="{x(best_at):.1f}" cy="{y(best[0]):.1f}" r="5" fill="{SURFACE}" stroke="{BLUE}" stroke-width="2"/>')
o.append(f'<text x="{x(best_at) - 10:.1f}" y="{y(best[0]) - 10:.1f}" font-size="12.5" fill="{INK}" text-anchor="end">best game {best[0]:.1f}</text>')
o.append("</svg>")
out = os.path.join(HERE, f"{run}-learning-curve.svg")
open(out, "w").write("\n".join(o) + "\n")
print(out, len(pts), "rounds", "best", best[0], "at", best_at, "last", pts[-1])
