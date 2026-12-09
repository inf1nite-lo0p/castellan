"""units_count: count what each building delivered to the stores, from the unit records alone, and check
the counts against the stores.

    python3 -m mech.units_count REC.pkl [--step K] [--from TICK] [--to TICK]

REC.pkl is a recording by mech/units_record.py (unit table + building records, every 1-3 ticks).
--step K uses only every K-th sample (to find how often the fields must be read).

The rule (see atlas/mechanics/units.md). Unit record i lives at 0x177F5A8 + i*0x490; offsets below are
from there (fields above 0x490 run into the next stride: a record covers about +0x274..+0x703).

    +0x34C i16 state (2 alive)    +0x340 i16 owner    +0x34E i16 kind    +0x358 i32 stamp (same unit?)
    +0x384/+0x386 i16 x, y        +0x658 i16 workplace building id (0: none)
    +0x5F6 i16 target building id (where the unit is going / standing: its store when delivering)
    +0x648 i16 goods in hand      +0x580 i16 task step (numbering differs by unit kind)

Between two readings A and B of the same unit (same stamp, alive, owner P, workplace W > 0):
  * "at a store": in A or in B, the target building is a stockpile pile (kind 10), granary (19) or armoury
    (11), and the unit stands within 4 tiles (Chebyshev) of that building's x,y (+0x102/+0x104 of the
    building record; kind is +0xE6).
  * delivered: if at a store and goods-in-hand fell by d, W delivered d * MULT[kind] of GOOD[kind].
  * taken out: if at a store and goods-in-hand rose by d, W's worker took d of its INPUT[kind].
  * goods dropped on a stockpile pile that holds another good, or that is full, are lost. A pile's
    building record holds its good at +0x1A0, the amount at +0x198 and its capacity at +0x19C: the
    count is capped by the room the pile had in reading A.
  * miller (kind 15) is special: he carries his flour without it showing in +0x648. Each time his task
    step leaves 8 while he is at a store, his mill delivered 1 flour.
  * ox (kind 8): +0x648 is 1 while the ox carries a load; a load is 12 stone (MULT).
"""
import collections
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.units_record import load  # noqa: E402

US, BS = 0x490, 0x32C
STORES = {10, 19, 11}
# unit kind -> good it brings to the store (as `state` names goods)
GOOD = {3: "wood", 8: "stone", 32: "iron", 11: "wheat", 12: "hops", 13: "apples", 14: "cheese",
        16: "bread", 15: "flour", 17: "ale",
        # workshops: the good is the workshop's default product (fletcher bows, poleturner spears, blacksmith
        # swords, armorer metal armour); the unit record does not say which weapon (see units.md)
        4: "bows", 18: "spears", 19: "swords", 20: "metal_armor"}
MULT = {8: 12}
# unit kind -> good it takes out of a store (processing workers)
INPUT = {15: "wheat", 16: "flour", 17: "hops", 4: "wood", 18: "wood", 19: "iron", 20: "iron"}
NEAR = 4


def i16(b, off):
    return struct.unpack_from("<h", b, off)[0]


class Unit:
    __slots__ = ("alive", "owner", "kind", "stamp", "x", "y", "work", "target", "hand", "step")

    def __init__(self, ub, i):
        o = i * US
        self.alive = i16(ub, o + 0x34C) == 2
        self.owner = i16(ub, o + 0x340)
        self.kind = i16(ub, o + 0x34E)
        self.stamp = struct.unpack_from("<i", ub, o + 0x358)[0]
        self.x, self.y = i16(ub, o + 0x384), i16(ub, o + 0x386)
        self.work = i16(ub, o + 0x658)
        self.target = i16(ub, o + 0x5F6)
        self.hand = i16(ub, o + 0x648)
        self.step = i16(ub, o + 0x580)


def at_store(u, bb):
    t = u.target
    if not 0 < t < len(bb) // BS:
        return False
    o = t * BS
    if i16(bb, o + 0xE6) not in STORES:
        return False
    return max(abs(u.x - i16(bb, o + 0x102)), abs(u.y - i16(bb, o + 0x104))) <= NEAR


def store_of(u, bb):
    """The store building id the unit is at (see at_store), else 0."""
    return u.target if at_store(u, bb) else 0


GOOD_ID = {"wood": 2, "hops": 3, "stone": 4, "iron": 6, "pitch": 7, "wheat": 9, "bread": 10, "cheese": 11,
           "meat": 12, "apples": 13, "ale": 14, "flour": 16, "bows": 17, "crossbows": 18, "spears": 19,
           "pikes": 20, "maces": 21, "swords": 22, "leather_armor": 23, "metal_armor": 24}


