"""Stockpile capacity per good: only GOOD comes in from 'pending' (2000 of it), with the starting
stockpile (4 piles) and with one more stockpile (8 piles); the store stops at the capacity."""
from mech.raw_materials_common import Lab, PID, game

GOODS = ["wood", "hops", "stone", "iron", "pitch", "wheat", "flour"]

if __name__ == "__main__":
    lab = Lab(PID)
    for g in ["wood", "stone", "iron", "pitch", "hops", "wheat"]:
        for extra in (0, 1):
            steps = [(1, f"pending 1 {x} 0") for x in GOODS if x != g] + [(1, f"pending 1 {g} 2000")]
            if extra:
                steps.append((2, "build 52 209 325"))
            run = game(lab, steps, until=10000, every=500)
            s = run.snaps[-1]["state"]
            print(g, "piles", 4 + 4 * extra, "stock", s["stock"][g], "pending", s["pending"][g])
