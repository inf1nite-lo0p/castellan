"""Which record fields differ between two dumps, for the unit and building tables (by offset).
    python3 mech/det_fields.py DUMP_A DUMP_B"""
import sys, struct
from collections import Counter
BASE = 5816320
a, b = open(sys.argv[1], 'rb').read(), open(sys.argv[2], 'rb').read()
for name, tab, stride, n in (('units', 0x177F5A8, 0x490, 2500), ('buildings', 0x1A49AD8, 0x32C, 2000)):
    c = Counter(); ex = {}
    for i in range(n):
        o = tab + i * stride - BASE
        ra, rb = a[o:o + stride], b[o:o + stride]
        if ra == rb:
            continue
        for k in range(stride):
            if ra[k] != rb[k]:
                c[k] += 1
                ex.setdefault(k, (i, ra[k & ~3:(k & ~3) + 4].hex(), rb[k & ~3:(k & ~3) + 4].hex()))
    print(name, 'differing offsets:', [(hex(k), v, ex[k]) for k, v in sorted(c.items())][:40])
