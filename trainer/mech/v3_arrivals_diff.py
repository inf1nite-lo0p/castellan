"""Diff player 1's block between reads: dwords that move each tick (candidate arrival counter).

    python3 -m mech.v3_arrivals_diff PID [N]
"""
import struct
import sys
import time

from shcbot import man

BLOCK = 0x39F4


def read(pid, addr, n):
    r = man.call(f"agent {pid} read 0x{addr:X} {n}", 20)
    return bytes.fromhex(r["hex"])


def tick(pid):
    return man.call(f"agent {pid} state", 20)["tick"]


def snap(pid, player=1):
    t0 = tick(pid)
    b = read(pid, 0xD60000 + player * BLOCK, BLOCK)
    t1 = tick(pid)
    return t0, t1, b


def main():
    pid = int(sys.argv[1])
    n = int(sys.argv[2]) if len(sys.argv) > 2 else 6
    snaps = []
    for _ in range(n):
        snaps.append(snap(pid))
        time.sleep(0.7)
    for off in range(0, BLOCK - 3, 4):
        vals = [struct.unpack_from("<i", s[2], off)[0] for s in snaps]
        if len(set(vals)) > 1:
            print(f"+0x{off:04X}", [(s[0], s[1], v) for s, v in zip(snaps, vals)])


if __name__ == "__main__":
    main()
