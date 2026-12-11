"""Validate the workshop product reading (+0x2A4 i16: the product ordered; +0x2A2 i16: the product
of the job under way) against what the game then makes, in one slow game:

- F1 fletcher, P1 poleturner, B1 blacksmith built at 400 (+ armory, marketplace, iron bought).
- 600: planned `make 50 18` (the bridge's own path: hands.rs) -> F1 should read 18.
- 600: raw command 33 on P1 -> pikes (20).
- 700: F2 fletcher and P2 poleturner built AFTER the orders: F2 is re-told by hands.rs (every 10
  ticks), P2 is not (a raw command reaches one building only) -> per building or per kind.
- B1: when it is mid-job on swords (busy byte +0xB2 = 1), raw command 33 -> maces (21).
Every poll reads +0xB2, +0x2A2, +0x2A4 of each workshop and the armory's weapons, so each item
the armory gains is matched to the workshop's reading at the time.

    python3 -m mech.v9_product_check [UNTIL]
"""
import json
import sys
import time
from mech.v9_product_lib import lab, run_to, own, go, tick, BUILDINGS, STRIDE

OUT = "/tmp/claude-1000/s/882669978045/scratchpad/v9_product_check.json"
WEAPONS = ["bows", "crossbows", "spears", "pikes", "maces", "swords"]
GOOD_ID = {"bows": 17, "crossbows": 18, "spears": 19, "pikes": 20, "maces": 21, "swords": 22}


def fields(ids):
    cmds = []
    for i in ids:
        r = BUILDINGS + i * STRIDE
        cmds.append(f"{r + 0xB2:#x}")
    a = lab.a("peek u8 " + " ".join(cmds))["values"]
    b = lab.a("peek i16 " + " ".join(f"{BUILDINGS + i * STRIDE + 0x2A2:#x} {BUILDINGS + i * STRIDE + 0x2A4:#x}" for i in ids))["values"]
    return {i: (a[k], b[2 * k], b[2 * k + 1]) for k, i in enumerate(ids)}


def stamp(i):
    return lab.a(f"peek i32 {BUILDINGS + i * STRIDE + 0xEC:#x}")["values"][0]


def main(until=12000):
    steps = [(300, "build 77 212 334"), (302, "build 81 212 316"), (310, "market buy iron 5"),
             (400, "build 50 216 322"), (402, "build 82 230 300"), (404, "build 83 250 280"),
             (600, "make 50 18"),
             (700, "build 50 200 360"), (702, "build 82 240 290"),
             (2000, "market buy iron 5"), (2000, "market buy wood 5")]
    lab.game(steps, until=until + 100, speed=40, wait=False)
    run_to(500)
    ws = {}
    for b in own():
        if b["kind"] in (12, 13, 14):
            ws[b["id"]] = b["kind"]
    print("at 500", ws, fields(list(ws)))
    P1 = next(i for i, k in ws.items() if k == 14)
    B1 = next(i for i, k in ws.items() if k == 13)
    run_to(600)
    lab.a(f"commandas 1 33 {P1} 20 {stamp(P1)}")
    log, switched_b1 = [], None
    go(40)
    while True:
        t = tick()
        if t > until:
            break
        for b in own():
            if b["kind"] in (12, 13, 14) and b["id"] not in ws:
                ws[b["id"]] = b["kind"]
                print("new", b["id"], b["kind"], "at", t)
        f = fields(list(ws))
        stock = lab.a("state")["stock"]
        log.append({"tick": t, "f": {str(i): v for i, v in f.items()}, "arms": {w: stock[w] for w in WEAPONS}})
        if switched_b1 is None and f[B1][0] == 1 and t > 1000:
            lab.a(f"commandas 1 33 {B1} 21 {stamp(B1)}")
            switched_b1 = t
            print("B1 switched mid-job at", t, f[B1])
        time.sleep(0.05)
    json.dump({"ws": ws, "log": log, "switched_b1": switched_b1}, open(OUT, "w"))
    # Report: changes of 2A2/2A4 per building and the armory gains.
    prev = None
    for e in log:
        if prev:
            ch = [(i, prev["f"][i], v) for i, v in e["f"].items() if i in prev["f"] and prev["f"][i][1:] != v[1:]]
            gains = {w: e["arms"][w] - prev["arms"][w] for w in WEAPONS if e["arms"][w] != prev["arms"][w]}
            if ch or gains:
                print(e["tick"], ch, gains)
        prev = e
    print("final", log[-1])


if __name__ == "__main__":
    main(*(int(a) for a in sys.argv[1:]))
