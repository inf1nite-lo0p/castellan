"""econ9's chain inputs (arrival counter, worker phases, stages, hands) against a replayed game.

    python -m mech.chain_check PID PLAN.json

Replays a recorded plan with the econ9 list watched at every decision and a snapshot beside
each, then checks the new inputs against figures the game gives by other routes:
- arrival_counter: between two decisions with the same popularity band and no arrival or
  departure, it moves by 50 ticks of the band's rate (population.md, v3_arrivals.md);
- phase_work:T: against the building records' own working flag (snapshot detail);
- every phase share is within 0..1 and a type's shares sum to at most 1;
- stage and hand figures are seen above zero in a game that has the buildings.
"""
import json
import os
import sys
import tempfile
import time

from mech.input_checks import setup
from shctrain import evaluator as E, policy_play as PP, rl

RATE2 = [-8, -6, -5, -4, -3, -3, -2, -2, -1, -1, 10, 12, 14, 16, 20, 24, 28, 32, 36, 40, 40]
KIND = {74: 34, 75: 17, 76: 18, 50: 12, 82: 14, 83: 13, 84: 15, 85: 16}


def main(pid, path):
    w = E.Window(pid)
    names = setup(w, True)["obs"]
    plan = json.load(open(path))
    w.raw, w.seed = plan["raw"], plan["seed"]
    rec = os.path.join(tempfile.mkdtemp(prefix="chain-check-"), "game.rec")
    for c in ("policy off", "quit", "lobby", f"setup raw {w.raw}", f"seed {w.seed}", "plan clear", f"policy watch {PP.winpath(rec)}", "at 1 speed 100000"):
        w.a(c)
    ticks = list(range(50, 24001, 50))
    w.many([f"at {s['tick']} {s['cmd']}" for s in plan["steps"]] + [f"at {t} snapshot detail" for t in ticks] + ["at 24000 speed 20"])
    w.a("restart nowait")
    t0 = time.time()
    while w.a("state").get("tick", 0) < 24000:
        if time.time() - t0 > 400:
            raise RuntimeError("the game did not reach its end")
        time.sleep(0.5)
    res = w.a("results 0 100000")["results"]
    w.a("policy watch off")
    w.a("quit")
    snaps = {r["tick"]: r["reply"] for r in res if r["cmd"].startswith("snapshot") and r["ok"]}
    _, g = rl.game(rec)
    rows = {int(t): g["obs"][i] for i, t in enumerate(g["tick"])}
    T = sorted(t for t in rows if t in snaps)
    at = lambda t, n: float(rows[t][names.index(n)])
    ok = True

    def say(name, good, note=""):
        nonlocal ok
        ok &= bool(good)
        print(("pass  " if good else "FAIL  ") + name + (f"  ({note})" if note else ""))

    # The arrival counter.
    pop = lambda t: snaps[t]["popularity"]
    exact = lambda t: round(at(t, "popularity") * 100) * 100   # (points, as 1/100 points)
    people = lambda t: snaps[t]["state"]["people"]
    hit = miss = 0
    for a, b in zip(T, T[1:]):
        if b - a != 50 or people(a) != people(b) or exact(a) // 500 != exact(b) // 500 or (a // 200) != ((b - 1) // 200):
            continue
        ca, cb = round(at(a, "arrival_counter") * 2000), round(at(b, "arrival_counter") * 2000)
        if abs(ca) >= 2000 or abs(cb) >= 2000 or (ca == cb and ca > 1800) or (ca < -1500 and cb > ca):
            continue   # (at a limit, held just under it for want of room, or a departure: back to rest)
        want = RATE2[min(int(exact(a)) // 500, 20)] * 50
        if cb - ca == want:
            hit += 1
        else:
            miss += 1
            if miss <= 12:
                print("   miss", a, b, ca, cb, want, exact(a), exact(b), people(a))
    say("arrival_counter moves by 50 ticks of its popularity band's rate between quiet decisions", hit >= 25 and miss <= hit * 0.03, f"{hit} of {hit + miss}")
    vals = [at(t, "arrival_counter") for t in T]
    say("arrival_counter stays within -1..1 and is seen on both sides of 0 or at rest", min(vals) >= -1 and max(vals) <= 1 and max(vals) > 0, f"{min(vals):.2f}..{max(vals):.2f}")

    # Taxes and bribes built up this month.
    for n in ("tax_accrued", "bribe_accrued"):
        v = {t: at(t, n) for t in T}
        moved = [(a, b) for a, b in zip(T, T[1:]) if b - a == 50 and v[a] != v[b]]
        off = [(a, b) for a, b in moved if (b // 200) == (a // 200) and a % 200 != 0]
        say(f"{n} changes only over a quarter tick (every 200)", not off, f"{len(moved)} changes, {len(off)} elsewhere {off[:3]}")
        pay = [t for t in T if t % 800 == 0 and t - 50 in v]
        say(f"{n} is 0 at every pay day's decision", all(v[t] == 0 for t in pay), f"{len(pay)} pay days, highest before one {max((v[t - 50] for t in pay), default=0):.3f}")
    same = sum(abs(at(t, "tax_in_force") - at(t, "tax")) < 1e-4 for t in T)
    # (Before the first tax order the game applies level 3, no tax, though the slider reads 0.)
    first = min((x["tick"] for x in plan["steps"] if x["cmd"].startswith("tax")), default=10**9)
    early, late = [t for t in T if t <= first], [t for t in T if t > first + 50]
    say("tax_in_force is level 3 (no tax) until the first tax order", all(round(at(t, "tax_in_force") * 11) == 3 for t in early), f"{len(early)} decisions")
    same = sum(abs(at(t, "tax_in_force") - at(t, "tax")) < 1e-4 for t in late)
    say("tax_in_force is the level he set, after it", same >= 0.97 * len(late), f"{same} of {len(late)}; levels seen {sorted({round(at(t, 'tax_in_force') * 11) for t in late})}")
    say("some tax or bribe was built up in this game", any(at(t, "tax_accrued") > 0 or at(t, "bribe_accrued") > 0 for t in T))

    # Phases.
    for ty, kind in KIND.items():
        ph = [n for n in names if n.startswith("phase_") and n.endswith(f":{ty}")]
        if not ph:
            continue
        sums = [sum(at(t, n) for n in ph) for t in T]
        seen = sum(s > 0 for s in sums)
        say(f"type {ty}: its phase shares are within 0..1 and sum to at most 1", all(0 <= at(t, n) <= 1 for t in T for n in ph) and max(sums) <= 1.0001, f"some phase at {seen} of {len(T)} decisions")
        if kind == 34 or not seen:
            continue
        agree = n = 0
        for t in T:
            mine = [d for d in snaps[t]["detail"] if d[0] == kind]
            if not mine:
                continue
            flag = sum(1 for d in mine if d[5]) / len(mine)
            n += 1
            agree += abs(flag - at(t, f"phase_work:{ty}")) < 1e-4
        say(f"type {ty}: phase_work is the share of its buildings with the working flag", n > 0 and agree >= 0.9 * n, f"{agree} of {n}")

    # Stages and hands: seen when their buildings stand.
    has = lambda kind: any(d[0] == kind for t in T for d in snaps[t]["detail"])
    for n, kind in (("logs_at_huts", 3), ("pieces_at_huts", 3), ("in_hands:wood", 3), ("blocks_at_quarries", 20), ("blocks_at_tethers", 4), ("blocks_to_tethers", 4),
                    ("in_hands:stone_loads", 4), ("iron_at_mines", 5), ("in_hands:iron", 5), ("in_hands:apples", 32), ("in_hands:bread", 17), ("in_hands:wheat", 30)):
        if has(kind):
            share = sum(at(t, n) > 0 for t in T) / len(T)
            say(f"{n} is above 0 at some decisions of a game with the building", share > 0, f"{share:.0%} of decisions, highest {max(at(t, n) for t in T):.3f}")
    print("all checks pass" if ok else "some checks FAIL")
    return ok


if __name__ == "__main__":
    sys.exit(0 if main(int(sys.argv[1]), sys.argv[2]) else 1)
