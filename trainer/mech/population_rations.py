"""Food popularity factor: rations 0..4 x number of food kinds in the granary (bread; +apples;
+cheese; +meat given with `pending`). Also no granary / empty granary.
Run: python3 mech/population_rations.py"""
import sys, json
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import *  # noqa

if __name__ == "__main__":
    lab = Lab(PID)
    res = {}
    kinds = [[], ["apples"], ["apples", "cheese"], ["apples", "cheese", "meat"]]
    for extra in kinds:
        for r in range(5):
            st = [(300, "build 80 194 346"), (310, f"rations {r}")] + [(301, f"pending 1 {g} 50") for g in extra]
            run = lab.game(st, until=1200, every=200)
            s = run.at(1200)
            stock = {k: s["state"]["stock"][k] for k in ("bread", "apples", "cheese", "meat")}
            res[f"{len(extra) + 1}kinds_r{r}"] = (s["popularity"]["food"], s["popularity"]["total"], stock)
            print(len(extra) + 1, "kinds, rations", r, "food factor", s["popularity"]["food"], stock, run.failed, flush=True)
    json.dump(res, open("/tmp/claude-1000/s/882669978045/scratchpad/rations.json", "w"))
