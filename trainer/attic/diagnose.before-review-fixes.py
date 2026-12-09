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
"""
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
    return {"hints": hints, "blocked": blocked, "ticks": {str(k): v for k, v in res.lane_ticks.items()}}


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
    _, ty, x, y = g["lanes"][li][i]
    g["lanes"][li][i] = ["build", ty, site[0], site[1]]
    kind = sp.types.get(ty, {}).get("kind")
    for st in [st for lane in g["lanes"] for st in lane] + [e[1] for e in g.get("timed", [])]:
        if st[0] in ("delete", "choose") and st[1] == kind and (st[2], st[3]) == (x, y):
            st[2], st[3] = site[0], site[1]


def _near(rng, g):
    b = [s for lane in g["lanes"] for s in lane if s[0] == "build"]
    if not b:
        return None
    s = rng.choice(b)
    return (s[2], s[3])
