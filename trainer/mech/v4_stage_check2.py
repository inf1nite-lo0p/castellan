"""Stage invariants for the raw-material chain on v4_stage_rec recordings (econ9 step 4).

    python3 -m mech.v4_stage_check2 SCRATCH/v4_*.pkl.gz

Checks (consecutive snapshots 8 ticks apart):
 1. hut:   X = logs(+0x138) + pieces(+0x13C) + [its woodcutter at step 5 (sawing)]; X changes only by
           +1 (a log brought) or by -pieces at a pick-up.  Pick-up: pieces n -> 0, and within 16 ticks
           the woodcutter's hand = wood (k); k is tabled against n and fear.
 2. stone: B = sum of quarry piles + oxen with hand 1 heading to a tether (1 block each) + sum of tether
           loads; B changes only by +cuts (+1 each) and -8 at a departure (tether 8 -> 0, its ox hand
           1 heading to a store).  A fall not explained is a mismatch.
           Ox load: hand 1 -> 0 at a store; stone made rises by the load within 300 ticks (fear tabled).
 3. iron:  mine +0x14C 1 -> 0, and within 16 ticks its carrier's (kind 32) hand = k (1 or 2).
 4. hands: hand at the step that carries goods (per kind below) falls at a store == ledger made.
"""
import collections
import gzip
import pickle
import sys

STORES = (10, 19, 11)
# kind -> (good, steps where the hand is that good, delivered to a store)
CARRY = {3: ("wood", {8, 9}), 32: ("iron", {4}), 11: ("wheat", {10}), 12: ("hops", {8}), 13: ("apples", {7}),
         14: ("cheese", {5}), 16: ("bread", {6}), 17: ("ale", {8}), 6: ("meat", None),
         4: ("bows", None), 18: ("spears", None), 19: ("swords", None), 20: ("metal_armor", None), 21: ("leather_armor", None)}


def load(p):
    with gzip.open(p, "rb") as f:
        return pickle.load(f)


def at_store(r):
    return r[6] in STORES and max(abs(r[2] - r[7]), abs(r[3] - r[8])) <= 4


def made(s, g):
    return s.get("ledger", {}).get(g, {}).get("made", 0)


