"""Conservation checks for the goods at each stage of the raw-material chain (econ9 step 4), on
recordings made by mech/v4_stage_rec.py (a snapshot every 8 ticks: detail + workers + ledger).

    python3 -m mech.v4_stage_check SCRATCH/v4_*.pkl.gz

Stages and the checks (every count is over pairs of consecutive snapshots A -> B, 8 ticks apart):

 wood   L  hut +0x138 logs      : every fall of L at a hut comes with a rise of S there (sawing)
        S  hut +0x13C pieces    : S n -> 0 comes with the hut's woodcutter hand 0 -> k; k vs n, fear
        H  woodcutter hand      : falls at a store == ledger wood made in the same interval
 stone  P  quarry pile blocks   : the sum of pile falls == the sum of tether rises (same interval)
        T  tether +0x144 blocks : T 8 -> 0 comes with its ox's hand flag 0 -> 1
        ox flag                 : flag 1 -> 0 at a store, then stone made rises by the load in <= 300 ticks
 iron   M  mine +0x14C          : 1 -> 0 comes with the mine carrier's (kind 32) hand 0 -> k
        hand                    : falls at a store == iron made (same interval)
 farms  hand of kinds 11..14    : falls at a store == wheat / hops / apples / cheese made
 all    every carrier's hand    : falls at a store, by good, == made of the good (per interval)
"""
import collections
import gzip
import pickle
import sys

STORES = (10, 19, 11)
# unit kind -> good it brings to a store (works.rs job(), plus processing outputs)
BRINGS = {3: "wood", 32: "iron", 11: "wheat", 12: "hops", 13: "apples", 14: "cheese", 16: "bread", 17: "ale",
          4: "bows", 18: "spears", 19: "swords", 20: "metal_armor", 21: "leather_armor", 6: "meat"}
WORKSHOP_INPUT = {15: "wheat", 16: "flour", 17: "hops", 4: "wood", 18: "wood", 19: "iron", 20: "iron"}


def load(p):
    with gzip.open(p, "rb") as f:
        return pickle.load(f)


def wrows(s):
    # [id, kind, x, y, to_x, to_y, tk, tx, ty, hand, step, moving, wk, wx, wy, bx, by]
    return {r[0]: r for r in s.get("workers", [])}


def drows(s):
    return {(d[0], d[1], d[2]): d for d in s.get("detail", [])}


def at_store(r):
    return r[6] in STORES and max(abs(r[2] - r[7]), abs(r[3] - r[8])) <= 4


def made(s, g):
    return s.get("ledger", {}).get(g, {}).get("made", 0)


