"""How a plan changes: the search's moves. All are blind to what is good: they only make legal
changes (a type from the space, at a site the game allowed at the start, a level in its range).
The one piece of feedback they use is the game's own: steps the game refused in the parent's game
can be dropped (`clean`).
"""
import json
import math

from . import ties as T
from shctrain import genome as G

END = 24_000
MAX_STEPS = 3000        # (a human game is about 900 actions; 400 was a ceiling 1,305 plans sat at)


def _builds(g):
    return [(li, i) for li, lane in enumerate(g["lanes"]) for i, s in enumerate(lane) if s[0] == "build"]


def _lane(rng, g, grow=0.15, max_lanes=4):
    """A lane index: an existing one, or sometimes a new one."""
    if not g["lanes"] or (len(g["lanes"]) < max_lanes and rng.random() < grow):
        g["lanes"].append([])
        return len(g["lanes"]) - 1
    return rng.randrange(len(g["lanes"]))


def _pos(rng, lane):
    """Where to insert: anywhere, a little more often at the end (a plan grows at its end)."""
    return len(lane) if rng.random() < 0.4 else rng.randint(0, len(lane))


def add_build(rng, sp, g):
    s = sp.build(rng)
    if s is None:
        return False
    lane = g["lanes"][_lane(rng, g)]
    lane.insert(_pos(rng, lane), s)
    return True


def add_same_near(rng, sp, g):
    """One more of a building the plan already has, close to it."""
    b = _builds(g)
    if not b:
        return False
    li, i = rng.choice(b)
    ty, x, y = g["lanes"][li][i][1:4]
    if ty in sp.lattice or rng.random() < 0.5:
        nx, ny = sp.beside(rng, ty, (x, y))
        s = ["build", ty, nx, ny]
    else:
        s = sp.build(rng, ty, near=(x, y))
    if s is None:
        return False
    g["lanes"][li].insert(rng.randint(i + 1, len(g["lanes"][li])), s)
    return True


def add_control(rng, sp, g):
    lane = g["lanes"][_lane(rng, g)]
    lane.insert(_pos(rng, lane), sp.control(rng, lane=True))
    return True


def add_on_building(rng, sp, g):
    """A step about a building the plan has: take it down, or (a workshop) change what it makes.
    It goes after the build in the same lane, so it runs once the building stands."""
    b = _builds(g)
    if not b:
        return False
    li, i = rng.choice(b)
    ty, x, y = g["lanes"][li][i][1:4]
    kind = sp.types.get(ty, {}).get("kind")
    if kind is None:
        return False
    opts = sp.choices.get(kind)
    step = ["choose", kind, x, y, rng.choice(opts)] if opts and rng.random() < 0.7 else ["delete", kind, x, y]
    g["lanes"][li].insert(rng.randint(i + 1, len(g["lanes"][li])), step)
    return True


def add_timed(rng, sp, g):
    step = sp.control(rng, lane=False) if rng.random() < 0.8 else sp.build(rng)
    if step is None:
        return False
    g.setdefault("timed", []).append([rng.randint(1, END - 1), step])
    return True


def remove(rng, sp, g):
    n_l, n_t = sum(len(l) for l in g["lanes"]), len(g.get("timed", []))
    if n_l + n_t == 0:
        return False
    if rng.randrange(n_l + n_t) < n_l:
        li = rng.choice([i for i, l in enumerate(g["lanes"]) if l])
        del g["lanes"][li][rng.randrange(len(g["lanes"][li]))]
    else:
        del g["timed"][rng.randrange(n_t)]
    return True


