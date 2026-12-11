"""Helpers for the population measurements (popularity, people, housing, taxes).

The real popularity is NOT `state.popularity` (block+0xD74 reads 0 in lab games): it is the i32 at
player block + 0xCE4 in 1/100 of a point (10000 = 100). Snapshots cannot carry raw memory, so
`poll_game` starts a lab game without waiting and polls `peek` (~27 ms a call) while it runs flat
out (~2,600 ticks/s while polled: one reading every ~70 ticks). `window` runs a game flat out to
tick T, then polls while it goes on at speed 50 (about one reading per tick) for W ticks.

CAUTION (measured): in this lab a game stops advancing about 7-9 s (wall clock) after `restart`,
whatever the speed (tick and frame counters freeze; commands still answer). So every measurement
must fit in a few seconds of game: restart a new game per window.
"""
import sys
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.lab import Lab, Run, LabError  # noqa: E402

PID = 12600
TICK = 0xD81614
STRIDE = 0x39F4


def block(player=1):
    return 0xD60000 + player * STRIDE


# name -> offset in a player's block (i32)
FIELDS = {
    "pop": 0xCE4,        # popularity x100 (found by diffing the block; see population.md)
    "pop990": 0x990,     # follows pop, see population.md
    "housing": 0x9A4,
    "people": 0x9A8,
    "gold": 0xE00 + 15 * 4,
    "tax": 0x944,
    "rations": 0x948,
    "f_food": 0x29D0, "f_tax": 0x2AB8, "f_crowd": 0x9B0, "f_rel": 0x2B70, "f_rations": 0x2ABC,
}


def peek_cmd(names, player=1):
    b = block(player)
    return "peek i32 %d " % TICK + " ".join(str(b + FIELDS[n]) for n in names)


def poll_game(lab, steps, until, names=("pop", "people", "housing", "gold"), speed=100000, start_fast=None,
              fast=100000, **kw):
    """Run a lab game and poll `names` every call while it runs. Returns (rows, Run):
    rows = {tick: {name: value}} (first value seen at each tick).
    start_fast: ticks before this run at `fast` speed (polled less finely), then `speed`."""
    st = list(steps)
    sp = speed
    if start_fast:
        sp = fast
        st.append((start_fast, f"speed {speed}"))
    lab.game(st, until=until, speed=sp, wait=False, **kw)
    cmd = peek_cmd(names)
    rows = {}
    t0 = time.time()
    while True:
        v = lab.a(cmd)["values"]
        t = v[0]
        if t not in rows:
            rows[t] = dict(zip(names, v[1:]))
        if t >= until:
            break
        if time.time() - t0 > 30:
            raise LabError("poll timeout (the game froze?)")
    while lab.a("plan")["pending"]:
        time.sleep(0.05)
    run = Run(lab.a("results 0 10000000")["results"])
    return rows, run


def window(lab, steps, T, W, names=("pop", "people", "housing", "gold"), **kw):
    """Run a game flat out to tick T (planned actions `steps`, snapshots as kw), then poll every
    call while it goes on at speed 50, until tick T + W or the game freezes. Returns (rows, Run)."""
    run = lab.game(steps, until=T, **kw)
    cmd = peek_cmd(names)
    rows = {}
    last, since = None, time.time()
    while True:
        v = lab.a(cmd)["values"]
        t = v[0]
        if t not in rows:
            rows[t] = dict(zip(names, v[1:]))
        if t >= T + W:
            break
        if t != last:
            last, since = t, time.time()
        elif time.time() - since > 1.0:
            break  # frozen
    return rows, run


def steps_of(rows, name):
    """[(tick, value, change)] where `name` changed between consecutive polled ticks."""
    out, prev = [], None
    for t in sorted(rows):
        v = rows[t][name]
        if prev is not None and v != prev[1]:
            out.append((t, v, v - prev[1], t - prev[0]))
        prev = (t, v)
    return out


def rgame(lab, steps, until, tries=4, stall=3.0, **kw):
    """lab.game that survives the lab's freezes: the game is started without waiting; if its tick
    stops moving for `stall` s before the plan is done, it is restarted (games are deterministic,
    so a retry gives the same game)."""
    for attempt in range(tries):
        lab.game(steps, until=until, wait=False, **kw)
        last, since = -1, time.time()
        while True:
            p = lab.a("plan")
            if not p["pending"]:
                return Run(lab.a("results 0 10000000")["results"])
            t = lab.a("peek i32 %d" % TICK)["values"][0]
            if t != last:
                last, since = t, time.time()
            elif time.time() - since > stall:
                print(f"  (game froze at tick {t}; retry {attempt + 1})", flush=True)
                lab.stop()
                break
            time.sleep(0.1)
    raise LabError("the game kept freezing")
