"""Recipe per job from a v4_stage_rec-style recording: for each workshop worker, each job =
work start (shops: step 6 or 5 after F; fletcher: step 5/4) ... delivery. Input per job = the building's held
input just before work starts (+ the hand if it still holds one); output per job = the hand when the
delivery (shops step 8 / fletcher 7) starts; and the store `made` rise over the delivery.

    python3 -m mech.v4_phasecheck_recipe FILE... 
"""
import collections
import sys
from mech.v4_phasecheck_val import PROC, IN, OUT, load

WORK = {4: {4, 5}, 18: {5, 6}, 19: {5, 6}, 20: {5, 6}, 17: {5, 6}, 21: {5, 6}}
DELIV = {4: 7, 18: 8, 19: 8, 20: 8, 17: 8, 21: 8}
FETCH_HAND = {4: 2, 18: 3, 19: 3, 20: 3, 17: 3, 21: 3}


def main():
    jobs = collections.defaultdict(list)
    for p in sys.argv[1:]:
        d = load(p)
        snaps = [s for s in d["snaps"] if "workers" in s]
        tr = collections.defaultdict(list)
        for i, s in enumerate(snaps):
            det = {(x[0], x[1], x[2]): x for x in s["detail"]}
            for w in s["workers"]:
                if w[12] in PROC and w[1] in WORK:
                    key = (w[12], w[13], w[14])
                    x = det.get(key)
                    held = x[14] if x else {}
                    tr[(w[0],) + key + (w[1],)].append((i, w[10], w[9], held))
        for (u, bk, bx, by, uk), rows in tr.items():
            g = IN[bk]
            prev = None
            cur = None
            lastreal = None   # the last step not 109/0, and the snapshot before work
            for i, st, h, held in rows:
                if st in WORK[uk] and (lastreal is None or lastreal[1] not in WORK[uk]):
                    pre = prev[3].get(g, 0) if prev and g else 0
                    cur = {"tick": snaps[i]["tick"], "held_before": pre, "held_at": held.get(g, 0) if g else 0,
                           "make": None}
                if st == DELIV[uk] and cur is not None and (prev is None or prev[1] != st):
                    cur["out_hand"] = h
                    # the product made, judged by which output good rises over the next 1200 ticks
                    j1 = min(i + 150, len(snaps) - 1)
                    cur["make_in_hand_at_fetch"] = None
                    rise = {o: snaps[j1]["ledger"].get(o, {}).get("made", 0) - snaps[i]["ledger"].get(o, {}).get("made", 0) for o in OUT[bk]}
                    cur["rise"] = rise
                    jobs[(PROC[bk], p.rsplit("/", 1)[-1])].append(cur)
                    cur = None
                prev = (i, st, h, held)
                if st not in (109, 0):
                    lastreal = prev
    for k, v in sorted(jobs.items()):
        print(k, "jobs", len(v))
        print("   held input just before work start:", dict(collections.Counter(j["held_before"] for j in v)))
        print("   held input at the first work snapshot:", dict(collections.Counter(j["held_at"] for j in v)))
        print("   hand at delivery start:", dict(collections.Counter(j.get("out_hand") for j in v)), "sum", sum(j.get("out_hand", 0) for j in v))
        print("   (input at work, product that rose, hand out):", dict(collections.Counter(
            (j["held_at"], max(j["rise"], key=j["rise"].get) if j.get("rise") and max(j["rise"].values()) > 0 else None, j.get("out_hand")) for j in v)))
        print("   seq:", [(j["tick"], j["held_before"], j.get("out_hand")) for j in v][:30])


if __name__ == "__main__":
    main()