def room(bb, st, good, n):
    """How many of n goods a stockpile pile can take: none if it holds another good (+0x1A0), else up to
    its capacity (+0x19C) minus what it holds (+0x198). Granaries and armouries are not capped here."""
    o = st * BS
    if i16(bb, o + 0xE6) != 10:
        return n
    kind, amount, capacity = i16(bb, o + 0x1A0), i16(bb, o + 0x198), i16(bb, o + 0x19C)
    if amount > 0 and kind != GOOD_ID[good]:
        return 0
    if amount > 0:
        return max(0, min(n, capacity - amount))
    return n


def count(samples, step=1, owner=1, t0=None, t1=None, kinds=GOOD, n_units=None, cap=True):
    """{(workplace, good): delivered}, {(workplace, good): taken}, ticks used."""
    S = [s for s in samples if (t0 is None or s[0] >= t0) and (t1 is None or s[0] <= t1)][::step]
    nu = n_units or len(S[0][4]) // US - 2
    deliv, taken = collections.Counter(), collections.Counter()
    for (_, _, _, _, ua, ba), (_, _, _, _, ub, bb) in zip(S, S[1:]):
        for i in range(1, nu):
            B = Unit(ub, i)
            if not B.alive or B.owner != owner or B.kind not in kinds:
                continue
            A = Unit(ua, i)
            if not A.alive or A.stamp != B.stamp or B.work <= 0:
                continue
            st = store_of(A, ba) or store_of(B, bb)
            if not st:
                continue
            d = A.hand - B.hand
            if B.kind == 15:                       # the miller's flour is not in +0x648
                if A.step == 8 and B.step != 8:
                    deliv[(B.work, "flour")] += room(ba, st, "flour", 1) if cap else 1
                if d < 0:
                    taken[(B.work, "wheat")] += -d
                continue
            if d > 0:
                n = d * MULT.get(B.kind, 1)
                if cap and B.kind != 8:
                    n = room(ba, st, GOOD[B.kind], n)
                deliv[(B.work, GOOD[B.kind])] += n
            elif d < 0 and B.kind in INPUT:
                taken[(B.work, INPUT[B.kind])] += -d
    return deliv, taken, [s[0] for s in S]


def stock_check(samples, deliv, taken, ticks):
    """Per good: start, end, delivered, taken, stock rises, stock falls (between the ticks used)."""
    S = [s for s in samples if ticks[0] <= s[0] <= ticks[-1]]
    goods = sorted({g for _, g in deliv} | {g for _, g in taken})
    out = {}
    for g in goods:
        ups = sum(max(0, b[2][g] - a[2][g]) for a, b in zip(S, S[1:]))
        downs = sum(max(0, a[2][g] - b[2][g]) for a, b in zip(S, S[1:]))
        pend = (S[0][3][g], S[-1][3][g])
        out[g] = dict(start=S[0][2][g], end=S[-1][2][g], delivered=sum(v for (w, gg), v in deliv.items() if gg == g),
                      taken=sum(v for (w, gg), v in taken.items() if gg == g), rises=ups, falls=downs, pending=pend)
    return out


def report(path, step=1, t0=None, t1=None):
    S = load(path)
    deliv, taken, ticks = count(S, step, t0=t0, t1=t1)
    print(f"{path}: ticks {ticks[0]}..{ticks[-1]}, step {step} ({len(ticks)} readings, "
          f"max gap {max(b - a for a, b in zip(ticks, ticks[1:]))} ticks)")
    for (w, g), v in sorted(deliv.items()):
        print(f"  building {w:3d} delivered {v:3d} {g}")
    for (w, g), v in sorted(taken.items()):
        print(f"  building {w:3d} took      {v:3d} {g}")
    for g, r in stock_check(S, deliv, taken, ticks).items():
        net = r["end"] - r["start"]
        print(f"  {g:7s} stock {r['start']:4d} -> {r['end']:4d} (net {net:+d}; rises {r['rises']}, falls {r['falls']}, "
              f"pending {r['pending']}) | counted delivered {r['delivered']}, taken {r['taken']}, "
              f"delivered-taken {r['delivered'] - r['taken']:+d}")
    return deliv, taken


if __name__ == "__main__":
    a = sys.argv
    kw = {}
    if "--step" in a:
        kw["step"] = int(a[a.index("--step") + 1])
    if "--from" in a:
        kw["t0"] = int(a[a.index("--from") + 1])
    if "--to" in a:
        kw["t1"] = int(a[a.index("--to") + 1])
    report(a[1], **kw)
