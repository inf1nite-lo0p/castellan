"""Do his inputs say what their names say? Each check plays a small situation in a game window,
reads the inputs the way the player gets them (the agent's own record of each decision: teacher
mode, `policy watch`), and compares them with figures read straight from the game at the same
tick (`snapshot`). docs/econ9-plan.md, step 0.

    python -m mech.input_checks PID            the checks on econ9's list (`policy econ9 on`)
    python -m mech.input_checks PID --legacy   the same checks on econ8's list: the ones that
                                               list was wrong about fail, which is the point

Two games are played: a lab town (two inns with bought ale, dairy farms and a tanner) and, when
PLAN is given (a replay file, `--plan`), that game with its own town (for a score above 300
people). The window must hold the agent build that has `policy econ9`.
"""
import argparse
import json
import math
import os
import sys
import tempfile
import time

import numpy as np

from shctrain import evaluator as E
from shctrain import policy_play as PP
from shctrain import rl
from shctrain.space import Space

HUMAN_GOLD, ENOUGH = 13017.0, 300.0


def slog(x, cap):
    v = math.log1p(abs(x)) / math.log1p(cap)
    return -v if x < 0 else v


def setup(w, econ9):
    # econ8's own switches, with econ9's list on or off.
    PP.setup(w, Space(), every=50, home=100, high=(54, 77), layout=True, wealth=True, info=True, hands=True, layout_every=0, ground=True, econ9=econ9)
    return w.a("policy spec")


def play(w, lines, end, ticks):
    """Play `lines` (planned commands) with teacher mode on; {tick: (inputs, snapshot)} at `ticks`."""
    rec = os.path.join(tempfile.mkdtemp(prefix="input-checks-"), "game.rec")
    for c in ("policy off", "quit", "lobby", f"setup raw {w.raw}", f"seed {w.seed}", "plan clear", f"policy watch {PP.winpath(rec)}", "at 1 speed 100000"):
        w.a(c)
    w.many([f"at {t} {c}" for t, c in lines] + [f"at {t} snapshot detail buildings campfire" for t in ticks] + [f"at {end} speed 20"])
    w.a("restart nowait")
    t0 = time.time()
    while w.a("state").get("tick", 0) < end:
        if time.time() - t0 > 300:
            raise RuntimeError("the game did not reach its end")
        time.sleep(0.5)
    res = w.a("results 0 100000")["results"]
    w.a("policy watch off")
    w.a("quit")
    snaps = {r["tick"]: r["reply"] for r in res if r["cmd"].startswith("snapshot") and r["ok"]}
    refused = [(r["tick"], r["cmd"], r.get("error")) for r in res if not r["ok"]]
    _, g = rl.game(rec)
    rows = {int(t): g["obs"][i] for i, t in enumerate(g["tick"])}
    return {t: (rows[t], snaps[t]) for t in ticks if t in rows and t in snaps}, refused


class Report:
    def __init__(self):
        self.rows = []

    def check(self, name, pairs, tol=1e-4, need=1):
        """pairs: (tick, input value, value from the game). `need`: the least pairs for a verdict."""
        pairs = [p for p in pairs if p[1] is not None]
        bad = [p for p in pairs if abs(p[1] - p[2]) > tol]
        verdict = "NOT SEEN" if len(pairs) < need else "FAIL" if bad else "pass"
        self.rows.append((name, verdict, len(pairs), bad[:3]))

    def say(self, name, ok, note=""):
        self.rows.append((name, "pass" if ok else "FAIL", 1, [note] if note and not ok else []))

    def show(self):
        for name, verdict, n, bad in self.rows:
            print(f"{verdict:8s} {name}  ({n} readings)" + ("".join(f"\n           {b}" for b in bad)))
        # (A check that saw no reading has checked nothing: it fails the run.)
        return all(v == "pass" for _, v, _, _ in self.rows)


