"""Look for a per-building production counter in recorded site_watch runs: every 16- and 32-bit field of
each watched building record (whole 0x32C bytes) and worker unit record (whole 0x490 bytes) that never
goes down over the run and goes up between 2 and 60 times (a timer goes up at every sample). Prints each
candidate with its steps, next to the stockpile deliveries of the run.

    python3 -m mech.site_counters site_q1 site_mw site_wc site_q0long
"""
import os
import pickle
import struct
import sys
from mech.site_lib import SCRATCH

if __name__ == "__main__":
    for name in sys.argv[1:]:
        d = pickle.load(open(os.path.join(SCRATCH, name + ".pkl"), "rb"))
        s = d["samples"]
        print("==", name, "samples", len(s), s[0][0], "..", s[-1][0])
        for which, idx in (("b", 1), ("u", 2)):
            for key in s[0][idx]:
                L = len(s[0][idx][key])
                for size, fmt in ((2, "<h"), (4, "<i")):
                    for o in range(0, L - size + 1, size):
                        col = [struct.unpack_from(fmt, x[idx][key], o)[0] for x in s]
                        ups = sum(1 for a, b in zip(col, col[1:]) if b > a)
                        downs = sum(1 for a, b in zip(col, col[1:]) if b < a)
                        if downs == 0 and 2 <= ups <= 60:
                            steps = [(x[0], b) for x, a, b in zip(s[1:], col, col[1:]) if b != a]
                            print(f"  {which}{key} +{o:#x} {size * 8}-bit from {col[0]}:", steps[:25])
