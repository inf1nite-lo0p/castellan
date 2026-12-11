"""Pile caps for ale and flour (and the others for a check): a second and third stockpile beside the
first, a marketplace, then buy 20 lots (100) of each good in turn; read every pile record's
good (+0x1A0), held (+0x198) and cap (+0x19C)."""
import sys, time
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.lab import Lab
BLD, STRIDE = 0x01A49AD8, 0x32C
lab = Lab(int(sys.argv[1]))
goods = sys.argv[2:] or ["flour", "ale", "hops", "pitch", "wheat"]
steps = [(10, "build 77 209 335 near 20"), (20, "build 52 207 323 near 12"), (30, "build 52 207 323 near 14")]
steps += [(600 + 50 * i, f"market buy {g} 20") for i, g in enumerate(goods)]
run = lab.game(steps, until=1500, buildings_every=1500)
print("failed", [(f["cmd"], f["error"]) for f in run.failed])
b = run.at(1500)["buildings"]
piles = [r for r in b if r[1] == 1 and r[2] == 10]
names = {2: "wood", 3: "hops", 4: "stone", 6: "iron", 7: "pitch", 9: "wheat", 10: "bread", 11: "cheese", 12: "meat", 13: "apples", 14: "ale", 15: "gold", 16: "flour"}
for r in piles:
    a = BLD + r[0] * STRIDE
    g, held, cap = lab.a(f"peek i16 {a + 0x1A0} {a + 0x198} {a + 0x19C}")["values"]
    print("pile", r[0], (r[3], r[4]), "good", g, names.get(g, ""), "held", held, "cap", cap)
