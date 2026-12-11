"""Which empty building gets the next free peasant? One building of each kind of workplace is
built and put to sleep; when the town's peasants are all waiting at the campfire, every kind is
woken at once, with fewer peasants than jobs. Read: which jobs the next staffing checks fill.
Repeated with the buildings placed in other orders and with more housing (so more peasants).

    python3 -m mech.assign_order PID [HOVELS=0] [ORDER=listed|back|mixed]
"""
import random
import sys
from mech.lab import Lab, Run

# (type, x, y): places his own games use; each is placed there or on the nearest free tile.
SITES = [(51, 128, 264), (56, 169, 330), (90, 171, 324), (72, 163, 351), (70, 187, 375), (71, 199, 375),
         (73, 223, 351), (78, 192, 334), (74, 216, 330), (75, 169, 341), (76, 194, 347), (50, 132, 262),
         (82, 210, 326), (83, 141, 326), (84, 195, 314), (85, 190, 342), (92, 197, 361), (93, 110, 225),
         (95, 104, 225), (55, 189, 324)]
NAMES = {51: "woodcutter", 56: "quarry", 90: "iron mine", 72: "apple orchard", 70: "wheat farm", 71: "hops farm",
         78: "hunter", 74: "mill", 75: "bakery", 76: "brewery", 50: "fletcher", 82: "poleturner", 83: "blacksmith",
         92: "inn", 93: "apothecary", 95: "chapel", 55: "ox tether", 73: "dairy farm", 84: "armourer", 85: "tanner"}
HOVELS = [(54, 97, 218), (54, 104, 236), (54, 97, 228), (54, 112, 236)]
WAKE, UNTIL = 1450, 2400


def one(lab, order, hovels, label):
    steps = [(20, "build 52 204 330"), (25, "build 77 132 270 near 10"), (150, "market buy wood 40")]
    steps += [(160 + i, f"build {t} {x} {y} near 12") for i, (t, x, y) in enumerate(HOVELS[:hovels])]
    steps += [(170 + i, f"build {t} {x} {y} near 12") for i, (t, x, y) in enumerate(order)]
    steps += [(280 + k % 10, f"sleep {k} on") for k in range(2, 41)]            # every kind of workplace, before the first check
    steps += [(WAKE + k % 10, f"sleep {k} off") for k in range(2, 41)]
    steps += [(t, "snapshot timeline campfire") for t in (WAKE - 10, UNTIL)]
    lab.game(steps, until=UNTIL, every=100, wait=True)
    run = Run(lab.a("results 0 10000000")["results"])
    bad = [(r["cmd"], str(r.get("error"))[:60]) for r in run.failed if not r["cmd"].startswith("sleep")]
    before, end = run.at(WAKE - 10), run.at(UNTIL)
    rows = [r for r in end["timeline"]["rows"] if r[0] in NAMES]
    place = {t: i for i, (t, x, y) in enumerate(order)}
    print(f"== {label}, {hovels} hovels: could not do {bad}")
    print(f"   before the wake (tick {WAKE - 10}): people {before['state']['people']}, idle {before['campfire'].get('idle')}, already staffed {[NAMES[r[0]] for r in before['timeline']['rows'] if r[0] in NAMES and r[7]]}")
    for r in sorted(rows, key=lambda r: (r[7] or 10**9, place.get(r[0], 99))):
        print(f"   assigned {r[7] or '-':>5}  {NAMES[r[0]]:14s} stands {r[6]:4d}  placed no. {place.get(r[0], '?'):2}  at {r[2]},{r[3]}")
    print(f"   at the end: people {end['state']['people']}, idle {end['campfire'].get('idle')}, open jobs {end['campfire'].get('open')}")


if __name__ == "__main__":
    lab = Lab(int(sys.argv[1]))
    hovels = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    how = sys.argv[3] if len(sys.argv) > 3 else "listed"
    order = SITES[:] if how == "listed" else SITES[::-1]
    if how == "mixed":
        random.Random(3).shuffle(order)
    one(lab, order, hovels, how)
