"""What a game's own readouts say went on, and changes aimed at it.

A game is logged at checkpoints (every 2,400 ticks: gold, people, housing, stores and the scribe's
popularity factors) and step by step (the tick each step ran on, how long it waited to be
affordable, which steps were never reached). `diagnose` turns that into hints: (what, tick, weight).
`directed` makes one change to a plan aimed at one hint: a step of the kind the hint is about,
placed so that it runs before the hint's tick.

This is the popularity screen and the stores panel a human looks at, used the same way: it says
where to look and what kind of thing is involved; so are the two readouts about single buildings: one
that stands without its workers ("idle", from the game's building records) and one whose worker
has a long way to walk ("far", from the map); it says where to look and what kind of thing is involved (a good that sits unused in store points at
selling it, as a shortage points at buying). It does not say what to build: which building,
where, how many and when are drawn at random from everything the game relates to that readout
(RELATED, from the measured mechanics), and the search keeps what scores.

Two more readouts come from the game's own accounts at the end (atlas/mechanics/units.md):
* "works": each building's workers over the game (deliveries, trips, inputs taken, and of the
  samples of its workers how many found one walking or standing with nothing to do). A hint
  "works:READOUT" (one per readout that is not the same for every building) picks one building:
  a number is drawn evenly between the lowest and the highest value of that readout over the
  town's buildings, and the building nearest to it is the one (ties: any of them). So a building
  at the low end is exactly as likely as one at the high end; nothing says which end is wanted.
  Then one change, drawn evenly from those that apply: move it (another site), remove it, add
  another of its type next to it or near it, put its kind to sleep or wake it, or add a wait on
  it (on its good, its input or the "unstaffed" sign of its kind) before or after its step.
* "ledger": each good by cause over the game (made, bought, sold, built with, used). A hint
  "ledger:COLUMN" picks one good the same way (even between the lowest and highest value of that
  column over the goods), then one change drawn evenly from those that apply to that good: one of
  the building changes above on a building whose workers carried or took it, a market buy, a
  market sell, or a wait on it.
Each of the two classes weighs GROUP in all, spread evenly over its readouts. Both tables are kept
in the game's diag ("works", "ledger", "speed": see `compact_works`), so the log has them and
a parent's children can be aimed with them; `works_rows` reads the table back.
"""
import math

from shctrain import genome as G

END = 24_000
FOODS = ["bread", "cheese", "meat", "apples"]
# Readout -> what the game relates to it (atlas/mechanics): building types and controls. No order,
# no amounts: everything that feeds into that readout.
RELATED = {
    "food": {"types": [80, 72, 73, 70, 74, 75, 78], "controls": ["rations"], "buy": FOODS + ["wheat", "flour"]},
    "tax": {"controls": ["tax"]},
    "crowding": {"types": [54]},
    "housing": {"types": [54]},
    "religion": {"types": [95, 96, 97]},
    "ale": {"types": [71, 76, 92], "buy": ["ale", "hops"]},
    "fear": {"types": list(range(160, 172)) + [175, 176, 177]},
    "wood": {"types": [51], "buy": ["wood"]},
    "stone": {"types": [56, 55], "buy": ["stone"]},
    "iron": {"types": [90], "buy": ["iron"]},
    "pitch": {"buy": ["pitch"]},
    "gold": {"controls": ["tax"], "sell": True},
    "storage": {"types": [52]},
}
NO_JOBS = {54, 52, 80, 81, 77} | set(range(160, 172)) | {175, 176, 177}     # buildings with no worker
COST_GOODS = ["wood", "stone", "iron", "pitch", "gold"]
MARKET = 77
GROUP = 8.0         # the most that all "idle" hints of a game weigh together, and all "far" hints
PILE = 48           # a stockpile pile's capacity for wood/stone/iron (raw_materials.md); 4 piles a stockpile

# The agent's `works` row: [kind, x, y, good, delivered, trips, first tick, last tick, input, taken,
# looks, walking, waiting, tiles]. Stored (compact_works) in this column order, goods as numbers
# into the table's own list (0: none), trailing zeros left off: most rows end in zeros.
WORKS_COLS = ["kind", "x", "y", "looks", "walking", "waiting", "tiles", "delivered", "trips", "first", "last",
              "good", "taken", "input"]