def check(path, c, ex):
    try:
        d = load(path)
        d["snaps"]
    except Exception:
        print("skipped (unreadable / being written):", path)
        return
    snaps = [s for s in d["snaps"] if "workers" in s and "detail" in s]
    name = path.rsplit("/", 1)[-1]
    oxloads = []
    pend = {}  # pick-ups waiting for the hand: (kind, key) -> (tick, n, fear)
    for A, B in zip(snaps, snaps[1:]):
        if B["tick"] - A["tick"] != 8:
            continue
        wa = {r[0]: r for r in A["workers"]}
        wb = {r[0]: r for r in B["workers"]}
        da = {(x[0], x[1], x[2]): x for x in A["detail"]}
        db = {(x[0], x[1], x[2]): x for x in B["detail"]}
        fear = B.get("popularity", {}).get("fear", 0)
        by_work_a = collections.defaultdict(list)
        by_work_b = collections.defaultdict(list)
        for r in A["workers"]:
            by_work_a[(r[12], r[13], r[14])].append(r)
        for r in B["workers"]:
            by_work_b[(r[12], r[13], r[14])].append(r)
        # 1. huts
        for key, b in db.items():
            if key[0] != 3 or key not in da:
                continue
            a = da[key]
            def X(rec, ws):
                h = rec[14]
                return h.get("logs", 0) + h.get("wood", 0) + sum(1 for w in ws if w[1] == 3 and w[10] == 5)
            xa, xb = X(a, by_work_a[key]), X(b, by_work_b[key])
            Sa, Sb = a[14].get("wood", 0), b[14].get("wood", 0)
            pick = Sa if (Sb == 0 and Sa > 0) else 0
            dx = xb - xa + pick
            if xa != xb or pick:
                c["hut X changes"] += 1
                ok = dx in (0, 1)
                c["hut X explained (+1 log or -pieces pick-up)"] += ok
                if not ok:
                    ex.append((name, B["tick"], "hut", key, a[14], b[14], [(w[9], w[10]) for w in by_work_a[key]], [(w[9], w[10]) for w in by_work_b[key]]))
            if pick:
                pend[("hut", key)] = (B["tick"], Sa, fear)
        # 3. iron mines
        for key, b in db.items():
            if key[0] != 5 or key not in da:
                continue
            Ma, Mb = da[key][14].get("iron", 0), b[14].get("iron", 0)
            if Mb < Ma:
                pend[("mine", key)] = (B["tick"], Ma - Mb, fear)
        for (what, key), (t, n, f) in list(pend.items()):
            ws = [w for w in by_work_b[key] if w[1] == (3 if what == "hut" else 32) and w[9] > 0 and w[10] in ({8} if what == "hut" else {4})]
            if ws:
                c[f"{what} pick-up: {n} -> hand {ws[0][9]} at fear {f}"] += 1
                c[f"{what} pick-ups seen"] += 1
                del pend[(what, key)]
            elif B["tick"] - t > 16:
                c[f"{what} pick-ups with no hand within 16 ticks"] += 1
                ex.append((name, t, what, key, "no hand"))
                del pend[(what, key)]
        # 2. stone blocks
        def blocks(dd, ws):
            piles = sum(x[8] for k, x in dd.items() if k[0] == 20)
            teth = sum(x[14].get("stone", 0) for k, x in dd.items() if k[0] == 4)
            carry = sum(1 for w in ws if w[1] == 8 and w[9] == 1 and w[6] == 4 and w[10] != 1)
            return piles + teth + carry
        Ba, Bb = blocks(da, A["workers"]), blocks(db, B["workers"])
        departs = sum(1 for k, x in db.items() if k[0] == 4 and k in da and da[k][14].get("stone", 0) == 8 and x[14].get("stone", 0) == 0)
        # a quarry (or tether) placed or removed changes the sum: skip those intervals
        if set(k for k in da if k[0] in (4, 20)) == set(k for k in db if k[0] in (4, 20)):
            dB = Bb - Ba + 8 * departs
            if Ba != Bb or departs:
                c["blocks B changes"] += 1
                ok = dB >= 0
                c["blocks B explained (cuts >= 0, departures -8)"] += ok
                c[f"blocks dB={dB} departs={departs}"] += 1
                if not ok:
                    ex.append((name, B["tick"], "blocks", Ba, Bb, departs))
        # 4. hands at stores vs made; ox loads
        brought = collections.Counter()
        for i, rb in wb.items():
            ra = wa.get(i)
            if not ra or ra[1] != rb[1] or not (at_store(ra) or at_store(rb)):
                continue
            dh = ra[9] - rb[9]
            if rb[1] == 8:
                if dh > 0 and ra[6] in STORES:
                    oxloads.append((B["tick"], fear))
                continue
            if rb[1] == 15:
                if ra[10] == 8 and rb[10] != 8:
                    brought["flour"] += 1
                continue
            cg = CARRY.get(rb[1])
            if cg and dh > 0:
                if cg[1] is not None and ra[10] not in cg[1]:
                    c[f"hand fall at store at another step: kind {rb[1]} step {ra[10]}"] += 1
                brought[cg[0]] += dh
        for g in set(brought) | {"wood", "iron", "wheat", "hops", "apples", "cheese", "bread", "ale", "flour", "meat", "bows", "spears", "swords", "metal_armor", "leather_armor"}:
            dm = made(B, g) - made(A, g)
            la, lb = A.get("ledger", {}).get(g, {}), B.get("ledger", {}).get(g, {})
            other = any(lb.get(k, 0) != la.get(k, 0) for k in ("start", "bought", "sold", "built", "used", "refunded"))
            if (brought[g] or dm) and other:
                c[f"[{g}] intervals with another cause (eaten, used, built, traded) in the same 8 ticks: skipped"] += 1
                continue
            if brought[g] or dm:
                c[f"[{g}] intervals"] += 1
                c[f"[{g}] exact"] += brought[g] == dm
                c[f"[{g}] hand"] += brought[g]
                c[f"[{g}] made"] += dm
                if brought[g] != dm:
                    ex.append((name, B["tick"], g, "hand", brought[g], "made", dm))
        # census: goods in hands right now by (kind, step), for producer carriers
        for r in B["workers"]:
            if r[9] and r[12]:
                c[f"census kind {r[1]} step {r[10]} target {r[6]}"] += 0
    s_made = [(s["tick"], made(s, "stone")) for s in snaps]
    for t, f in oxloads:
        if any(0 < abs(t2 - t) <= 300 for t2, _ in oxloads):
            c["ox loads overlapping (skipped)"] += 1
            continue
        before = max([m for tt, m in s_made if tt <= t - 8] or [0])
        after = next((m for tt, m in s_made if tt >= t + 300), None)
        if after is None:
            continue
        c[f"ox load at fear {f}: stone made after = {after - before}"] += 1
    c["games"] += 1


def main():
    c, ex = collections.Counter(), []
    for p in sys.argv[1:]:
        check(p, c, ex)
    for k in sorted(c):
        if not k.startswith("census"):
            print(f"{c[k]:7d}  {k}")
    print("examples of mismatches:")
    for e in ex[:40]:
        print("  ", e)


if __name__ == "__main__":
    main()