def remove_run(rng, sp, g):
    lanes = [l for l in g["lanes"] if len(l) >= 2]
    if not lanes:
        return False
    lane = rng.choice(lanes)
    i = rng.randrange(len(lane))
    del lane[i:i + rng.randint(2, max(2, len(lane) // 4))]
    return True


def move(rng, sp, g):
    lanes = [l for l in g["lanes"] if len(l) >= 2]
    if not lanes:
        return False
    lane = rng.choice(lanes)
    s = lane.pop(rng.randrange(len(lane)))
    to = g["lanes"][_lane(rng, g, grow=0.05)] if rng.random() < 0.2 else lane
    to.insert(rng.randint(0, len(to)), s)
    return True


def swap(rng, sp, g):
    lanes = [l for l in g["lanes"] if len(l) >= 2]
    if not lanes:
        return False
    lane = rng.choice(lanes)
    i = rng.randrange(len(lane) - 1)
    lane[i], lane[i + 1] = lane[i + 1], lane[i]
    return True


def resite(rng, sp, g):
    """Another site for a building: nearby, or anywhere."""
    b = _builds(g)
    if not b:
        return False
    li, i = rng.choice(b)
    ty, x, y = g["lanes"][li][i][1:4]
    s = sp.site(rng, ty, near=(x, y) if rng.random() < 0.7 else None)
    if s is None or (s[0], s[1]) == (x, y):
        return False
    # Steps, waits and rules about this building follow it, and so do the buildings tied to it.
    T.relocate(g, sp, ty, x, y, s[0], s[1])
    return True


def tweak(rng, sp, g):
    """Change a number: a level, an amount, a tick."""
    spots = [("l", li, i) for li, lane in enumerate(g["lanes"]) for i, s in enumerate(lane) if s[0] != "build"]
    spots += [("t", None, i) for i in range(len(g.get("timed", [])))]
    if not spots:
        return False
    where, li, i = rng.choice(spots)
    if where == "t" and (rng.random() < 0.5 or g["timed"][i][1][0] in ("build", "sleep")):
        t = g["timed"][i][0]
        span = rng.choice([40, 200, 800, 3200])
        g["timed"][i][0] = max(1, min(END - 1, t + rng.randint(-span, span)))
        return g["timed"][i][0] != t
    s = g["lanes"][li][i] if where == "l" else g["timed"][i][1]
    old = list(s)
    if s[0] == "tax":
        s[1] = max(0, min(11, s[1] + rng.choice([-2, -1, 1, 2])))
    elif s[0] == "rations":
        s[1] = max(0, min(4, s[1] + rng.choice([-1, 1])))
    elif s[0] == "market":
        if rng.random() < 0.3:
            s[2] = rng.choice(sp.goods)
        else:
            s[3] = max(1, min(50, int(round(s[3] * rng.choice([0.5, 2, 3])))))
    elif s[0] == "sleep":
        s[2] = 1 - s[2]
    elif s[0] == "choose":
        s[4] = rng.choice(sp.choices.get(s[1]) or [s[4]])
    elif s[0] == "wait":
        look = sp.LOOKS.get(s[1])
        if look and rng.random() < 0.25 and s[1] != "tick" and "still" not in s:
            # the other way round: "at least" <-> "below", "up" <-> "down"
            mode = {"": "below", "below": "", "up": "down", "down": "up"}[s[3] if len(s) > 3 else ""]
            s[:] = s[:3] + ([mode] if mode else [])
        elif look and (len(s) < 4 or s[3] == "below"):
            lo, hi = look[0]               # small ranges (popularity, mood, beds): step, do not scale
            s[2] = max(lo, min(hi, s[2] + rng.choice([-10, -3, -1, 1, 3, 10])))
        else:
            top = END if s[1] == "tick" else 100_000
            s[2] = max(1, min(top, int(round(s[2] * rng.choice([0.5, 0.8, 1.25, 2])))))
    return s != old


def copy_run(rng, sp, g):
    """Repeat a stretch of a lane, moved over on the map: the same thing again, elsewhere."""
    lanes = [l for l in g["lanes"] if len(l) >= 2]
    if not lanes:
        return False
    lane = rng.choice(lanes)
    i = rng.randrange(len(lane))
    run = [list(s) for s in lane[i:i + rng.randint(1, 8)]]
    dx, dy = rng.randint(-25, 25), rng.randint(-25, 25)
    moved = {}                              # (kind, x, y) of a copied build -> its new tile
    for s in run:
        if s[0] == "build":
            near = sp.site(rng, s[1], near=(s[2] + dx, s[3] + dy), radius=4) if s[1] not in sp.lattice else None
            to = tuple(near) if near else (s[2] + dx, s[3] + dy)
            moved[(sp.types.get(s[1], {}).get("kind"), s[2], s[3])] = to
            s[2], s[3] = to
    for s in run:                           # the copy's steps about a copied building act on the copy
        if s[0] in ("delete", "choose") and (s[1], s[2], s[3]) in moved:
            s[2], s[3] = moved[(s[1], s[2], s[3])]
        elif s[0] == "wait" and isinstance(s[1], str) and s[1].startswith("at:"):
            p = s[1].split(":")
            to = moved.get((int(p[1]), int(p[2]), int(p[3]))) if p[1].lstrip("-").isdigit() else None
            if to:
                s[1] = ":".join(["at", p[1], str(to[0]), str(to[1])] + p[4:])
    at = rng.randint(i, len(lane))
    lane[at:at] = run
    return True


def clean(rng, sp, g, trace):
    """Drop steps the game refused in this plan's own game (its trace)."""
    failed = {}
    for tick, cmd, ok, lane, err in trace or []:
        if not ok and lane is not None and not cmd.startswith("wait"):
            failed.setdefault(lane, []).append(cmd)
    if not failed:
        return False
    for li, cmds in failed.items():
        if li >= len(g["lanes"]):
            continue
        for cmd in cmds:
            for i, s in enumerate(g["lanes"][li]):
                if G.command(s) == cmd:
                    del g["lanes"][li][i]
                    break
    return True


# --- repeating rules ({"when", "every", "times", "do"}: genome.py). Uniform choices only: a rule's
# condition comes from the waits' vocabulary, its steps from the lanes', its numbers from wide ranges.

def _rule_steps(g):
    return [st for r in g.get("rules") or [] for st in r["do"]]


def _when(rng, sp):
    """A condition: what a wait looks at (not the clock), as [WHAT, N] or [WHAT, N, MODE]."""
    while True:
        w = sp.wait(rng)
        if w[1] != "tick":
            return w[1:]


def _every(rng):
    return int(math.exp(rng.uniform(math.log(G.MIN_EVERY), math.log(END // 4))))


def _times(rng):
    return None if rng.random() < 0.5 else int(math.exp(rng.uniform(0, math.log(200))))


def _rule_step(rng, sp):
    """A step for a rule: one of the lanes' steps other than a wait."""
    if rng.random() < 0.5:
        return sp.control(rng, lane=False)
    st = sp.build(rng)
    if st and st[1] not in sp.lattice and rng.random() < 0.5 and NEAR_ON:     # (a coin: with leave to look around, or not)
        st.append(rng.choice(NEAR))
    return st


def _rule(rng, g):
    rules = g.get("rules") or []
    return rng.choice(rules) if rules else None


def _late_step(rng, sp, lane):
    """A step for the later game: a building (with leave to take the nearest free tile, on a coin)
    or a control step."""
    if rng.random() < 0.5:
        st = sp.build(rng)
        if st and st[1] not in sp.lattice and rng.random() < 0.5 and NEAR_ON:
            st.append(rng.choice(NEAR))
        return st
    return sp.control(rng, lane=lane)


def late(rng, sp, g, tick):
    """One change that cannot act before `tick`: where in the game a change lands is drawn evenly
    over the game's length (by the search), not over the plan's steps, which nearly all run in the
    first minutes. Returns the change's name, or None.

    * timed: a new step on a tick from `tick` on.
    * lane: at the end of a lane (or in a new one), a wait for a tick from `tick` on, then one
      to three steps.
    * edit: a timed step that is due from `tick` on taken out, given another tick from `tick`
      on, or replaced."""
    at = lambda: rng.randint(tick, END - 1)
    late_timed = [e for e in g.get("timed", []) if e[0] >= tick]
    kind = rng.choice(["timed", "timed", "lane", "edit" if late_timed else "timed"])
    if kind == "lane" and G.NO_WAITS:
        # (No waits in lanes: the same thing as timed steps, one to three in a row from a tick.)
        t, n = at(), 0
        for _ in range(rng.randint(1, 3)):
            st = _late_step(rng, sp, lane=False)
            if st:
                g.setdefault("timed", []).append([min(t + n, END - 1), st])
                n += 1
        return "late_run" if n else None
    if kind == "timed":
        st = _late_step(rng, sp, lane=False)
        if st is None:
            return None
        g.setdefault("timed", []).append([at(), st])
        return "late_timed"
    if kind == "lane":
        steps = [s for s in (_late_step(rng, sp, lane=True) for _ in range(rng.randint(1, 3))) if s]
        if not steps:
            return None
        if len(g["lanes"]) < G.LANES and rng.random() < 0.3:
            g["lanes"].append([])
            lane = g["lanes"][-1]
        else:
            lane = rng.choice(g["lanes"])
        lane += [["wait", "tick", at()]] + steps
        return "late_lane"
    e = rng.choice(late_timed)
    r = rng.random()
    if r < 0.4:
        g["timed"].remove(e)
    elif r < 0.7:
        e[0] = at()
    else:
        st = _late_step(rng, sp, lane=False)
        if st is None:
            return None
        e[1] = st
    return "late_edit"


NEAR = (2, 4, 6, 10, 16, 24)
        # tiles a build may look around for free ground
NEAR_ON = True      # (off: the search as it was before builds could take the nearest free tile; bench's "plain")


def near(rng, sp, g):
    """A build step given leave to take the nearest free tile within some tiles of its own when
    its own is taken (or another radius, or the leave taken away). What makes a repeating rule
    able to build more than once."""
    b = [st for st in T.steps(g) if st[0] == "build" and st[1] not in sp.lattice]
    if not b or not NEAR_ON:
        return False
    st = rng.choice(b)
    if G.NEAR_ALL:          # (every build looks around already: nothing for a step to choose)
        return False
    elif len(st) > 4 and rng.random() < 0.3:
        del st[4:]
    else:
        r = rng.choice([n for n in NEAR if len(st) < 5 or n != st[4]])
        st[4:] = [r]
    return True


def rule_add(rng, sp, g):
    rules = g.setdefault("rules", [])
    if len(rules) >= G.MAX_RULES:
        return False
    do = [s for s in (_rule_step(rng, sp) for _ in range(rng.randint(1, 3))) if s]
    if not do:
        return False
    rules.insert(rng.randint(0, len(rules)), {"when": _when(rng, sp), "every": _every(rng), "times": _times(rng), "do": do})
    return True


def rule_remove(rng, sp, g):
    rules = g.get("rules") or []
    if not rules:
        return False
    del rules[rng.randrange(len(rules))]
    return True


def rule_when(rng, sp, g):
    """Another condition, or the same one's number or mode changed (as `tweak` changes a wait)."""
    r = _rule(rng, g)
    if r is None:
        return False
    old = list(r["when"])
    if rng.random() < 0.4:
        r["when"] = _when(rng, sp)
    else:
        fake = {"lanes": [[["wait"] + list(r["when"])]], "timed": []}
        tweak(rng, sp, fake)
        r["when"] = fake["lanes"][0][0][1:]
    return r["when"] != old


def rule_every(rng, sp, g):
    r = _rule(rng, g)
    if r is None:
        return False
    old = r["every"]
    r["every"] = _every(rng) if rng.random() < 0.3 else \
        max(G.MIN_EVERY, min(END, int(round(old * rng.choice([0.5, 0.8, 1.25, 2])))))
    return r["every"] != old


def rule_times(rng, sp, g):
    r = _rule(rng, g)
    if r is None:
        return False
    old = r.get("times")
    if old and rng.random() < 0.5:
        r["times"] = max(1, int(round(old * rng.choice([0.5, 0.8, 1.25, 2]))))
    else:
        r["times"] = _times(rng)
    return r["times"] != old


def rule_add_action(rng, sp, g):
    r = _rule(rng, g)
    if r is None or len(r["do"]) >= G.MAX_RULE_ACTIONS:
        return False
    s = _rule_step(rng, sp)
    if s is None:
        return False
    r["do"].insert(rng.randint(0, len(r["do"])), s)
    return True


def rule_remove_action(rng, sp, g):
    rules = [r for r in g.get("rules") or [] if len(r["do"]) >= 2]
    if not rules:
        return False
    r = rng.choice(rules)
    del r["do"][rng.randrange(len(r["do"]))]
    return True


def rule_tweak_action(rng, sp, g):
    """Change a number of a rule's step (as `tweak` does a lane's)."""
    rules = [r for r in g.get("rules") or [] if any(s[0] != "build" for s in r["do"])]
    if not rules:
        return False
    r = rng.choice(rules)
    i = rng.choice([i for i, s in enumerate(r["do"]) if s[0] != "build"])
    fake = {"lanes": [[r["do"][i]]], "timed": []}
    return tweak(rng, sp, fake)


def rule_from_lane(rng, sp, g):
    """Move a lane's step (not a wait) into a rule: an existing one, or a new one."""
    spots = [(li, i) for li, lane in enumerate(g["lanes"]) for i, s in enumerate(lane) if s[0] != "wait"]
    if not spots:
        return False
    rules = g.setdefault("rules", [])
    fits = [r for r in rules if len(r["do"]) < G.MAX_RULE_ACTIONS]
    new = not fits or (len(rules) < G.MAX_RULES and rng.random() < 0.5)
    if new and len(rules) >= G.MAX_RULES:
        return False
    li, i = rng.choice(spots)
    s = g["lanes"][li].pop(i)
    if new:
        rules.insert(rng.randint(0, len(rules)), {"when": _when(rng, sp), "every": _every(rng), "times": _times(rng), "do": [s]})
    else:
        r = rng.choice(fits)
        r["do"].insert(rng.randint(0, len(r["do"])), s)
    return True


def rule_to_lane(rng, sp, g):
    """Move a rule's step into a lane (a rule left with none goes)."""
    rules = g.get("rules") or []
    if not rules:
        return False
    ri = rng.randrange(len(rules))
    r = rules[ri]
    s = r["do"].pop(rng.randrange(len(r["do"])))
    if not r["do"]:
        del rules[ri]
    lane = g["lanes"][_lane(rng, g)]
    lane.insert(_pos(rng, lane), s)
    return True


def cross(rng, a, b):
    """A child of two plans: the start of one's lanes and the rest of the other's; timed steps from both."""
    g = {"lanes": [], "timed": []}
    for i in range(max(len(a["lanes"]), len(b["lanes"]))):
        la = a["lanes"][i] if i < len(a["lanes"]) else []
        lb = b["lanes"][i] if i < len(b["lanes"]) else []
        g["lanes"].append([list(s) for s in la[:rng.randint(0, len(la))] + lb[rng.randint(0, len(lb)):]])
    g["timed"] = [[t, list(s)] for t, s in a.get("timed", []) + b.get("timed", []) if rng.random() < 0.5]
    if a.get("ties") or b.get("ties"):        # (fix drops those whose building did not come along)
        g["ties"] = json.loads(json.dumps((a.get("ties") or []) + (b.get("ties") or [])))
    if a.get("rules") or b.get("rules"):
        g["rules"] = [json.loads(json.dumps(r)) for r in (a.get("rules") or []) + (b.get("rules") or []) if rng.random() < 0.5]
    return g


OPS = {"add_build": add_build, "add_same_near": add_same_near, "add_control": add_control, "add_timed": add_timed,
       "add_on_building": add_on_building,
       "remove": remove, "remove_run": remove_run, "move": move, "swap": swap, "resite": resite, "tweak": tweak,
       "copy_run": copy_run,
       "rule_add": rule_add, "rule_remove": rule_remove, "rule_when": rule_when, "rule_every": rule_every,
       "rule_times": rule_times, "rule_add_action": rule_add_action, "rule_remove_action": rule_remove_action,
       "rule_tweak_action": rule_tweak_action, "rule_from_lane": rule_from_lane, "rule_to_lane": rule_to_lane,
       "near": near}


def _plan_builds(g):
    """Every building the plan places: [type, x, y]."""
    steps = [st for lane in g["lanes"] for st in lane] + [e[1] for e in g.get("timed", [])] + _rule_steps(g)
    return [st[1:4] for st in steps if st[0] == "build"]


class _W:
    """What a wait step or a rule looks at, as a one-item list that writes through."""
    def __init__(self, holder, i):
        self.h, self.i = holder, i
    def __getitem__(self, _):
        return self.h[self.i]
    def __setitem__(self, _, v):
        self.h[self.i] = v


def _whats(g):
    out = [_W(st, 1) for lane in g["lanes"] for st in lane if st[0] == "wait"]
    return out + [_W(r["when"], 0) for r in g.get("rules") or [] if r.get("when")]


def _seeing(f):
    """The mutation `f`, with the plan's buildings shown to the space while it runs (so a new wait
    or rule may look at one of them)."""
    def op(rng, sp, g, *a, **k):
        sp.plan_builds = _plan_builds(g)
        try:
            return f(rng, sp, g, *a, **k)
        finally:
            sp.plan_builds = None
    op.__name__ = f.__name__
    return op


OPS.update(T.OPS)
OPS = {name: _seeing(f) for name, f in OPS.items()}


def fix(g, sp=None):
    """Keep a genome well-formed and bounded."""
    if G.NO_WAITS:
        g["lanes"] = [[s for s in l if not G.idle_wait(s)] for l in g["lanes"]]
    from . import space
    if space.HOME and sp is not None and sp.start_pile:
        # (search --home: whatever a change did, a copied group moved over the edge for instance,
        # every build is back inside; what pointed at its old spot is cleaned up below.)
        px, py, r = sp.start_pile[0], sp.start_pile[1], space.HOME
        for st in T.steps(g):
            if st[0] == "build":
                st[2], st[3] = min(max(st[2], px - r), px + r), min(max(st[3], py - r), py + r)
    T.clean(g)
    bad = lambda st: st[0] == "sleep" and st[1] > 90        # the game's sleep command takes kinds 0..90
    g["lanes"] = [[st for st in l if not bad(st)] for l in g["lanes"]]
    g["lanes"] = [l for l in g["lanes"] if l][:G.LANES] or [[]]
    g["timed"] = [e for e in g.get("timed", []) if not bad(e[1])]
    if "rules" in g:
        rules = []
        for r in g["rules"] or []:
            r["do"] = [st for st in r["do"] if st and st[0] != "wait" and not bad(st)][:G.MAX_RULE_ACTIONS]
            if r["do"] and r.get("when") and r["when"][0] != "tick":
                r["every"] = max(G.MIN_EVERY, int(r["every"]))
                r["times"] = max(1, int(r["times"])) if r.get("times") else None
                rules.append(r)
        g["rules"] = rules[:G.MAX_RULES]
    while G.size(g) > MAX_STEPS:
        lane = max(g["lanes"], key=len)
        if lane:
            lane.pop()
        else:
            g["rules"].pop()
    for _ in range(8):                      # (a rule dropped here takes its builds, and their waits, along)
        before = G.size(g)
        # A wait or rule on a building the plan no longer places would hold for the whole game.
        if any(isinstance(w[0], str) and w[0].startswith("at:") for w in _whats(g)) and sp is not None:
            there = {f"at:{sp.types[ty]['kind']}:{x}:{y}:" for ty, x, y in _plan_builds(g) if ty in sp.types}
            gone = lambda what: isinstance(what, str) and what.startswith("at:") and what.rsplit(":", 1)[0].split(":held")[0] + ":" not in there
            g["lanes"] = [[st for st in l if not (st[0] == "wait" and gone(st[1]))] for l in g["lanes"]]
            if g.get("rules"):
                g["rules"] = [r for r in g["rules"] if not gone(r["when"][0])]
        g["lanes"] = [l for l in g["lanes"] if l] or [[]]
        if G.size(g) == before:
            break
    T.clean(g)          # (again: the bounds above may have taken buildings out)
    return g


def random_genome(rng, sp, steps=None):
    g = {"lanes": [[]], "timed": []}
    for _ in range(steps if steps is not None else rng.randint(1, 30)):
        r = rng.random()
        (add_build if r < 0.6 else add_same_near if r < 0.8 else add_control if r < 0.93 else add_timed)(rng, sp, g)
    return fix(g)
