"""Bytes that separate two groups of dumps: equal within each group, different between them.
    python3 mech/det_sep.py TAG "A1 A2 .." "B1 B2 .."   (dump names without .bin)"""
import sys
BASE = 5816320
D = str(__import__("shcbot.local", fromlist=["x"]).win_temp() / "shcdet") + "/"
A = [open(D + n + '.bin', 'rb').read() for n in sys.argv[1].split()]
B = [open(D + n + '.bin', 'rb').read() for n in sys.argv[2].split()]
L = len(A[0]); BL = 4096
hits = []
for o in range(0, L, BL):
    a0, b0 = A[0][o:o+BL], B[0][o:o+BL]
    if a0 == b0:
        continue
    blocksA = [x[o:o+BL] for x in A]; blocksB = [x[o:o+BL] for x in B]
    for k in range(len(a0)):
        va = {x[k] for x in blocksA}; vb = {x[k] for x in blocksB}
        if len(va) == 1 and len(vb) == 1 and va != vb:
            hits.append((o + k, a0[k], b0[k]))
print('separating bytes', len(hits))
runs = []
for off, x, y in hits:
    if runs and off - runs[-1][-1][0] <= 8:
        runs[-1].append((off, x, y))
    else:
        runs.append([(off, x, y)])
for r in runs[:300]:
    print(hex(BASE + r[0][0]), len(r), ' '.join(f'{x:02x}/{y:02x}' for _, x, y in r[:12]))
