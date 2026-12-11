"""Bribes (tax 0, 1, 2): real popularity effect and gold cost, with and without gold in the treasury.
Keep-only town (people <= 10), no granary (food -8). Tax set at tick T_TAX. Variants:
  start    lab start: starting gold only, tax set at tick 2 (the earlier lab's setting)
  late     tax set at tick 1000 (starting gold has arrived by then)
  rich     pending gold 20000 at tick 2, tax at tick 2
  broke    starting gold set to 0 (pending gold 0), tax at tick 2
Real popularity (block+0x990) is read right after tick 3250 and the gold changes are listed.
Run: python3 mech/fear_tax0.py; writes mech/data/fear_tax0.json."""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.fear_lib import *  # noqa

VARIANTS = {"start": ([], 2), "late": ([], 1000), "rich": ([(2, "pending 1 gold 20000")], 2),
            "broke": ([(1, "pending 1 gold 0")], 2)}

if __name__ == "__main__":
    lab = Lab(PID)
    out = {}
    for v, (extra, ttax) in VARIANTS.items():
        for level in (0, 1, 2, 3):
            st = extra + [(ttax, f"tax {level}")]
            run = rgame(lab, st, until=3250, every=50)
            P = lab.a(f"peek i32 {TICK} {POP}")["values"]
            pred = 10000
            for s in run.snaps:
                if s["tick"] % 200 == 0 and s["popularity"]["people"] > 0:
                    pred = max(0, min(10000, pred + 25 * s["popularity"]["total"]))
            gold = [(t, g, d) for t, g, d in run.changes("gold") if t > 700]
            taxf = sorted({(s["popularity"]["tax"]) for s in run.snaps if s["tick"] > ttax + 50})
            out[f"{v}_{level}"] = dict(popularity=P[1], tick=P[0], predicted_from_scribe=pred, scribe_tax=taxf,
                                       gold_changes=gold[:6], gold_end=run.snaps[-1]["state"]["gold"],
                                       gold_shown_end=run.snaps[-1]["state"].get("gold_shown"),
                                       people=run.snaps[-1]["state"]["people"])
            print(v, level, out[f"{v}_{level}"], flush=True)
    json.dump(out, open(os.path.join(HERE, "data", "fear_tax0.json"), "w"), indent=1)