def lab(w, names, rep):
    at = lambda row, n: float(row[names.index(n)]) if n in names else None
    lines = [(1, "norush 24000"), (1, "families off"), (50, "build 52 204 320"), (60, "build 80 190 330 near 20"), (70, "build 81 196 322 near 20"),
             (80, "build 77 212 312 near 20"), (90, "build 73 180 350 near 30"), (100, "build 73 185 355 near 30"), (110, "build 85 200 328 near 20"),
             (120, "build 54 215 320 near 20"), (130, "build 54 219 324 near 20"), (140, "build 92 208 334 near 20"), (150, "build 92 214 338 near 20"),
             # (A woodcutter's hut on the west plateau, where no peasant comes: a cut-off, stuck job.)
             (160, "build 51 116 258"),
             (400, "market buy ale 5"), (2000, "market buy ale 20"), (7000, "sleep 22 on"), (9000, "sleep 22 off")]
    ticks = list(range(500, 12001, 500))
    got, refused = play(w, lines, 12000, ticks)
    rep.say("lab game: every planned step ran", not refused, str(refused[:3]))
    T = sorted(got)
    inns = lambda s: [d for d in s["detail"] if d[0] == 22]
    serving = lambda s: [d for d in inns(s) if not d[7] and d[3] > 0]
    pop = lambda s: s["popularity"]
    rep.say("lab game: ale coverage rose above 0 at some reading (else the ale checks say nothing)", any(pop(got[t][1])["ale_coverage"] > 0 for t in T))
    rep.check("ale_cover is the game's ale coverage / 100", [(t, at(got[t][0], "ale_cover"), pop(got[t][1])["ale_coverage"] / 100) for t in T])
    step = lambda c: next((x - c for x in (25, 50, 75, 100) if c < x), 0) / 25
    rep.check("ale_to_step is the points to the next step of 25, / 25", [(t, at(got[t][0], "ale_to_step"), step(pop(got[t][1])["ale_coverage"])) for t in T])
    rep.check("inns_all counts his inns", [(t, at(got[t][0], "inns_all"), slog(len(inns(got[t][1])), 20)) for t in T])
    rep.check("inns_serving is the game's count of serving inns", [(t, at(got[t][0], "inns_serving"), slog(pop(got[t][1])["inns_serving"], 20)) for t in T])
    dry = lambda s: sum(d[9] <= 1 for d in inns(s))
    if "inns_all" in names:
        rep.check("inns_dry counts his inns with one drink or none", [(t, at(got[t][0], "inns_dry"), slog(dry(got[t][1]), 20)) for t in T])
    else:
        # (econ8's: a share of the serving inns.)
        rep.check("inns_dry says every inn is dry when every inn is dry", [(t, at(got[t][0], "inns_dry"), 1.0) for t in T if inns(got[t][1]) and dry(got[t][1]) == len(inns(got[t][1]))], need=1)
    rep.check("inn_drink_serving is the drink in his awake, staffed inns", [(t, at(got[t][0], "inn_drink_serving"), slog(sum(max(d[9], 0) for d in serving(got[t][1])), 1600)) for t in T])
    rep.check("inn_drink_least is the least drink in one of them", [(t, at(got[t][0], "inn_drink_least"), slog(min((max(d[9], 0) for d in serving(got[t][1])), default=0), 400)) for t in T])
    score(rep, "lab game", names, got)
    # The tanner: once leather armour is in the armoury its type has delivered.
    made = [t for t in T if got[t][1]["state"]["stock"].get("leather_armor", 0) > 0]
    rep.say("lab game: the tanner made leather armour (else the tanner checks say nothing)", bool(made))
    late = [t for t in T if made and t >= made[0] + 500]
    rep.check("not_yet:85 is 0 once the tanner has delivered", [(t, at(got[t][0], "not_yet:85"), 0.0) for t in late], need=1)
    rep.check("rate:85 is above 0 once the tanner has delivered", [(t, float((at(got[t][0], "rate:85") or 0) > 0), 1.0) for t in late], need=1)
    rep.check("since_delivery:85 is under 1 (some delivery) once the tanner has delivered", [(t, float((at(got[t][0], "since_delivery:85") or 1) < 1), 1.0) for t in late], need=1)
    if "jobs_stuck" in names:
        huts = lambda s: [d for d in s["detail"] if d[0] == 3]
        rep.say("lab game: the hut on the plateau stands and never gets its worker", all(len(huts(got[t][1])) == 1 and huts(got[t][1])[0][3] == 0 for t in T), str([huts(got[t][1]) for t in T[:2]]))
        later = [t for t in T if t >= 1500]
        rep.check("cut_off:51 counts the hut no peasant can reach", [(t, at(got[t][0], "cut_off:51"), slog(1, 20)) for t in later])
        rep.check("jobs_stuck is above 0 once checks have passed it by with peasants ready", [(t, float((at(got[t][0], "jobs_stuck") or 0) > 0), 1.0) for t in later if got[t][1]["campfire"]["ready"] > 0], need=5)
        rep.check("oldest_delivery:51 is 0 for a hut with no worker", [(t, at(got[t][0], "oldest_delivery:51"), 0.0) for t in later])
        waits = [at(got[t][0], "unstaffed_oldest:51") for t in later]
        rep.say("unstaffed_oldest:51 grows while the hut waits", all(b > a > 0 for a, b in zip(waits, waits[1:])), str(waits[:4]))
        rep.check("unstaffed_oldest:51 is the time since the hut was seen short, log-scaled", [(t, at(got[t][0], "unstaffed_oldest:51"), slog(t - 200, 24000)) for t in later], tol=0.01)
    horizon(rep, names, got)
    return got


