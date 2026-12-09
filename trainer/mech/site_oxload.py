"""Where does the ox keep how much it has loaded?  Quarry (171,331) + 1 tether (180,335), seed 1181.

The ox fetches the quarry's blocks one at a time from the quarry pile (kind-21 record) next to its
tether: each fetch the pile's +0x198 drops by 1 and the ox's unit field +0x2C8 goes 1 -> 129 -> 1.
After 8 fetches it walks to the stockpile and 12 stone arrive. Neither the ox's unit record nor the
tether's or quarry's building record holds a count of the fetches (site_watch.py). This script runs
a memory value search over the game's static data during one loading round: after fetch k it keeps
the addresses that hold k (scan "n"), 1.5k ("s"), 8-k ("d"), as i16 and u8, and prints what is left.

    python3 -m mech.site_oxload PID

Result (window 600): one address survived the "n" search, 0x1A4DEB8 = tether record (id 21) + 0x144;
watched live afterwards it went 0,1,...,8 with the fetches and back to 0 when the ox left, every round.
The "s" (1.5k) and "d" (8-k) searches died out.
"""
import struct
import sys
import time
from mech.site_lib import setup, read_batch, B_BASE, B_STRIDE, U_BASE, U_STRIDE
from shcbot import man

PILE, OX = 20, 11

if __name__ == "__main__":
    pid = int(sys.argv[1])
    lab, bs = setup(pid, ["build 56 171 331", "build 55 180 335"], 4100, slow_at=4120, slow=20)
    print("start tick", lab.a("state")["tick"])
    hyp = {"n": lambda k: k, "s": lambda k: (3 * k) // 2 if k % 2 == 0 else None, "d": lambda k: 8 - k}
    started = set()
    k, prev = None, None   # k: fetches since the ox last left for the stockpile (None: not seen leave yet)
    log = []
    while k is None or k < 8:
        t0, t1, b, u = read_batch(pid, [PILE], [OX])
        flag = struct.unpack_from("<h", u[OX], 0x2C8)[0]
        pile = struct.unpack_from("<h", b[PILE], 0x198)[0]
        dest_y = struct.unpack_from("<h", u[OX], 0x38A)[0]
        if k is None:
            if dest_y == 327:  # the ox has left for the stockpile: count from its next fetch
                k = 0
                print("ox left at", t1, flush=True)
            continue
        if prev == 129 and flag == 1:          # the ox is back at its tether with one more block
            k += 1
            row = [t1, k, pile, round(time.time() % 1000, 1)]
            for name, f in hyp.items():
                v = f(k)
                if v is None:
                    continue
                for ty in ("i16", "u8"):
                    key = f"{name}{ty}"
                    if key not in started and k >= 2:
                        r = lab.raw(f"scan {key} {ty} {v} static")
                        if r.get("ok"):
                            started.add(key)
                        row.append((key, "scan", r.get("count", r.get("error"))))
                    elif key in started:
                        r = lab.raw(f"keep {key} {v}")
                        row.append((key, r.get("count")))
            print(row, flush=True)
            log.append(row)
        prev = flag
    # after the unload: what are the survivors now?
    while True:
        t = lab.a("state")["tick"]
        if t > log[-1][0] + 900:
            break
        time.sleep(0.5)
    for key in sorted(started):
        r = lab.raw(f"list {key}")
        print(key, r.get("count"), str(r)[:1500])
    lab.a("speed 50")
