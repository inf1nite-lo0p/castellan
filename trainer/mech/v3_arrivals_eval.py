"""Score the arrival counter's predictions on the games v3_arrivals_check saved (offline).

For each people change seen in the per-tick snapshots, the first clean reading of the counter
after the previous change (tick t0, R0) and the popularity readings are run forward with the rule
(no room model). Classes:
  free  - R crosses 4000 / 0 and the change comes on the predicted tick (arrival: crossing tick + 1
          in snapshot ticks; departure: crossing tick + 34)
  held  - R crossed 4000 earlier, the arrival came later and every reading in between read 4000
          (no room: the counter waits at 4000)
  heldD - a departure that waited at R = 0 because people were at 4 (not seen so far)
  miss  - anything else (printed)
  other - a people change no crossing explains (e.g. a unit died), printed

    python3 -m mech.v3_arrivals_eval FILE.json...
"""
import collections
import json
import sys

RATE2 = [-8, -6, -5, -4, -3, -3, -2, -2, -1, -1, 10, 12, 14, 16, 20, 24, 28, 32, 36, 40, 40]


def rate(P):
    return RATE2[max(0, min(20, P // 500))]


def ok_read(v, snaps):
    return str(v[0]) in snaps and v[5] and v[6] and 0 <= v[2] <= 4000 and (len(v) < 8 or v[0] == v[7])


def evaluate(d):
    snaps, polls = d["snaps"], d["polls"]
    clean = [v for v in polls if ok_read(v, snaps)]
    pt = {}
    for v in clean:
        if v[0] % 200 not in (0, 199):
            pt.setdefault(v[0] // 200, v[1])
    ticks = sorted(int(t) for t in snaps)
    events = [(b, snaps[str(b)][0] - snaps[str(a)][0]) for a, b in zip(ticks, ticks[1:]) if snaps[str(b)][0] != snaps[str(a)][0]]
    out = collections.Counter()
    bad = []
    for i, (e, dlt) in enumerate(events):
        prev = events[i - 1][0] if i else 0
        base = [v for v in clean if prev + 1 < v[0] < e - 1]
        if not base:
            out["no reading"] += 1
            continue
        t, R = base[0][0], base[0][2]
        u, cross, kind = t, None, None
        held = R >= 4000 and dlt > 0
        waited = False
        while u < e + 40 and kind != -1:
            u += 1
            P = pt.get(u // 200)
            if P is None:
                kind = "noP"
                break
            R += rate(P)
            if R >= 4000:
                if dlt < 0 or u + 1 < e:      # no arrival came then: no room, the counter waits at 4000
                    R = 4000
                    waited = True
                    continue
                cross, kind = u, +1
                break
            if R <= 0:
                cross, kind = u, -1
                break
        if kind == "noP":
            out["no popularity reading"] += 1
            continue
        if held:
            cross = t
        if kind == -1 and cross + 34 == e and dlt == -1 and base[0][2] < 4000 and not any(1 for v in clean if t < v[0] < cross and v[2] == 4000):
            out["free departure"] += 1
        elif kind == -1 and cross + 34 == e and dlt == -1:
            out["departure after waiting at 4000"] += 1
        elif False:
            out["free departure"] += 1
        elif kind == +1 and cross + 1 == e and dlt == 1 and not held and not waited:
            out["free arrival"] += 1
        elif kind == +1 and dlt == 1 and (held or waited):
            mid = [v[2] for v in clean if t < v[0] < e - 1 and v[2] >= 3960]
            if all(x == 4000 for x in mid):
                out["held arrival (R read 4000 throughout)"] += 1
            else:
                out["miss"] += 1
                bad.append(("held?", e, dlt, t, base[0][2], cross, mid[:6]))
        elif kind is None or (dlt < 0 and kind == +1) or (dlt == -1 and kind == -1 and cross + 34 > e):
            out["other (no crossing explains it)"] += 1
            bad.append(("other", e, dlt, t, base[0][2], cross, kind))
        else:
            out["miss"] += 1
            bad.append(("miss", e, dlt, t, base[0][2], cross, kind))
    return out, bad, len(events)


def main():
    total = collections.Counter()
    for f in sys.argv[1:]:
        d = json.load(open(f))
        out, bad, n = evaluate(d)
        total.update(out)
        print(f.split("/")[-1], n, "changes:", dict(out))
        for b in bad:
            print("    ", b)
    print("ALL", dict(total))


if __name__ == "__main__":
    main()
