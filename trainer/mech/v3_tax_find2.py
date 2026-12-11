"""Step 3 taxes: read player 1's block at ticks around the quarter ticks and the pay tick, and list
dwords that change on a quarter tick (t % 200 == 0) and not on the tick after.
    python3 -m mech.v3_tax_find2 PID"""
import sys, json, struct
from mech.v3_tax_hold import held_reads, readblock, call

def main():
    pid = int(sys.argv[1])
    steps = [(801, "tax 11")] + [(950 + i, f"build 54 {209 + 4 * i} 325") for i in range(3)]
    ticks = [1199, 1200, 1201, 1399, 1400, 1401, 1599, 1600, 1601]
    def rd(t):
        b = readblock(pid)
        st = call(pid, "state")
        return b.hex(), st["people"], st["gold"]
    out = held_reads(pid, steps, ticks, rd, fast_until=500)
    json.dump(out, open("/tmp/claude-1000/s/882669978045/scratchpad/v3_find2.json", "w"))
    W = {t: struct.unpack(f"<{len(bytes.fromhex(v[0]))//4}i", bytes.fromhex(v[0])) for t, v in out.items() if v}
    for t, v in out.items():
        print(t, v and v[1:])
    n = len(W[1199])
    for i in range(n):
        seq = [W[t][i] for t in ticks]
        ch_q = seq[0] != seq[1] or seq[3] != seq[4]
        ch_after = seq[1] != seq[2] or seq[4] != seq[5] or seq[7] != seq[8]
        if ch_q and not ch_after:
            print(hex(i * 4), seq)

if __name__ == "__main__":
    main()
