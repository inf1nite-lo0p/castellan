"""The plan's result lines with the economy build: refusal reasons (a placement refusal, a building
that cannot be paid for before the queue's patience runs out, a delete of nothing, a missed timed
step), waits on the new economy numbers with first / min / max, a rule, and the timeline.

    python3 mech/econ_plan.py PID OUT.json
"""
import json
import sys

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.econ_lib import game  # noqa: E402

QUEUE = [
    (0, "patience 300"),
    (0, "build 80 194 346"),                 # granary
    (0, "build 80 194 346"),                 # the same spot again: placement refused
    (0, "build 97 230 280"),                 # cathedral, 1000 gold
    (0, "build 97 250 280"),                 # another
    (0, "build 96 230 300"),                 # church, 500 gold
    (0, "build 97 250 300"),                 # a third cathedral: about 500 gold short -> refused after the patience
    (1, "wait food_months 30"),
    (1, "wait eaten_month 2"),
    (1, "build 54 212 300"),
    (1, "wait tax_last 1"),
    (1, "wait idle_longest 1500"),
    (1, "build 51 266 266"),
    (1, "wait popularity_change 1 below"),
    (2, "wait tick 900"),
    (2, "tax 6"),
    (2, "wait tax_last 1"),
    (2, "commandat 3 1 1 29 0 50 0"),        # delete a building that is not there
]
RULES = ["rule #0 every 400 times 2 when idle_longest 2000 do build 54 217 300"]

if __name__ == "__main__":
    pid, out = int(sys.argv[1]), sys.argv[2]
    q = [(l, c) for l, c in QUEUE if c != "patience 300"]
    steps = []
    res = game(pid, steps, until=6000, queue=q, rules=["queue patience 300"] + RULES,
               snaps={6000: "economy campfire timeline events"})
    json.dump(res.results, open(out, "w"))
    for r in res.steps():
        print(r["tick"], r["cmd"], r["ok"], r.get("reply") if r["ok"] else (r.get("error"), r.get("why")))
    print(json.dumps(res.snap(6000)["timeline"]))
