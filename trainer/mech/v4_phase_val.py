"""v4_phase_val: classify each processing worker by its task step (+0x580) and check what happens next.

Phases: F fetching input, W working inside, H holding finished goods, D delivering, I waiting with too
little input, R walking home after a delivery (counted as "none"), N none/transient.

Checks per episode (a maximal run of one phase of one worker):
  D: the hand (+0x648) goes to 0 at the end and the store stock of the type's product rises meanwhile.
  W: the next phase other than N is H or D (a product comes out), unless the building sleeps.
  H: the next phase other than N is D.
  F: the next phase other than N is F, W or I... and the worker's hand was > 0 at some point (it got input),
     or the store had none (then I must follow).
  I: the store's stock of the input is below one job's need for the whole episode, and the episode ends
     no earlier than the stock first reaches one job's need (the worker resumes only when input is there).

    python3 -m mech.v4_phase_val NAME [NAME...]
"""
import bisect
import collections
import sys
from mech.v4_phase_an import joined, load, PROC

IN = {34: "wheat", 17: "flour", 18: "hops", 12: "wood", 14: "wood", 13: "iron", 15: "iron", 16: None}
OUT = {34: ("flour",), 17: ("bread",), 18: ("ale",), 12: ("bows", "crossbows"), 14: ("spears", "pikes"),
       13: ("swords", "maces"), 15: ("metal_armor",), 16: ("leather_armor",)}
NEED = {34: 1, 17: 1, 18: 1, 12: 1, 14: 1, 13: 1, 15: 1, 16: 1}   # one trip's load (the store must hold one)

# (unit kind) -> {step: phase}. From the lab tables (v4_phase_an); see v4_phase.md.
SHOP = {2: "F", 3: "F", 4: "R", 5: "W", 6: "W", 7: "H", 8: "D", 9: "I", 1: "I", 109: "N", 0: "N"}
MAP = {
    4: {1: "F", 2: "F", 3: "R", 4: "W", 5: "W", 6: "H", 7: "D", 8: "I", 0: "N"},   # fletcher
    18: SHOP, 19: SHOP, 20: SHOP,                                                     # poleturner, blacksmith, armorer
    17: {1: "I", 2: "F", 3: "F", 4: "R", 5: "W", 6: "W", 7: "H", 8: "D", 109: "N", 0: "N"},   # brewer
    16: {1: "I", 7: "F", 8: "F", 3: "W", 5: "H", 6: "D", 2: "R", 109: "N", 0: "N"},          # baker
    15: {1: "I", 3: "F", 4: "F", 6: "W", 5: "W", 7: "H", 8: "D", 2: "R", 109: "N", 0: "N"},  # miller (6 = queued at the stone with wheat)
    21: {1: "I", 2: "F", 3: "F", 9: "F", 6: "W", 5: "W", 7: "H", 8: "D", 4: "R", 109: "N", 0: "N"},  # tanner
}


def stock_series(rec):
    ticks, vals, last = [], [], None
    for t, s in rec["stock"]:
        if s is not None:
            last = s
        ticks.append(t)
        vals.append(last)
    return ticks, vals


def episodes(rows, m):
    out = []
    for t, u, b in rows:
        p = m.get(u["step"], "?")
        if b["asleep"]:
            p = "S"
        if p == "N" and out:
            p = out[-1][0]
        if out and out[-1][0] == p:
            out[-1][2] = t
            out[-1][3].append((t, u, b))
        else:
            out.append([p, t, t, [(t, u, b)]])
    return out


LAG = collections.defaultdict(list)


def validate(recs, verbose=False):
    res = collections.defaultdict(lambda: collections.Counter())
    bad = collections.defaultdict(list)
    unknown = collections.Counter()
    for rec in recs:
        st_t, st_v = stock_series(rec)

        def stock(t, g):
            i = bisect.bisect_right(st_t, t) - 1
            return st_v[i].get(g, 0) if i >= 0 and st_v[i] else 0

        for uid, rows in joined(rec).items():
            if not rows:
                continue
            bk, uk = rows[0][2]["kind"], rows[0][1]["kind"]
            m = MAP.get(uk)
            if m is None:
                unknown[(bk, uk)] += len(rows)
                continue
            eps = episodes(rows, m)
            for i, (p, t0, t1, rs) in enumerate(eps):
                if p == "?":
                    unknown[(bk, uk, rs[0][1]["step"])] += 1
                    continue
                if i + 1 >= len(eps):
                    continue    # cut off by the end of the recording
                nxt = next((e for e in eps[i + 1:] if e[0] not in ("N",)), None)
                if nxt is None:
                    continue
                tn = eps[i + 1][1]
                key = (PROC[bk], p)
                ok = None
                if p == "D":
                    hand0 = max(r[1]["hand"] for r in rs)
                    after = eps[i + 1][3][0][1]["hand"]
                    rise = max(stock(tn, g) - stock(t0 - 1, g) for g in OUT[bk])
                    ok = rise > 0 if bk == 34 else (hand0 > 0 and after == 0 and rise > 0)
                elif p == "W":
                    ok = nxt[0] in ("H", "D", "S")
                elif p == "H":
                    ok = nxt[0] in ("D", "S")
                elif p == "F":
                    ok = nxt[0] in ("F", "W", "I", "S")
                elif p == "I":
                    g = IN[bk]
                    if g is None:
                        ok = nxt[0] in ("F", "W", "S")
                    else:
                        short = stock(t0, g) < NEED[bk]
                        # first tick the store holds a load, from the start of the episode on
                        j = bisect.bisect_left(st_t, t0)
                        first = next((st_t[k] for k in range(j, len(st_t)) if st_v[k] and st_v[k].get(g, 0) >= NEED[bk]), None)
                        ok = short and nxt[0] in ("F", "S") and first is not None and first <= tn
                        if ok:
                            LAG[(PROC[bk])].append(tn - first)
                        if not short and t0 > rows[0][0] and (t1 - t0) < 400 and nxt[0] in ("F", "W", "S"):
                            ok = "pause"   # a short stand between jobs with input in store
                elif p in ("R", "S"):
                    ok = True
                if ok == "pause":
                    res[(PROC[bk], "I-pause")]["ok"] += 1
                    continue
                if t0 == rows[0][0]:
                    continue    # began before the recording
                res[key]["ok" if ok else "bad"] += 1
                if not ok:
                    bad[key].append((uid, t0, t1, nxt[0], [(r[0], r[1]["step"], r[1]["hand"], r[2]["busy"]) for r in rs[:3]]))
    for key in sorted(res):
        c = res[key]
        n = c["ok"] + c["bad"]
        print(f"{key[0]:11} {key[1]}  {c['ok']}/{n}  ({100 * c['ok'] / n:.1f}%)")
        if verbose:
            for b in bad[key][:4]:
                print("      bad:", b)
    for k, v in sorted(LAG.items()):
        print("resume lag after input appears", k, sorted(v))
    if unknown:
        print("unmapped:", dict(unknown))
    return res, bad


if __name__ == "__main__":
    v = "-v" in sys.argv
    names = [a for a in sys.argv[1:] if a != "-v"]
    validate([load(n) for n in names], v)
