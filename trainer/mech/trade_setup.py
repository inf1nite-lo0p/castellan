"""Common town layout for trade experiments: extra stockpiles, marketplace, granary, armory.

SETUP(t0) returns plan steps; starting stone/pitch/iron/wheat/hops/ale pending is zeroed so
the stockpile is not filled by them. Building ids in a fresh game (seed 1181):
 stockpile piles 19-26, marketplace 27, granary 28, armory 29 (then your own buildings from 30).
"""
CLEAN = [(2, f"pending 1 {g} 0") for g in ["stone", "pitch", "iron", "wheat", "hops", "ale"]]


def SETUP(t0=1000, market=True, granary=True, armory=True, extra_wood=0):
    s = CLEAN + [(t0, "build 52 209 325"), (t0 + 2, "build 52 204 320")]
    if market:
        s.append((t0 + 3, "build 77 212 334"))
    if granary:
        s.append((t0 + 4, "build 80 200 316"))
    if armory:
        s.append((t0 + 5, "build 81 212 316"))
    if extra_wood:
        s.append((t0 + 6, f"pending 1 wood {extra_wood}"))
    return s
