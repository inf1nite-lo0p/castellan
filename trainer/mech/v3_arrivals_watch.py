"""Poll player 1's arrival counter, popularity, housing and people as fast as the agent answers.

    python3 -m mech.v3_arrivals_watch PID SECONDS OUT.jsonl

Each line: [tick, P(+0x990), C(+0x99C), +0x998, +0x994, housing(+0x9A4), people(+0x9A8), tick again]
(a read is atomic only when both ticks agree).
"""
import json
import sys
import time

from shcbot import man

B = 0xD60000 + 0x39F4
ADDRS = [0xD81614, B + 0x990, B + 0x99C, B + 0x998, B + 0x994, B + 0x9A4, B + 0x9A8, 0xD81614]
CMD = "peek i32 " + " ".join(f"0x{a:X}" for a in ADDRS)


def watch(pid, seconds, out, until_tick=None):
    t0 = time.time()
    last = None
    with open(out, "w") as f:
        while time.time() - t0 < seconds:
            r = man.call(f"agent {pid} {CMD}", 20)
            if not r.get("ok"):
                time.sleep(0.05)
                continue
            v = r["values"]
            if v != last:
                f.write(json.dumps(v) + "\n")
                last = v
            if until_tick and v[0] >= until_tick:
                break


if __name__ == "__main__":
    watch(int(sys.argv[1]), float(sys.argv[2]), sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else None)
