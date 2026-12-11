"""Step 3 taxes: look for a running tax amount in memory. A game at tax 11 from tick 801 with
hovels being filled; saves at 1199, 1200, 1201, 1400; savediff between them.
    SHC_DATA=... python3 -m mech.v3_tax_find PID"""
import sys, json
from mech.lab import Lab

def main():
    lab = Lab(int(sys.argv[1]))
    steps = [(801, "tax 11")] + [(950 + i, f"build 54 {209 + 4 * i} 325") for i in range(3)]
    steps += [(1199, "save 0"), (1200, "save 1"), (1201, "save 2"), (1400, "save 3")]
    run = lab.game(steps, until=1450, every=50)
    print([r for r in run.failed])
    for t in (1150, 1200, 1250, 1400):
        s = run.at(t)["state"]; print(t, s["people"], s["stock"]["gold"], s.get("tax"))
    print(lab.a("saved"))
    for a, b in ((0, 1), (1, 2), (1, 3)):
        r = lab.a(f"savediff {a} 400 {b}")
        json.dump(r, open(f"/tmp/claude-1000/s/882669978045/scratchpad/v3_diff_{a}{b}.json", "w"))
        print(a, b, json.dumps(r)[:3000])

if __name__ == "__main__":
    main()
