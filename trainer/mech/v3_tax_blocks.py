"""Step 3 taxes: dump player 1's whole block (0x39F4 bytes) at every tick seen while a game runs
slowly, then list the dwords that change only on quarter ticks (t % 200 == 0).
    python3 -m mech.v3_tax_blocks PID STEPS_JSON START END OUT"""
import sys, json, time, struct
from shcbot import man
from mech.lab import Lab

P1 = 0xD60000 + 0x39F4
N = 0x39F4


def fresh(pid, below):
    """Wait until the new game has started (its tick is below `below`)."""
    t0 = time.time()
    while time.time() - t0 < 60:
        if man.call(f"agent {pid} peek i32 0xD81614", 20)["values"][0] < below:
            return
        time.sleep(0.05)


def tick(pid):
    return man.call(f"agent {pid} peek i32 0xD81614", 20)["values"][0]


def main():
    pid = int(sys.argv[1])
    steps = [tuple(s) for s in json.loads(sys.argv[2])]
    start, end, path = int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
    Lab(pid).game(steps + [(max(2, start - 600), "speed 20")], until=end + 5, wait=False)
    fresh(pid, start)
    out = {}
    while True:
        a = tick(pid)
        r = (a + 30) % 200
        slow = r <= 34          # within 30 before to 4 after a quarter tick: about a tick a second
        man.call(f"agent {pid} poke i32 0xD19F08 {1 if slow else 20}", 20)
        if not slow:
            time.sleep(0.05)
            continue
        h = man.call(f"agent {pid} read {P1:#x} {N}", 20)["hex"]
        b = tick(pid)
        if a == b and a >= start:
            out.setdefault(a, h)
        if a >= end:
            break
    json.dump(out, open(path, "w"))
    W = {t: struct.unpack(f"<{N // 4}i", bytes.fromhex(h)[: N // 4 * 4]) for t, h in out.items()}
    ts = sorted(W)
    print(len(ts), "ticks", ts[:3], ts[-3:])
    for i in range(N // 4):
        seq = [W[t][i] for t in ts]
        ch = [ts[k + 1] for k in range(len(ts) - 1) if seq[k] != seq[k + 1]]
        # changed between consecutive reads whose interval contains a quarter tick only
        ok = ch and all(any(q % 200 == 0 for q in range(ts[ts.index(t) - 1] + 1, t + 1)) for t in ch)
        if ok:
            print(hex(i * 4), [(t, W[t][i]) for t in ch][:12])


if __name__ == "__main__":
    main()
