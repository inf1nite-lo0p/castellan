"""Second product of the fletcher (crossbows, 18) and blacksmith (maces, 21) with command 33 sent at
tick 1200 (sent at 1102, right after building, it did not take: the workshop kept its default).
The stamp is read live (see trade_trace.switch_game)."""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.trade_common import *
from mech.trade_trace import trace, WATCH

if __name__ == "__main__":
    for n, T, good, at in [("crossbows", 50, 18, 1200), ("maces", 83, 21, 1200)]:
        run, bid, stamp, kind = trace(T, 216, 322, good, 16000, step=50, units=False, cmd_at=at)
        res = {"changes": {g: [c for c in run.changes(g) if c[0] > 1102] for g in WATCH}, "failed": run.failed}
        json.dump(res, open(f"{OUT}/ws_{n}.json", "w"))
        print(n, {g: v for g, v in res["changes"].items() if v}, flush=True)
