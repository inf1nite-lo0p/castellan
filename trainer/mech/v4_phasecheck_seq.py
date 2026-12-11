"""Print one worker's step sequence (runs) in a recording with hand, input stock and building held.
    python3 -m mech.v4_phasecheck_seq FILE UID T0 T1
"""
import sys
from mech.v4_phasecheck_val import PROC, IN, OUT, load


def main():
    d = load(sys.argv[1])
    uid, t0, t1 = int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
    prev = None
    for s in d["snaps"]:
        if not (t0 <= s["tick"] <= t1) or "workers" not in s:
            continue
        for w in s["workers"]:
            if w[0] == uid and w[12] in PROC:
                bk = w[12]
                held = next((x[14] for x in s["detail"] if (x[0], x[1], x[2]) == (bk, w[13], w[14])), None)
                dl = next((x[12:14] for x in s["detail"] if (x[0], x[1], x[2]) == (bk, w[13], w[14])), None)
                st = s["state"]["stock"]
                made = {g: s["ledger"].get(g, {}).get("made", 0) for g in OUT[bk]}
                row = (w[1], w[10], w[9], w[6], (w[2], w[3]), IN[bk] and st.get(IN[bk]), held, dl, made)
                if row[:4] != (prev or (None,) * 4)[:4] or row[6] != prev[6]:
                    print(s["tick"], "kind", w[1], "step", w[10], "hand", w[9], "target", w[6], "at", (w[2], w[3]), "input", row[5], "held", held, "deliv/trips", dl, "made", made)
                prev = row


if __name__ == "__main__":
    main()
