"""Differing byte runs between two data-section dumps.   python3 mech/det_diff.py A B [MAXRUNS]"""
import sys
BASE = 5816320
a, b = open(sys.argv[1], 'rb').read(), open(sys.argv[2], 'rb').read()
mx = int(sys.argv[3]) if len(sys.argv) > 3 else 200
# compare in 4 KB blocks first (fast), then bytes inside differing blocks
runs = []
B = 4096
for o in range(0, len(a), B):
    if a[o:o+B] == b[o:o+B]:
        continue
    i = o
    end = min(o + B, len(a))
    while i < end:
        if a[i] != b[i]:
            j = i
            while j < end and (a[j] != b[j] or (j + 8 < end and a[j:j+8] != b[j:j+8])):
                j += 1
            if runs and runs[-1][0] + runs[-1][1] + 16 >= i:
                s = runs[-1][0]; runs[-1] = (s, j - s)
            else:
                runs.append((i, j - i))
            i = j
        else:
            i += 1
print('runs', len(runs), 'bytes', sum(n for _, n in runs))
for o, n in runs[:mx]:
    print(hex(BASE + o), n, a[o:o+min(n,24)].hex(), b[o:o+min(n,24)].hex())
