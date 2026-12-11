"""The game's own troop tables, read from Stronghold Crusader.exe (v1.1) on disk (atlas/mechanics/troops.md).

    python3 -m mech.troops_tables [EXE]

Prints, per recruitable unit type: the gold cost the recruit check reads, the gold the recruit
itself takes (hard-coded per type in 0x527E00 for the non-barracks types, read here from the
instructions), and for barracks types the four goods it needs (-1 = a horse).
The same tables are in the running game's memory at the same addresses (they are in .data and
never written), so the agent can `peek` them instead.
"""
import struct
import sys

_L = __import__("shcbot.local", fromlist=["x"])
EXE = _L.wsl(_L.need("SHC_GAME_DIR")) + "/Stronghold Crusader.exe"

BARRACKS_GOLD = 0x652598      # i32 per unit type: barracks troops 22..28 (0x463BD0, 0x527B10)
OTHER_GOLD = 0x652500         # i32 per unit type: the merc post check's table (0x463F10)
BARRACKS_GOODS = 0x683CD4     # 4 x i32 per type, (type - 22) * 16: goods taken, 0 none, -1 a horse
NAMES = {22: "archer", 23: "crossbowman", 24: "spearman", 25: "pikeman", 26: "maceman",
         27: "swordsman", 28: "knight", 29: "ladderman", 30: "engineer", 5: "tunneler",
         37: "black monk", 70: "Arabian archer", 71: "slave", 72: "slinger", 73: "assassin",
         74: "horse archer", 75: "Arabian swordsman", 76: "fire thrower"}
GOODS = {17: "bow", 18: "crossbow", 19: "spear", 20: "pike", 21: "mace", 22: "sword",
         23: "leather armour", 24: "metal armour", -1: "horse"}
# The gold the recruit takes for non-barracks types: 0x527E00's `cmp eax, TYPE; ...; mov ebx, GOLD`.
TAKE_SITE = 0x527E0A


def main():
    d = open(sys.argv[1] if len(sys.argv) > 1 else EXE, "rb").read()
    pe = struct.unpack_from("<I", d, 0x3C)[0]
    n, opt = struct.unpack_from("<H", d, pe + 6)[0], struct.unpack_from("<H", d, pe + 20)[0]
    secs = []
    for i in range(n):
        o = pe + 24 + opt + 40 * i
        vs, va, rs, ro = struct.unpack_from("<IIII", d, o + 8)
        secs.append((0x400000 + va, rs, ro))

    def off(a):
        return next(ro + a - va for va, rs, ro in secs if va <= a < va + rs)

    def i32(a):
        return struct.unpack_from("<i", d, off(a))[0]

    # walk 0x527E00's compare chain: 3D/83 F8 = cmp eax, imm; BB = mov ebx, imm32
    take, p, cur = {}, off(TAKE_SITE), None
    end = p + 0x90
    while p < end:
        if d[p] == 0x83 and d[p + 1] == 0xF8:
            cur, p = d[p + 2], p + 3
        elif d[p] == 0x3D:
            cur, p = struct.unpack_from("<i", d, p + 1)[0], p + 5
        elif d[p] == 0xBB and cur is not None:
            take[cur], p = struct.unpack_from("<i", d, p + 1)[0], p + 5
        elif d[p] == 0x8B and d[p + 1] == 0xD8 and cur is not None:     # mov ebx, eax (type 30)
            take[cur], p = cur, p + 2
        else:
            p += 1
    print("type  name                check_gold  takes_gold  goods")
    for t in range(22, 29):
        goods = [i32(BARRACKS_GOODS + (t - 22) * 16 + 4 * k) for k in range(4)]
        print(f"{t:4}  {NAMES[t]:18}  {i32(BARRACKS_GOLD + 4 * t):10}  {i32(BARRACKS_GOLD + 4 * t):10}  "
              + ", ".join(GOODS[g] for g in goods if g))
    for t in [30, 29, 5, 37, 70, 71, 72, 73, 74, 75, 76]:
        chk = i32(OTHER_GOLD + 4 * t) if t >= 70 else None
        print(f"{t:4}  {NAMES[t]:18}  {str(chk) if chk is not None else '-':>10}  {take.get(t, '?'):>10}")


if __name__ == "__main__":
    main()
