"""Find the workshop's product in its building record: build a fletcher, poleturner and
blacksmith, read each record, order the other product (`make`), read again, diff.

    python3 -m mech.v9_product_find
"""
import json
import time
from mech.v9_product_lib import lab, run_to, rec, own, diff, hold, tick

OUT = "/tmp/claude-1000/s/882669978045/scratchpad/v9_product_find.json"


def main():
    steps = [(400, "build 81 212 316"), (402, "build 50 216 322"), (404, "build 82 230 300"), (406, "build 83 250 280")]
    lab.game(steps, until=30000, speed=40, wait=False)
    run_to(500)
    ws = {b["kind"]: b["id"] for b in own() if b["kind"] in (12, 13, 14)}
    print("workshops", ws)
    before = {k: rec(i) for k, i in ws.items()}
    # Two reads at different ticks to know what changes by itself.
    run_to(520)
    mid = {k: rec(i) for k, i in ws.items()}
    for k in ws:
        print("kind", k, "self-changes 500->520", diff(before[k], mid[k])[:40])
    # order the second product
    for kind, good in ((12, 18), (14, 20), (13, 21)):
        stamp = int.from_bytes(mid[kind][0xEC:0xF0], "little", signed=True)
        print(lab.a(f"commandas 1 33 {ws[kind]} {good} {stamp}"))
    run_to(540)
    after = {k: rec(i) for k, i in ws.items()}
    for k in ws:
        selfch = {d[0] for d in diff(before[k], mid[k])}
        print("kind", k, "changed by make", [d for d in diff(mid[k], after[k]) if d[0] not in selfch])
    json.dump({str(k): [before[k].hex(), mid[k].hex(), after[k].hex()] for k in ws}, open(OUT, "w"))


if __name__ == "__main__":
    main()