def score(rep, where, names, got):
    at = lambda row, n: float(row[names.index(n)]) if n in names else None
    def real(s):
        return math.sqrt(max(s["state"]["gold"] + s["wealth"]["goods"], 0) / HUMAN_GOLD * s["state"]["people"] / ENOUGH)
    rep.check(f"{where}: score:now is the score on the raw figures (people not cut off)", [(t, at(r, "score:now"), real(s)) for t, (r, s) in sorted(got.items())], tol=2e-3)
    over = [(t, at(r, "score:now"), real(s)) for t, (r, s) in sorted(got.items()) if s["state"]["people"] > 300]
    if where != "lab game":
        rep.check(f"{where}: the same above 300 people", over, tol=2e-3, need=1)


def horizon(rep, names, got):
    key = "horizon" if "horizon:0" in names else "phase"
    pairs = []
    for t, (r, _) in sorted(got.items()):
        on = [k for k in range(10) if r[names.index(f"{key}:{k}")] == 1.0]
        pairs.append((t, float(on[0]) if len(on) == 1 else -1.0, float(min(t * 10 // 24000, 9))))
    rep.check(f"{key}:K marks the tenth of the game the tick is in", pairs)


def plan_game(w, names, rep, path):
    plan = json.load(open(path))
    w.raw, w.seed = plan["raw"], plan["seed"]
    lines = [(s["tick"], s["cmd"]) for s in plan["steps"]]
    ticks = sorted(set(range(1000, 24001, 1000)) | {t + o for t in range(2000, 24000, 2000) for o in (50, 100, 150)})
    got, _ = play(w, lines, 24000, ticks)
    # (The last decision is before the end tick: the last reading there is.)
    end = got[max(got)][1]["state"] if got else {}
    rep.say("plan game: more than 300 people at its last reading (else the score check above 300 says nothing)", end.get("people", 0) > 300, str(end.get("people")))
    score(rep, "plan game", names, got)
    labour(rep, names, got)


def labour(rep, names, got):
    """The peasant counts against the game's unit records (`snapshot campfire`), at decisions on
    all four ticks of the staffing cycle (0, 50, 100, 150 of each 200)."""
    at = lambda obs, n: float(obs[names.index(n)]) if n in names else None
    T = sorted(got)
    fire = lambda t: got[t][1]["campfire"]
    for name, key in (("peasants_ready", "ready"), ("peasants_coming", "coming"), ("peasants_taken", "taken")):
        rep.check(f"plan game: {name} is the game's count", [(t, at(got[t][0], name), slog(fire(t)[key], 60)) for t in T], need=20)
    rep.say("plan game: some reading had peasants ready, some had peasants coming", any(fire(t)["ready"] for t in T) and any(fire(t)["coming"] for t in T))
    rep.check("plan game: to_staffing is the share of 200 ticks to the next check at tick 96", [(t, at(got[t][0], "to_staffing"), ((96 - t) % 200) / 200) for t in T], need=20)
    seen = {t % 200 for t in T}
    rep.say("plan game: readings on all four decision ticks of the cycle", seen == {0, 50, 100, 150}, str(sorted(seen)))


def lists(names, rep, econ9):
    gone = ["score:people", "idle", "staffed:301", "unstaffed:324", "to_job_fill", "time_left", "norush_left", "ratpop:0", "taxgold:3", "taxpop:0", "at_sites:wood", "starved:74", "rate:92", "rate:56", "walk:56", "canmove:tax", "canmove:gap", "ratmonths:0", "short:52"]
    here = ["ale_cover", "ale_to_step", "peasants_ready", "peasants_coming", "peasants_taken", "to_staffing", "jobs_stuck", "cut_off:51", "jobs_before:51", "jobs_same:51", "inns_all", "inns_serving", "inns_dry", "inn_drink_serving", "inn_drink_least", "score:now", "horizon:0", "initial_pending:wood", "walk_gap:51", "walk_none:51",
            "reach:keep:stockpile", "rate:85", "rate:51", "rate:78", "wealth:goods", "tick", "canmove:build", "canmove:market buy", "short:51", "ratmonths:1"]
    if econ9:
        rep.say("the list has none of the inputs econ9 leaves out", not [n for n in gone if n in names], str([n for n in gone if n in names]))
        rep.say("the list has econ9's inputs, each once", all(names.count(n) == 1 for n in here), str([n for n in here if names.count(n) != 1]))
    rep.say("no input name twice", len(set(names)) == len(names))


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("pid", type=int)
    ap.add_argument("--legacy", action="store_true")
    ap.add_argument("--plan")
    a = ap.parse_args(argv)
    w = E.Window(a.pid)
    spec = setup(w, not a.legacy)
    names = spec["obs"]
    print(f"{len(names)} inputs, {'econ8' if a.legacy else 'econ9'}'s list (hash {spec.get('hash')})")
    rep = Report()
    lists(names, rep, not a.legacy)
    lab(w, names, rep)
    if a.plan:
        plan_game(w, names, rep, a.plan)
    ok = rep.show()
    print("all checks pass" if ok else "some checks FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
