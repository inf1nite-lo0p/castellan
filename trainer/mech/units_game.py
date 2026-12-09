"""units_game: start a controlled lab game for the unit-record study, then record it live.

    python3 -m mech.units_game PID SETUP UNTIL OUT.pkl [--slow TICK] [--seed N]

SETUP:
  producers  3 woodcutters (different distances), quarry + ox tether, iron mine, dairy farm, apple orchard,
             wheat farm, hops farm, granary, hovels, 2 extra stockpiles. Starting goods other than wood and
             gold zeroed except bread (people need food to stay). Nobody takes materials out of the stockpile
             after the builds, so the stockpile changes are exactly what workers bring.
  chain      the producers plus a mill, a bakery and a brewery: workers who also TAKE goods out of stores.
  arms       3 woodcutters, an armoury, fletcher, poleturner, blacksmith, armorer and a brewery, with iron,
             hops and wood given through `pending` at tick 700.

The game runs flat out until --slow (default 1200: after the builds are paid and the starting wood has
arrived), then at speed 20 (about 20 ticks a second) so that the recorder (mech/units_record.py) sees the
unit table every 1-3 ticks. The game is the lab's (mech/lab.py): Aw-Lub, 3k deathmatch, seed 1181.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.units_record import record  # noqa: E402

PRODUCERS = [
    (52, 209, 325), (52, 204, 330),             # stockpile builds: 8 more piles
    (54, 190, 330), (54, 185, 330), (54, 180, 330),  # hovels
    (80, 212, 336),                              # granary
    (51, 266, 266), (51, 257, 279), (51, 235, 278),  # woodcutters (trees are ~60-70 tiles away)
    (56, 171, 331), (55, 180, 336),              # quarry + ox tether
    (90, 172, 323),                              # iron mine
    (73, 211, 363),                              # dairy farm
    (72, 199, 351),                              # apple orchard
    (70, 187, 351),                              # wheat farm
    (71, 175, 363),                              # hops farm
]
CHAIN = PRODUCERS + [(74, 218, 322), (75, 222, 322), (76, 226, 322)]  # mill, bakery, brewery
# workshops: fletcher, poleturner, blacksmith, armorer (weapons go to the armoury), brewery; their inputs
# (wood, iron, hops) come from the start's wood and from `pending` (GIVE), so no farms are needed.
ARMS = PRODUCERS[:9] + [(81, 226, 344), (50, 218, 314), (82, 223, 314), (83, 228, 314), (84, 233, 314),
                        (76, 238, 314)]
SETUPS = {"producers": PRODUCERS, "chain": CHAIN, "arms": ARMS}
GIVE = {"arms": [(700, "pending 1 iron 40"), (700, "pending 1 hops 30"), (700, "pending 1 wood 200")]}


def steps(setup):
    st = [(1, f"pending 1 {g} 0") for g in ("hops", "stone", "iron", "pitch", "wheat", "ale")]
    st.append((1, "pending 1 wood 230"))
    for i, (ty, x, y) in enumerate(SETUPS[setup]):
        st.append((150 + 30 * i, f"build {ty} {x} {y}"))
    st.append((900, "rations 2"))
    st += GIVE.get(setup, [])
    return st


def start(pid, setup, until, slow=1200, seed=1181):
    lab = Lab(pid)
    lab.stop()
    lab.game(steps(setup) + [(slow, "speed 20")], until=until, speed=100_000, seed=seed, wait=False)
    return lab


if __name__ == "__main__":
    a = sys.argv
    pid, setup, until, out = int(a[1]), a[2], int(a[3]), a[4]
    slow = int(a[a.index("--slow") + 1]) if "--slow" in a else 1200
    seed = int(a[a.index("--seed") + 1]) if "--seed" in a else 1181
    lab = start(pid, setup, until, slow, seed)
    import time
    while lab.a("state")["tick"] < slow:
        time.sleep(0.2)
    s = record(pid, 10 ** 6, out, until=until)
    res = lab.a("results 0 100000")["results"]
    bad = [r for r in res if not r["ok"]]
    print(len(s), "samples", s[0][0], "..", s[-1][0], "failed actions:", bad)
    lab.a("speed 100000")      # let it run on fast, then idle
