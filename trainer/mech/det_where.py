"""Where did the stamps go: aligned dwords holding values in [LO, HI] in a data-section dump.
    python3 mech/det_where.py DUMP LO HI"""
import sys
from array import array
BASE = 5816320      # .data start (agent `info`)
d = open(sys.argv[1], 'rb').read()
lo, hi = int(sys.argv[2]), int(sys.argv[3])
for off in (0, 2):
    a = array('i'); a.frombytes(d[off:off + (len(d) - off) // 4 * 4])
    for k, v in enumerate(a):
        if lo <= v <= hi:
            print(hex(BASE + off + 4 * k), v)