_FROM_AGENT = [0, 1, 2, 10, 11, 12, 13, 4, 5, 6, 7, 3, 9, 8]     # WORKS_COLS[i] is the agent's column _FROM_AGENT[i]
# The readouts a "works" hint can pick a building by (walking and waiting: as a share of the looks).
WORKS_READOUTS = ["delivered", "trips", "taken", "walking", "waiting"]
LEDGER_COLS = ["start", "made", "bought", "sold", "built", "used", "refunded"]
LEDGER_READOUTS = ["made", "bought", "sold", "built", "used"]


def compact_works(rows):
    """The works table for the log: {"goods": [name...], "rows": [[...WORKS_COLS, trailing zeros left off]]}."""
    goods, out = [], []
    for r in rows:
        if len(r) < 14:
            continue
        v = [r[i] for i in _FROM_AGENT]
        for c in (11, 13):              # good, input: names to numbers
            name = v[c] or ""
            if name and name not in goods:
                goods.append(name)
            v[c] = goods.index(name) + 1 if name else 0
        v = [int(n) for n in v]
        while len(v) > 3 and v[-1] == 0:
            v.pop()
        out.append(v)
    return {"goods": goods, "rows": out}


def works_rows(diag):
    """The works table back from a diag: a list of {column: value} (good and input as names, "" for none)."""
    w = (diag or {}).get("works") or {}
    goods = w.get("goods") or []
    out = []
    for v in w.get("rows") or []:
        v = list(v) + [0] * (len(WORKS_COLS) - len(v))
        r = dict(zip(WORKS_COLS, v))
        for c in ("good", "input"):
            r[c] = goods[r[c] - 1] if r[c] else ""
        out.append(r)
    return out


def compact_ledger(ledger):
    """The ledger for the log: {good: [LEDGER_COLS, trailing zeros left off]}, goods that never moved left out."""
    out = {}
    for good, by in (ledger or {}).items():
        v = [int(by.get(c, 0) or 0) for c in LEDGER_COLS]
        while v and v[-1] == 0:
            v.pop()
        if v:
            out[good] = v
    return out


def _works_value(r, readout):
    if readout in ("walking", "waiting"):
        return r[readout] / r["looks"] if r["looks"] else 0.0
    return r[readout]


def _ledger_value(v, readout):
    i = LEDGER_COLS.index(readout)
    return v[i] if i < len(v) else 0


def _spread(rng, items, values):
    """One of `items`, by a number drawn evenly between the lowest and highest of `values`: the
    item whose value is nearest it (ties: any). Either end of the range is as likely as the other."""
    lo, hi = min(values), max(values)
    u = rng.uniform(lo, hi)
    d = min(abs(v - u) for v in values)
    return rng.choice([it for it, v in zip(items, values) if abs(v - u) == d])


