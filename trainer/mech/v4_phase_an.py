"""v4_phase_an: what each task step (+0x580) of a processing worker means, from v4_phase_rec recordings.

For every worker sample: kind (+0x34E), step (+0x580), moving (+0x3B6), target (+0x5F6: its kind
from the building list: own workplace / store / other), hand (+0x648), idle (+0x318), and the workplace's
busy flag (+0xB2), output flag (+0x3C) and held goods (+0x134+4g).

    python3 -m mech.v4_phase_an NAME [NAME...]
"""
import bisect
import collections
import sys
from mech.v4_phase_rec import load, uf, bf, PROC, STORES

GOODS = {2: "wood", 3: "hops", 5: "hides", 6: "iron", 9: "wheat", 14: "ale", 16: "flour", 17: "bow",
         18: "xbow", 19: "spear", 20: "pike", 21: "mace", 22: "sword", 23: "leather", 24: "metal", 10: "bread"}


def unit_view(raw):
    return dict(state=uf(raw, 0x34C), kind=uf(raw, 0x34E), step=uf(raw, 0x580), prev=uf(raw, 0x584),
                sub=uf(raw, 0x640), mov=uf(raw, 0x3B6, "<B"), idle=uf(raw, 0x318, "<B"),
                tgt=uf(raw, 0x5F6), hand=uf(raw, 0x648), wp=uf(raw, 0x658), x=uf(raw, 0x384), y=uf(raw, 0x386),
                stamp=uf(raw, 0x358, "<i"), carry=uf(raw, 0x2C8))


def bld_view(raw):
    held = {g: bf(raw, 0x134 + 4 * g, "<i") for g in range(0, 25)}
    return dict(busy=bf(raw, 0xB2), out=bf(raw, 0x3C), c12c=bf(raw, 0x12C), c130=bf(raw, 0x130),
                held={g: v for g, v in held.items() if v}, s198=bf(raw, 0x198), s19c=bf(raw, 0x19C), s1a0=bf(raw, 0x1A0),
                asleep=bf(raw, 0x2AA, "<B"), worked=bf(raw, 0x28, "<I"), worker=bf(raw, 0x1B2), kind=bf(raw, 0xE6),
                x=bf(raw, 0x102), y=bf(raw, 0x104), c34=bf(raw, 0x34), c2ae=bf(raw, 0x2AE))


def at(series, tick):
    """The sample in force at tick (series: [(tick, raw)])."""
    ts = [t for t, _ in series]
    i = bisect.bisect_right(ts, tick) - 1
    return series[i][1] if i >= 0 else None


def joined(rec):
    """[(uid, [(tick, unit view, building view)])] per worker."""
    blds = rec["meta"]["blds"]
    out = {}
    for uid, ser in rec["unit"].items():
        rows = []
        for t, raw in ser:
            u = unit_view(raw)
            if u["wp"] not in rec["bld"]:
                continue
            b = at(rec["bld"][u["wp"]], t)
            if b is None:
                continue
            bv = bld_view(b)
            tk = blds.get(u["tgt"], (None,))[0]
            u["tkind"] = "wp" if u["tgt"] == u["wp"] else (STORES.get(tk) or (f"k{tk}" if tk is not None else f"?{u['tgt']}"))
            rows.append((t, u, bv))
        out[uid] = rows
    return out


def table(recs):
    stats = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
    for rec in recs:
        for uid, rows in joined(rec).items():
            for i, (t, u, b) in enumerate(rows):
                nt = rows[i + 1][0] if i + 1 < len(rows) else t
                dur = max(1, nt - t)
                key = (b["kind"], u["kind"], u["step"])
                s = stats[key]
                s["n"]["n"] += 1
                s["ticks"]["t"] += dur
                s["mov"][u["mov"]] += dur
                s["tgt"][u["tkind"]] += dur
                s["hand"][u["hand"]] += dur
                s["busy"][b["busy"]] += dur
                s["idle"][u["idle"]] += dur
                s["held"][tuple(sorted(b["held"].items()))] += dur
                s["out"][b["out"]] += dur
    for key in sorted(stats):
        s = stats[key]
        tot = s["ticks"]["t"]
        f = lambda c: " ".join(f"{k}:{100 * v // tot}" for k, v in c.most_common(4))
        print(f"bk{key[0]:>3} {PROC.get(key[0], '?'):10} uk{key[1]:>3} step{key[2]:>4} n{s['n']['n']:>5} t{tot:>6} | mov {f(s['mov'])} | tgt {f(s['tgt'])} | hand {f(s['hand'])} | busy {f(s['busy'])} | idle {f(s['idle'])} | held {f(s['held'])} | out {f(s['out'])}")


def sequences(rec, kind=None, limit=60):
    """Each worker's step changes in order: (tick, step, mov, tgt kind, hand, busy, held)."""
    for uid, rows in joined(rec).items():
        if kind and rows and rows[0][2]["kind"] != kind:
            continue
        ev, last = [], None
        for t, u, b in rows:
            k = (u["step"], u["mov"], u["tkind"], u["hand"], b["busy"], tuple(b["held"].items()), b["out"])
            if k != last:
                ev.append((t,) + k)
                last = k
        if rows:
            print(f"unit {uid} kind {rows[0][1]['kind']} wp {rows[0][1]['wp']} bk {rows[0][2]['kind']}")
            for e in ev[:limit]:
                print("   ", e)


if __name__ == "__main__":
    names = sys.argv[1:]
    recs = [load(n) for n in names]
    table(recs)
