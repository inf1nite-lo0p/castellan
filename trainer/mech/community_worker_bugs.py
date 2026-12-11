"""Vanilla worker bugs (UCP's list, inputs-audit-shc-community.md 2.5), on one window.
baker: a bakery with no flour anywhere: does its baker vanish?
fletcher: fletcher + armoury: after leaving a weapon at the armoury, where does he go next?
apple: orchard alone vs orchard with a hovel at its top-left corner: apples delivered."""
import sys, json, math
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.lab import Lab
lab = Lab(int(sys.argv[1])); what = sys.argv[2]
out = {}
def builds(run):
    return [r for r in run.snaps[-1].get("buildings", []) if r[1] == 1]
if what.startswith("baker"):
    st = [(10, "build 80 194 346 near 10"), (20, "build 75 215 330 near 15")]
    if what == "baker_some":        # some flour, then none: a marketplace, one lot of 5 flour
        st += [(30, "build 77 209 335 near 20"), (600, "market buy flour 1")]
    run = lab.game(st, until=8000, units_every=200, buildings_every=8000)
    for s in run.snaps:
        if "units" in s:
            n = sum(1 for u in s["units"] if u[1] == 1 and u[2] == 16)
            out.setdefault("bakers", []).append((s["tick"], n, s["state"]["people"]))
    out["bakery"] = [r for r in builds(run) if r[2] == 17]
    out["failed"] = [(f["cmd"], f["error"]) for f in run.failed]
    print(json.dumps(out))
elif what == "fletcher":
    run = lab.game([(10, "build 50 209 328 near 20"), (20, "build 81 215 318 near 20")], until=7000, units_every=20, buildings_every=7000)
    b = builds(run)
    places = {k: [(r[3], r[4]) for r in b if r[2] == k] for k in (12, 11, 10)}
    print("fletcher", places[12], "armoury", places[11], "piles", places[10][:2], "failed", [(f["cmd"], f["error"]) for f in run.failed])
    def near(x, y):
        best = None
        for name, k in (("workshop", 12), ("armoury", 11), ("stockpile", 10)):
            for (bx, by) in places[k]:
                d = max(abs(x - bx - 1), abs(y - by - 1))
                if best is None or d < best[1]:
                    best = (name, d)
        return best
    seq = []
    for s in run.snaps:
        for u in s.get("units", []):
            if u[1] == 1 and u[2] == 4:
                n, d = near(u[3], u[4])
                if d <= 4 and (not seq or seq[-1][1] != n):
                    seq.append((s["tick"], n))
    print("fletcher at (within 4 tiles), in order:", seq)
elif what.startswith("apple"):
    # orchard on the oasis patch (187,363) (food.md: the anchor is the patch corner); a hovel (4x4)
    # touching its north edge, its west edge, or its north-west corner
    extra = {"apple": [], "apple_n": [(30, "build 54 187 359")], "apple_w": [(30, "build 54 183 363")],
             "apple_nw": [(30, "build 54 183 359")], "apple_e": [(30, "build 54 198 363")], "apple_s": [(30, "build 54 187 374")], "apple_n3": [(30, "build 54 190 359")], "apple_n6": [(30, "build 54 193 359")], "apple_g3": [(30, "build 80 190 359")]}[what]
    st = [(10, "build 80 194 346 near 10"), (20, "build 72 187 363")] + extra
    run = lab.game(st, until=12000, every=1000, buildings_every=12000)
    b = builds(run)
    print(what, "orchard", [(r[3], r[4]) for r in b if r[2] == 32], "hovels", [(r[3], r[4]) for r in b if r[2] == 1],
          "apples", run.changes("apples"), "failed", [(f["cmd"], f["error"]) for f in run.failed], flush=True)
