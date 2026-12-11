"""Shared bits of the troop measurements (atlas/mechanics/troops.md)."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from shcbot import man  # noqa: E402

PLAYER = 1
BLOCK = 0xD60000 + PLAYER * 0x39F4      # the player block (stride 0x39F4)
IDLE = BLOCK + 0x9BC                    # i32: peasants at the campfire
RECRUITING = BLOCK + 0x9C0              # i32: see troops.md
IN_TRANSIT = BLOCK + 0x4234             # i32: recruits on their way (peasant not yet turned)
TROOPS = BLOCK + 0xE6C                  # i32: live troops
HORSES = BLOCK + 0x2B82                 # u16: horses free in the player's stables
BARRACKS = BLOCK + 0xA8C                # i32: building id the barracks recruits go to (0: none)
MERC_POST = BLOCK + 0xB7C               # i32: same for the mercenary post
TROOP_CAP = 0xD83A94                    # i32: the most troops a player may have (1160 seen)
FAIL = 0x177F860                        # i32: why the last recruit failed (0 none, 1 gold, 2 goods, 3 peasant, 4 horse)
FAIL_GOOD = 0x177F864                   # i32: the good that was missing when FAIL is 2
NORUSH_LEFT = 0xD83AAC
BUILDINGS, BSTRIDE = 0x1A49AD8, 0x32C
STABLE_HORSES, STABLE_TAKEN = 0x2AB, 0x2BB   # u8 in a stable's record: horses there, horses promised to knights


def agent(pid):
    def a(cmd, timeout=120):
        r = man.call(f"agent {pid} {cmd}", timeout)
        if not r.get("ok"):
            raise RuntimeError(f"{cmd!r}: {r.get('error', r)}")
        return r
    return a


def counters(a):
    """The recruit conditions as the game keeps them, for the local player."""
    v = a(f"peek i32 {IDLE} {RECRUITING} {IN_TRANSIT} {TROOPS} {TROOP_CAP} {FAIL} {FAIL_GOOD} {BARRACKS} {MERC_POST}")["values"]
    h = a(f"peek u16 {HORSES}")["values"][0]
    keys = ["idle", "recruiting", "in_transit", "troops", "troop_cap", "fail", "fail_good", "barracks", "merc_post"]
    return {**dict(zip(keys, v)), "horses": h}


def stable(a, bid):
    b = BUILDINGS + bid * BSTRIDE
    here, taken = a(f"peek u8 {b + STABLE_HORSES} {b + STABLE_TAKEN}")["values"]
    return {"horses": here, "taken": taken, "free": here - taken}
