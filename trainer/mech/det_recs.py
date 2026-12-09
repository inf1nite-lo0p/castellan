"""Records of the 0xE8-stride table at 0xF0E518 created in a stamp range, from a dump.
    python3 mech/det_recs.py DUMP LO HI"""
import sys, struct
BASE = 5816320
T = 0xF0E518
d = open(sys.argv[1], 'rb').read()
lo, hi = int(sys.argv[2]), int(sys.argv[3])
rd = lambda a, f: struct.unpack_from(f, d, a - BASE)[0]
print('hdr', [rd(T + o, '<i') for o in (0, 4, 8, 12)])
for i in range(3000):
    r = T + i * 0xE8
    st = rd(r + 0x44, '<i')
    if lo <= st <= hi:
        h = [rd(r + o, '<h') for o in range(0x00, 0xE8, 2)]
        print(i, st, 'state', rd(r+0x3c,'<h'), 'k3e', rd(r+0x3e,'<h'), 'frame', rd(r+0x48,'<i'), 'xy', rd(r+0x4c,'<h'), rd(r+0x4e,'<h'), 't50', rd(r+0x50,'<h'), 'ba', rd(r+0xba,'<h'))
