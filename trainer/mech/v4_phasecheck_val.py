"""Check the worker phase table (v4_phase.md) on v4_stage_rec-style recordings of replayed econ8 games
(`snapshot detail workers` every 8 ticks).

Workers row: [id, kind, x, y, tox, toy, tk, tx, ty, hand, step, moving, wk, wx, wy, bx, by]
Detail row:  [kind, x, y, workers, missing, working, progress, asleep, waiting, drink, crop, phase, delivered, trips, {held}]

Episodes = maximal runs of one phase of one worker (unit id + workplace + unit kind); N (and R) runs are
merged into the phase before them only for "what comes next" (next = first later episode not N/R).
Checks:
  W: next is H or D (or S = building asleep); and a product is seen: hand > 0 in that H/D (mill: flour
     made rises / mill delivered rises within the following D instead, flour is never in hand).
  H, D: the product arrives in store: ledger `made` of the product (either make choice) rises in
     [episode start, D end + LAG] (H counts its following D) and the building's `delivered` rises.
  F: next is W or I (or S).
  I: store stock of the input < 1 at the episode start (else "pause"), and the episode ends no earlier
     than the stock first reaches 1 after its start; lag = end - first tick with stock >= 1.
    python3 -m mech.v4_phasecheck_val FILE...
"""
import bisect
import collections
import gzip
import pickle
import sys

PROC = {34: "mill", 17: "bakery", 18: "brewery", 12: "fletcher", 14: "poleturner", 13: "blacksmith", 15: "armorer", 16: "tanner"}
IN = {34: "wheat", 17: "flour", 18: "hops", 12: "wood", 14: "wood", 13: "iron", 15: "iron", 16: None}
OUT = {34: ("flour",), 17: ("bread",), 18: ("ale",), 12: ("bows", "crossbows"), 14: ("spears", "pikes"),
       13: ("swords", "maces"), 15: ("metal_armor",), 16: ("leather_armor",)}
SHOP = {2: "F", 3: "F", 4: "R", 5: "W", 6: "W", 7: "H", 8: "D", 9: "I", 1: "I", 109: "N", 0: "N"}
MAP = {
    4: {1: "F", 2: "F", 3: "R", 4: "W", 5: "W", 6: "H", 7: "D", 8: "I", 0: "N"},
    18: SHOP, 19: SHOP, 20: SHOP,
    17: {1: "I", 2: "F", 3: "F", 4: "R", 5: "W", 6: "W", 7: "H", 8: "D", 109: "N", 0: "N"},
    16: {1: "I", 7: "F", 8: "F", 3: "W", 5: "H", 6: "D", 2: "R", 109: "N", 0: "N"},
    15: {1: "I", 3: "F", 4: "F", 6: "W", 5: "W", 7: "H", 8: "D", 2: "R", 109: "N", 0: "N"},
    21: {1: "I", 2: "F", 3: "F", 9: "F", 6: "W", 5: "W", 7: "H", 8: "D", 4: "R", 109: "N", 0: "N"},
}
LAG = 64
# additions found on the replays (v4_phasecheck.md): transient steps, and peasants (kind 1) whose
# workplace field still names the building they left
EXTRA = "--extra" in sys.argv
if EXTRA:
    for _m in MAP.values():
        _m.setdefault(110, "N")
    MAP[16][4] = "N"
    MAP[1] = collections.defaultdict(lambda: "N")


def load(p):
    with gzip.open(p, "rb") as f:
        return pickle.load(f)


def series(snaps):
    ticks = [s["tick"] for s in snaps]
    stock = [s.get("state", {}).get("stock", {}) for s in snaps]
    made = [{g: v.get("made", 0) for g, v in s.get("ledger", {}).items()} for s in snaps]
    return ticks, stock, made


