"""Step 3 taxes: trace player 1's tax fields while a game runs slowly.
peek per poll (one call, read between ticks): tick, +0x2A88 accrued (tenths), +0x944 tax set,
+0x950 tax committed, +0x2AB8 popularity-report tax, gold (+0xE3C), people +0x2AB0, people +0x9A8.
trace(pid, steps, start, end, **game_kw) -> {tick: [values]}"""
import time, json, sys
from shcbot import man
from mech.lab import Lab

P1 = 0xD60000 + 0x39F4
NAMES = ["tick", "acc", "tax_set", "tax_comm", "tax_2ab8", "gold", "people", "people9a8"]
ADDRS = [0xD81614, P1 + 0x2A88, P1 + 0x944, P1 + 0x950, P1 + 0x2AB8, P1 + 0xE3C, P1 + 0x2AB0, P1 + 0x9A8]
PEEK = "peek i32 " + " ".join(f"{a:#x}" for a in ADDRS)


def peek(pid):
    return man.call(f"agent {pid} {PEEK}", 20)["values"]


def trace(pid, steps, start, end, slow=20, **kw):
    lab = Lab(pid)
    fast = max(2, start - 600)
    lab.game(steps + [(fast, f"speed {slow}")], until=end + 5, every=None, wait=False, **kw)
    out = {}
    t0 = time.time()
    while time.time() - t0 < 600:
        v = peek(pid)
        if v[0] >= start:
            out.setdefault(v[0], v)
        if v[0] >= end:
            break
    return out


if __name__ == "__main__":
    pid = int(sys.argv[1])
    steps = json.loads(sys.argv[2])
    out = trace(pid, [tuple(s) for s in steps], int(sys.argv[3]), int(sys.argv[4]))
    prev = None
    for t in sorted(out):
        v = out[t]
        if prev is None or v[1:] != prev[1:]:
            print(dict(zip(NAMES, v)))
        prev = v