def diagnose(res, space):
    """Hints from one game: {"hints": [[what, tick, weight]], "blocked": [[lane, index]], "ticks": {lane: [tick...]}}."""
    hints = []
    ticks = sorted(res.checks)
    prev, sat = None, set()
    for t in ticks:
        c = res.checks[t]
        pop = c["popularity"]
        for f in ("food", "tax", "crowding", "fear", "religion", "ale"):
            v = pop.get(f)
            if v is None:
                continue
            if v < 0:
                hints.append([f, t, float(-v)])
            elif v == 0 and f != "crowding" and f != "tax":
                hints.append([f, t, 0.5])           # a lever not in use
        total = sum(v for v in pop.values() if v is not None)
        if c["housing"] and c["people"] >= c["housing"]:
            hints.append(["housing", t, 4.0])       # every place is taken: nobody more can come
        elif prev is not None and total >= 0 and c["people"] <= prev["people"]:
            hints.append(["jobs", t, 3.0])          # room and goodwill, yet no growth: no more than 24 idle are let in
        if prev is not None and c["gold"] >= prev["gold"] and c["gold"] > 500 and c["people"] <= prev["people"]:
            hints.append(["spend", t, 1.0])         # gold sat unused through the interval
        wood = c["stock"].get("wood", 0)
        if wood and wood % PILE == 0 and wood // PILE >= 2 and prev is not None and prev["stock"].get("wood", 0) == wood:
            hints.append(["storage", t, 2.0])       # the stores look full (whole piles, unchanged)
        if prev is not None:
            for good, n in c["stock"].items():
                # A good in store that nothing drew on through the interval: it only sits there.
                # (The market turns stored goods into gold: trade.md. Whether to is the search's call.)
                # One hint a good (the first time it is seen sitting), or these would crowd out the rest.
                if good in space.goods and n >= 10 and n >= prev["stock"].get(good, 0) and good not in sat:
                    sat.add(good)
                    hints.append(["surplus:" + good, t, min(2.0, 0.5 + n / (2 * PILE))])
        prev = c
    for lane, idx, waited, cmd in res.waits:
        if waited < 600 or not cmd.startswith("build"):
            continue
        ty = int(cmd.split()[1])
        cost = space.types.get(ty, {}).get("cost") or []
        started = max(1, res.lane_ticks[lane][idx] - waited)
        for good, n in zip(COST_GOODS, cost):
            if n:
                hints.append([good, started + waited // 2, min(8.0, waited / 600)])     # it waited for one of these
    # Each building on its own (the game's record of it): one with a job and not its workers at two
    # checkpoints or more. One hint a building.
    idle = {}
    for t in ticks:
        for k, x, y in res.checks[t].get("idle", []):
            idle.setdefault((k, x, y), []).append(t)
    group = [[f"idle:{k},{x},{y}", ts[0], min(3.0, 0.5 * len(ts))] for (k, x, y), ts in idle.items() if len(ts) >= 2]
    # The ground: how far each building's worker walks to what it gathers and to its store.
    stores, far = space.stores(res.genome), {}
    for lane in res.genome["lanes"]:
        for s in lane:
            if s[0] == "build":
                d = space.walk(s[1], s[2], s[3], stores)
                if d is not None and d > 12:
                    far[(s[1], s[2], s[3])] = d
    for part in (group, [[f"far:{ty},{x},{y}", 1, min(3.0, d / 30)] for (ty, x, y), d in far.items()]):
        total = sum(h[2] for h in part)
        hints += [[w, t, v * min(1.0, GROUP / total)] for w, t, v in part]
    # The game's accounts at the end: one hint per readout that tells the buildings (or goods)
    # apart, the class weighing GROUP in all. Which building or good is drawn in `directed`.
    works = compact_works(getattr(res, "works", None) or [])
    ledger = compact_ledger(getattr(res, "ledger", None) or {})
    rows = [r for r in works_rows({"works": works}) if r["kind"]]       # (kind 0: no building of ours)
    for part in ([f"works:{k}" for k in WORKS_READOUTS if len({_works_value(r, k) for r in rows}) > 1],
                 [f"ledger:{k}" for k in LEDGER_READOUTS if len({_ledger_value(v, k) for v in ledger.values()}) > 1]):
        hints += [[w, END, GROUP / len(part)] for w in part]
    # No kind of readout outweighs the rest: tax alone was 42% of all weight (its factor is below
    # zero whenever there is any tax), so nearly half the aimed changes were tax changes.
    kinds = {}
    for h in hints:
        kinds.setdefault(h[0].split(":")[0], []).append(h)
    for part in kinds.values():
        total = sum(h[2] for h in part)
        if total > GROUP:
            for h in part:
                h[2] *= GROUP / total
    blocked = []
    for li, lane in enumerate(res.genome["lanes"]):
        ran = len(res.lane_ticks.get(li, []))
        if ran < len(lane):
            blocked.append([li, ran])               # the step that never ran, with everything behind it
            cmd = G.command(lane[ran])
            if cmd.startswith("build"):
                cost = space.types.get(lane[ran][1], {}).get("cost") or []
                for good, n in zip(COST_GOODS, cost):
                    if n:
                        hints.append([good, END // 2, 3.0])
    out = {"hints": hints, "blocked": blocked, "ticks": {str(k): v for k, v in res.lane_ticks.items()}}
    if works["rows"]:
        out["works"] = works
    if ledger:
        out["ledger"] = ledger
    speed = [res.checks[t].get("work_speed") for t in ticks]
    if any(v is not None for v in speed):
        out["speed"] = speed                        # the work-speed readout at each checkpoint
    return out


def _place(rng, g, diag, step, before):
    """Put a step where it runs before tick `before`: in a lane, ahead of the first step that ran at
    or after it, or on an exact earlier tick."""
    if step[0] != "wait" and rng.random() < 0.3:
        g.setdefault("timed", []).append([rng.randint(1, max(1, before - 1)), step])
        return
    li = rng.randrange(len(g["lanes"])) if g["lanes"] else 0
    if not g["lanes"]:
        g["lanes"].append([])
    ran = diag["ticks"].get(str(li), [])
    upto = sum(1 for t in ran if t < before)
    upto = min(upto, len(g["lanes"][li]))
    g["lanes"][li].insert(rng.randint(0, upto), step)


def directed(rng, sp, g, diag):
    """One change aimed at one of the game's hints. Returns the hint's name, or None."""
    if not diag:
        return None
    # A step that never ran holds up its lane: take it out, send it to the back, or shorten a wait.
    if diag["blocked"] and rng.random() < 0.3:
        li, i = rng.choice(diag["blocked"])
        if li < len(g["lanes"]) and i < len(g["lanes"][li]):
            lane = g["lanes"][li]
            s = lane[i]
            r = rng.random()
            if s[0] == "wait" and r < 0.5:
                s[2] = max(1, s[2] // rng.choice([2, 4, 10]))
            elif r < 0.75:
                del lane[i]
            else:
                lane.append(lane.pop(i))
            return "blocked"
    if not diag["hints"]:
        return None
    what, tick, _ = rng.choices(diag["hints"], [h[2] for h in diag["hints"]])[0]
    if what.startswith("works:"):
        return _aim_works(rng, sp, g, diag, what.split(":", 1)[1])
    if what.startswith("ledger:"):
        return _aim_ledger(rng, sp, g, diag, what.split(":", 1)[1])
    step = None
    if what.startswith(("idle:", "far:")):
        name, rest = what.split(":", 1)
        a, x, y = (int(v) for v in rest.split(","))
        # The step that built it (idle: by the record's kind; far: by type).
        spots = [(li, i) for li, lane in enumerate(g["lanes"]) for i, s in enumerate(lane)
                 if s[0] == "build" and (s[2], s[3]) == (x, y)
                 and (s[1] == a if name == "far" else sp.types.get(s[1], {}).get("kind") == a)]
        if name == "far":
            # Another site for it with a shorter walk: any of them, not the shortest.
            if not spots:
                return None
            li, i = spots[0]
            ty, stores = g["lanes"][li][i][1], sp.stores(g)
            now = sp.walk(ty, x, y, stores)
            nearer = [s for s in sp.sites.get(ty, []) if (sp.walk(ty, s[0], s[1], stores) or 0) < (now or 0)]
            if not nearer:
                return None
            _resite(sp, g, li, i, rng.choice(nearer))
            return name
        # A job with nobody in it. What the game relates to that: the building itself (take it out,
        # or put it elsewhere: an enclosed building gets no worker) and people to do it (housing).
        r = rng.random()
        if spots and r < 1 / 3:
            li, i = spots[0]
            del g["lanes"][li][i]
        elif spots and r < 2 / 3:
            li, i = spots[0]
            s = sp.site(rng, g["lanes"][li][i][1], near=(x, y) if rng.random() < 0.5 else None)
            if s is None:
                return None
            _resite(sp, g, li, i, s)
        else:
            types = [t for t in RELATED["housing"]["types"] if t in sp.buildable]
            if not types:
                return None
            _place(rng, g, diag, sp.build(rng, rng.choice(types), near=_near(rng, g)), tick)
        return name
    if what.startswith("surplus:"):
        # Sell some of that good while it sits there (from the checkpoint before this one on), and
        # a marketplace first if the plan has none: a sale needs one.
        good, what = what.split(":", 1)[1], "surplus"
        since = max(1, tick - 2400)
        if MARKET in sp.buildable and not any(s[0] == "build" and s[1] == MARKET for lane in g["lanes"] for s in lane):
            _place(rng, g, diag, sp.build(rng, MARKET, near=_near(rng, g)), since)
        at = rng.randint(since, END - 1) if rng.random() < 0.7 else rng.randint(since, tick)
        g.setdefault("timed", []).append([at, ["market", "sell", good, rng.choice([1, 2, 3, 5, 10, 20, 50])]])
        return what
    if what in ("jobs", "spend"):
        types = [t for t in sp.buildable if t not in NO_JOBS] if what == "jobs" else list(sp.buildable)
        kinds = sorted({sp.types[t]["kind"] for t in types})
        k = rng.choice(kinds)
        step = sp.build(rng, rng.choice([t for t in types if sp.types[t]["kind"] == k]), near=_near(rng, g))
    else:
        rel = RELATED.get(what, {})
        options = []
        types = [t for t in rel.get("types", []) if t in sp.buildable]
        if types:
            options += ["build"] * 3
        options += rel.get("controls", [])
        if rel.get("buy"):
            options.append("buy")
        if rel.get("sell"):
            options.append("sell")
        if not options:
            return None
        o = rng.choice(options)
        if o == "build":
            kinds = sorted({sp.types[t]["kind"] for t in types})
            k = rng.choice(kinds)
            ty = rng.choice([t for t in types if sp.types[t]["kind"] == k])
            same = [s for lane in g["lanes"] for s in lane if s[0] == "build" and s[1] == ty]
            if same and (ty in sp.lattice or rng.random() < 0.3):
                at = rng.choice(same)
                x, y = sp.beside(rng, ty, (at[2], at[3]))
                step = ["build", ty, x, y]
            else:
                step = sp.build(rng, ty, near=_near(rng, g) if rng.random() < 0.6 else None)
        elif o == "rations":
            step = ["rations", rng.randint(0, 4)]
        elif o == "tax":
            step = ["tax", rng.randint(0, 11)]
        elif o == "buy":
            step = ["market", "buy", rng.choice(rel["buy"]), rng.choice([1, 2, 3, 5, 10, 20])]
        elif o == "sell":
            step = ["market", "sell", rng.choice(sp.goods), rng.choice([1, 2, 3, 5, 10, 20, 50])]
    if step is None:
        return None
    _place(rng, g, diag, step, tick)
    return what


def _resite(sp, g, li, i, site):
    """Move the building of a lane step to another site; steps about that building follow it."""
    ty, x, y = g["lanes"][li][i][1:4]
    from . import ties
    ties.relocate(g, sp, ty, x, y, site[0], site[1])    # (with the buildings tied to it)


def _near(rng, g):
    b = [s for lane in g["lanes"] for s in lane if s[0] == "build"]
    if not b:
        return None
    s = rng.choice(b)
    return (s[2], s[3])


def _aim_works(rng, sp, g, diag, readout):
    """A "works" hint: one building drawn evenly over the range of `readout` (_spread), then one
    change on it (_on_building). "works", or None when nothing could be changed."""
    rows = [r for r in works_rows(diag) if r["kind"]]
    if not rows or readout not in WORKS_READOUTS:
        return None
    r = _spread(rng, rows, [_works_value(r, readout) for r in rows])
    return "works" if _on_building(rng, sp, g, diag, r) else None


def _aim_ledger(rng, sp, g, diag, readout):
    """A "ledger" hint: one good drawn evenly over the range of `readout`, then one change about
    that good, drawn evenly from those that apply. "ledger", or None."""
    ledger = (diag or {}).get("ledger") or {}
    if not ledger or readout not in LEDGER_READOUTS:
        return None
    goods = sorted(ledger)
    good = _spread(rng, goods, [_ledger_value(ledger[k], readout) for k in goods])
    rows = [r for r in works_rows(diag) if r["kind"] and good in (r["good"], r["input"])]
    options = ["wait"] + (["building"] if rows else []) + (["buy", "sell"] if good in sp.goods else [])
    o = rng.choice(options)
    if o == "building":
        return "ledger" if _on_building(rng, sp, g, diag, rng.choice(rows)) else None
    if o == "wait":
        lane = g["lanes"][rng.randrange(len(g["lanes"]))] if g["lanes"] else None
        if lane is None:
            g["lanes"].append([])
            lane = g["lanes"][0]
        lane.insert(rng.randint(0, len(lane)), _wait_on(rng, good))
        return "ledger"
    _place(rng, g, diag, ["market", o, good, rng.choice([1, 2, 3, 5, 10, 20, 50])], rng.randint(1, END - 1))
    return "ledger"


def _wait_on(rng, what):
    """A wait on `what` (a good, or an "unstaffed:KIND" sign), its number and mode drawn as Space.wait
    draws them: a good's amount evenly over its size (log scale), a sign's count over its range."""
    if what.startswith("unstaffed:"):
        mode = rng.choice(["", "below"])
        n = rng.randint(1, 12)
    else:
        mode = rng.choice(["", "", "below", "up", "down", "still"])
        if mode == "still":
            return ["wait", what, int(math.exp(rng.uniform(math.log(50), math.log(3000)))), mode]
        n = int(math.exp(rng.uniform(math.log(2), math.log(5000 if mode in ("", "below") else 1000))))
    return ["wait", what, n, mode] if mode else ["wait", what, n]


def _on_building(rng, sp, g, diag, r):
    """One change on the building of works row `r`, drawn evenly from those that apply: move it,
    remove it, another of its type beside or near it, its kind to sleep or awake, a wait on it.
    True when the plan changed."""
    kind, x, y = r["kind"], r["x"], r["y"]
    # The step that built it: a lane step (or a timed one) of a type of that kind at x, y.
    lanes = [(li, i) for li, lane in enumerate(g["lanes"]) for i, s in enumerate(lane)
             if s[0] == "build" and (s[2], s[3]) == (x, y) and sp.types.get(s[1], {}).get("kind") == kind]
    timed = [(e[1], j) for j, e in enumerate(g.get("timed", []))
             if e[1][0] == "build" and (e[1][2], e[1][3]) == (x, y) and sp.types.get(e[1][1], {}).get("kind") == kind]
    found = lanes[0] if lanes else None
    step = g["lanes"][found[0]][found[1]] if found else (timed[0][0] if timed else None)
    types = [step[1]] if step else [t for t in sp.buildable if sp.types[t].get("kind") == kind]
    options = []
    if step:
        options += ["move", "remove"]
    if types:
        options.append("add")
    if kind in sp.sleep_kinds:
        options.append("sleep")
    whats = [w for w in (r["good"], r["input"]) if w] + [f"unstaffed:{kind}"]
    if found:
        options.append("wait")
    if not options:
        return False
    o = rng.choice(options)
    if o == "move":
        ty = step[1]
        site = sp.site(rng, ty, near=(x, y) if rng.random() < 0.5 else None)
        if site is None:
            return False
        if found:
            _resite(sp, g, found[0], found[1], site)
        else:
            _move_timed(sp, g, step, site)
        return True
    if o == "remove":
        if found:
            del g["lanes"][found[0]][found[1]]
        else:
            del g["timed"][timed[0][1]]
        return True
    if o == "add":
        ty = rng.choice(types)
        if ty in sp.lattice or rng.random() < 0.5:
            nx, ny = sp.beside(rng, ty, (x, y))
            new = ["build", ty, nx, ny]
        else:
            new = sp.build(rng, ty, near=(x, y))
        if new is None:
            return False
        if found:
            lane = g["lanes"][found[0]]
            lane.insert(rng.randint(found[1] + 1, len(lane)), new)
        else:
            _place(rng, g, diag, new, rng.randint(1, END - 1))
        return True
    if o == "sleep":
        _place(rng, g, diag, ["sleep", kind, rng.randint(0, 1)], rng.randint(1, END - 1))
        return True
    g["lanes"][found[0]].insert(found[1] + rng.randint(0, 1), _wait_on(rng, rng.choice(whats)))
    return True


def _move_timed(sp, g, step, site):
    """_resite for a timed build step: the step moves in place, steps about its building follow it."""
    ty, x, y = step[1:4]
    from . import ties
    ties.relocate(g, sp, ty, x, y, site[0], site[1])    # (waits, rules and tied buildings follow too)