def run(paths, verbose=False):
    res = collections.defaultdict(collections.Counter)
    bad = collections.defaultdict(list)
    unmapped = collections.Counter()      # (bk, uk, step) -> snapshots
    unmapped_next = collections.defaultdict(collections.Counter)
    lags = collections.defaultdict(list)
    itime = collections.defaultdict(collections.Counter)   # I ticks with input short / present
    for p in paths:
        d = load(p)
        snaps = [s for s in d.get("snaps", []) if "workers" in s and "detail" in s]
        if not snaps:
            continue
        ticks, stock, made = series(snaps)
        tracks = collections.defaultdict(list)    # (uid, wkey, uk) -> [(i, step, hand)]
        bld = {}                                    # wkey -> [(i, asleep, delivered)]
        for i, s in enumerate(snaps):
            for x in s["detail"]:
                if x[0] in PROC:
                    bld.setdefault((x[0], x[1], x[2]), {})[i] = (x[7], x[12])
            for w in s["workers"]:
                if w[12] in PROC:
                    tracks[(w[0], (w[12], w[13], w[14]), w[1])].append((i, w[10], w[9]))
        for (uid, wkey, uk), rows in tracks.items():
            bk = wkey[0]
            name = PROC[bk]
            m = MAP.get(uk, {})
            b = bld.get(wkey, {})
            eps = []
            for i, st, h in rows:
                ph = m.get(st) if uk != 1 or not EXTRA else "N"
                if ph is None:
                    unmapped[(name, uk, st)] += 1
                    ph = f"?{st}"
                if b.get(i, (0, 0))[0]:
                    ph = "S"
                if eps and eps[-1][0] == ph and eps[-1][2] == i - 1:
                    eps[-1][2] = i
                    eps[-1][3].append((i, st, h))
                else:
                    eps.append([ph, i, i, [(i, st, h)]])
            for k, (ph, i0, i1, rs) in enumerate(eps):
                if ph.startswith("?"):
                    nx = next((e[0] for e in eps[k + 1:] if e[0] not in ("N", "R") and e[0] != ph), "end")
                    unmapped_next[(name, uk, int(ph[1:]))][nx] += 1
                if k == 0 or i0 == 0 or ph in ("N", "R", "S") or ph.startswith("?"):
                    continue
                gap = eps[k + 1][1] - i1 if k + 1 < len(eps) else None
                rest = [e for e in eps[k + 1:] if e[0] not in ("N", "R")]
                if k + 1 >= len(eps) or eps[-1][2] == len(snaps) - 1 and not rest:
                    continue    # cut off by the end
                if gap is not None and gap > 1:
                    res[(name, ph)]["gap"] += 1    # worker missing from a snapshot: skip
                    continue
                nxt = rest[0] if rest else None
                if nxt is None:
                    continue
                last = len(snaps) - 1
                if ph in ("W", "H", "D"):
                    # the delivery that settles it must end (and LAG pass) before the recording does
                    de = next((e for e in [eps[k]] + rest if e[0] == "D"), None) if ph != "W" else \
                        next((e for e in rest if e[0] == "D"), None)
                    if ph == "D":
                        de = eps[k]
                    if de is None or de[2] + LAG // 8 >= last or (de is not eps[k] and de[2] == last):
                        if not (ph == "W" and nxt[0] in ("H", "D") and bk != 34 and nxt[2] < last):
                            continue
                key = (name, ph) if ph != "I" else (name, f"I{rs[0][1]}")
                ok = None
                why = ""
                if ph == "W":
                    ok = nxt[0] in ("H", "D", "S")
                    if ok and nxt[0] != "S":
                        if bk == 34:
                            # the flour comes out at the miller's D
                            de = nxt if nxt[0] == "D" else next((e for e in rest[1:] if e[0] == "D"), None)
                            ok = de is not None and any(made[min(de[2] + j, len(made) - 1)].get("flour", 0) > made[max(i1 - 1, 0)].get("flour", 0) for j in range(0, LAG // 8 + 1))
                            why = "no flour made"
                        else:
                            ok = max(h for _, _, h in nxt[3]) > 0
                            why = "no hand"
                    else:
                        why = f"next {nxt[0]}"
                elif ph in ("H", "D"):
                    if ph == "H":
                        if nxt[0] != "D":
                            ok, why = nxt[0] == "S", f"next {nxt[0]}"
                            res[key]["ok" if ok else "bad"] += 1
                            if not ok:
                                bad[key].append((p[-14:], uid, ticks[i0], ticks[i1], why))
                            continue
                        dend = nxt[2]
                    else:
                        dend = i1
                    j1 = min(dend + LAG // 8, len(snaps) - 1)
                    rise = max(made[j1].get(g, 0) - made[max(i0 - 1, 0)].get(g, 0) for g in OUT[bk])
                    dv = b.get(j1, (0, None))[1], b.get(max(i0 - 1, 0), (0, None))[1]
                    drise = None if None in dv else dv[0] - dv[1]
                    ok = rise > 0
                    why = f"made +{rise} delivered {drise}"
                    res[key]["deliv_ok" if (drise or 0) > 0 else "deliv_bad"] += 1
                elif ph == "F":
                    ok = nxt[0] in ("W", "I", "S")
                    if nxt[0] == "F":
                        res[key]["F again (another input trip)"] += 1
                        continue
                    why = f"next {nxt[0]}"
                elif ph == "I":
                    g = IN[bk]
                    for i in range(i0, i1 + 1):
                        itime[(name, rs[0][1])]["short" if g is None or stock[i].get(g, 0) < 1 else "present"] += 1
                    if g is None:
                        ok = nxt[0] in ("F", "W", "S")
                        why = f"next {nxt[0]}"
                    else:
                        short = stock[i0].get(g, 0) < 1
                        if not short:
                            res[key]["pause(input present at start)"] += 1
                            lags[f"{name} I{rs[0][1]} pause"].append(ticks[i1] - ticks[i0] + 8)
                            continue
                        first = next((j for j in range(i0, len(snaps)) if stock[j].get(g, 0) >= 1), None)
                        ok = first is not None and first <= i1 + 1
                        why = f"input first at {ticks[first] if first is not None else None}, end {ticks[i1]}, next {nxt[0]}"
                        if ok:
                            lags[f"{name} I{rs[0][1]}"].append(ticks[i1] - ticks[first] + 8)
                res[key]["ok" if ok else "bad"] += 1
                if not ok:
                    bad[key].append((p[-14:], uid, ticks[i0], ticks[i1], why))
    for key in sorted(res):
        c = res[key]
        n = c["ok"] + c["bad"]
        extra = {k: v for k, v in c.items() if k not in ("ok", "bad")}
        print(f"{key[0]:11} {key[1]}  {c['ok']}/{n} ({100 * c['ok'] / max(n, 1):.1f}%)  {extra}")
        if verbose:
            for x in bad[key][:6]:
                print("      bad:", x)
    print("I snapshots by input in store:", {k: dict(v) for k, v in itime.items()})
    for k, v in sorted(lags.items()):
        v = sorted(v)
        print("resume lag", k, "n", len(v), "median", v[len(v) // 2] if v else None, "p90", v[int(len(v) * .9)] if v else None, "max", v[-1] if v else None)
    print("unmapped (type, unit kind, step): snapshots")
    for k, v in sorted(unmapped.items()):
        print("   ", k, v, "next phase:", dict(unmapped_next[k]))
    return res, bad


if __name__ == "__main__":
    v = "-v" in sys.argv
    run([a for a in sys.argv[1:] if not a.startswith("-")], v)