def check(path, tot):
    d = load(path)
    snaps = [s for s in d["snaps"] if "workers" in s]
    name = path.rsplit("/", 1)[-1]
    pending_ticks = set()
    for st in d["steps"]:
        if any(k in st[1] for k in ("market", "delete", "pending")):
            pending_ticks.add(st[0])
    c = tot
    oxloads = []          # (tick, fear) of ox flag drops at a store
    for A, B in zip(snaps, snaps[1:]):
        if B["tick"] - A["tick"] != 8:
            continue
        wa, wb = wrows(A), wrows(B)
        da, db = drows(A), drows(B)
        fear = B.get("popularity", {}).get("fear", 0)
        # ---- huts
        for key, b in db.items():
            a = da.get(key)
            if not a:
                continue
            ha, hb = a[14], b[14]
            if key[0] == 3:
                La, Lb, Sa, Sb = ha.get("logs", 0), hb.get("logs", 0), ha.get("wood", 0), hb.get("wood", 0)
                if Lb < La:
                    c["hut log->piece events"] += 1
                    c["hut log->piece matched"] += (Sb - Sa == La - Lb) or (Sb == 0 and Sa > 0)
                if Sb < Sa:
                    # the hut's woodcutter
                    ks = [(wa.get(i), r) for i, r in wb.items() if (r[12], r[13], r[14]) == key and r[1] == 3]
                    rises = [r[9] - (x[9] if x else 0) for x, r in ks]
                    k = max(rises) if rises else None
                    c["hut pickup events"] += 1
                    c[f"hut pickup n={Sa}->{Sb} fear={fear} hand+={k}"] += 1
            if key[0] == 5:
                Ma, Mb = ha.get("iron", 0), hb.get("iron", 0)
                if Mb < Ma:
                    ks = [(wa.get(i), r) for i, r in wb.items() if (r[12], r[13], r[14]) == key and r[1] == 32]
                    rises = [r[9] - (x[9] if x else 0) for x, r in ks]
                    c["mine pickup events"] += 1
                    c[f"mine pickup {Ma}->{Mb} carrier hand+={max(rises) if rises else None}"] += 1
                if Mb > Ma:
                    c["mine iron appears"] += 1
            if key[0] == 4:
                Ta, Tb = ha.get("stone", 0), hb.get("stone", 0)
                if Tb < Ta:
                    ks = [(wa.get(i), r) for i, r in wb.items() if (r[12], r[13], r[14]) == key and r[1] == 8]
                    fl = [(x[9] if x else None, r[9]) for x, r in ks]
                    c["tether depart events"] += 1
                    c[f"tether depart {Ta}->{Tb} ox flag {fl}"] += 1
        # ---- quarry piles vs tethers
        pile_fall = sum(max(0, da[k][8] - b[8]) for k, b in db.items() if k[0] == 20 and k in da)
        pile_rise = sum(max(0, b[8] - da[k][8]) for k, b in db.items() if k[0] == 20 and k in da)
        teth_rise = sum(max(0, b[14].get("stone", 0) - da[k][14].get("stone", 0)) for k, b in db.items() if k[0] == 4 and k in da)
        if pile_fall or teth_rise:
            c["block fetch intervals"] += 1
            c["block fetch matched (pile falls == tether rises)"] += pile_fall == teth_rise
            if pile_fall != teth_rise:
                c[f"block fetch mismatch pile-{pile_fall} +{pile_rise} tether+{teth_rise}"] += 1
        c["blocks cut (pile rises)"] += pile_rise
        c["blocks fetched (tether rises)"] += teth_rise
        # ---- hands at stores vs made
        brought = collections.Counter()
        for i, rb in wb.items():
            ra = wa.get(i)
            if not ra or ra[1] != rb[1]:
                continue
            if not (at_store(ra) or at_store(rb)):
                continue
            dh = ra[9] - rb[9]
            if rb[1] == 8:
                if dh > 0:
                    oxloads.append((B["tick"], fear))
                continue
            if rb[1] == 15:
                if ra[10] == 8 and rb[10] != 8:
                    brought["flour"] += 1
                continue
            g = BRINGS.get(rb[1])
            if g and dh > 0:
                brought[g] += dh
        busy = any(abs(B["tick"] - t) <= 12 for t in pending_ticks)
        for g in set(brought) | {"wood", "iron", "wheat", "hops", "apples", "cheese", "bread", "ale", "flour", "meat"}:
            dm = made(B, g) - made(A, g)
            if brought[g] or dm:
                c[f"[{g}] intervals"] += 1
                ok = brought[g] == dm
                c[f"[{g}] exact"] += ok
                if not ok:
                    c[f"[{g}] off by {dm - brought[g]}{' (near planned market/delete)' if busy else ''}"] += 1
                c[f"[{g}] hand drops"] += brought[g]
                c[f"[{g}] made"] += dm
    # ---- stone: each ox flag drop vs the stone made after it
    s_made = [(s["tick"], made(s, "stone")) for s in snaps]
    for t, f in oxloads:
        before = next(m for tt, m in reversed(s_made) if tt <= t - 8) if t > s_made[0][0] + 8 else 0
        after = next((m for tt, m in s_made if tt >= t + 300), None)
        if after is None:
            continue
        # only loads with no other load within 300 ticks on either side
        if any(0 < abs(t2 - t) <= 300 for t2, _ in oxloads):
            c["ox load (overlapping, skipped)"] += 1
            continue
        c[f"ox load fear={f}: stone made in the 300 ticks after = {after - before}"] += 1
    # totals
    end = snaps[-1]
    c["games"] += 1
    return name, end


def main():
    tot = collections.Counter()
    for p in sys.argv[1:]:
        name, end = check(p, tot)
        print(name, end["tick"], flush=True)
    for k in sorted(tot):
        print(f"{tot[k]:7d}  {k}")


if __name__ == "__main__":
    main()
