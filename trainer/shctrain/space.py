"""What the bot may choose from: mechanics, no strategy.

A Space is data: the building types it may place (with size and cost), where each can be placed at
the start of the game (sites, from the game's own placement check), the goods it may trade and the
levels of tax and rations. `build_space.py` makes the file from the game; the search only samples
from it. Nothing here says what is worth building.
"""
import json
import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))
TWINS = True        # (False, search --no-twins: types that differ only in looks are offered once)
# R (search --home R): a building's spot is within R tiles of the player's own first stockpile, on
# either axis. The rest of the map is not offered: a town is built at home. None: the whole map.
HOME = None
DEFAULT = os.path.join(HERE, "space_awlub.json")
END = 24_000
# What each building's worker walks to, besides the building itself (atlas/mechanics:
# raw_materials.md, food.md): the thing it gathers and the store it delivers to or fetches from.
# A longer walk is fewer trips (for instance hops: one trip takes 930 + 29.6 ticks per tile).
STORES = {52: "stockpile", 80: "granary", 81: "armory"}
WALKS = {51: ["trees", "stockpile"], 55: ["stone", "stockpile"], 90: ["stockpile"],
         70: ["stockpile"], 71: ["stockpile"], 72: ["granary"], 73: ["granary"], 78: ["granary"],
         74: ["stockpile"], 75: ["stockpile", "granary"], 76: ["stockpile"], 92: ["stockpile"],
         50: ["stockpile", "armory"], 82: ["stockpile", "armory"], 83: ["stockpile", "armory"],
         84: ["stockpile", "armory"], 85: ["stockpile", "armory"]}


def _gap(a, b):
    """Tiles between two squares (x, y, size), walking in 8 directions: 0 when they touch."""
    dx = max(0, b[0] - (a[0] + a[2]), a[0] - (b[0] + b[2]))
    dy = max(0, b[1] - (a[1] + a[2]), a[1] - (b[1] + b[2]))
    return max(dx, dy)


class Space:
    def __init__(self, path=DEFAULT):
        d = json.load(open(path))
        self.types = {int(t): v for t, v in d["types"].items()}          # type -> {name, size, kind, cost}
        self.sites = {int(t): [tuple(s) for s in v] for t, v in d["sites"].items()}
        self.lattice = {int(t): v for t, v in d.get("lattice", {}).items()}   # types placed next to their own kind
        # The whole map (scan_map.py), in place of the old box of it: a list for each footprint size
        # on ordinary ground, and one for each type that needs special ground. Types placed next to
        # their own kind (stockpile, granary) keep the sites beside the start's.
        whole = os.path.join(os.path.dirname(os.path.abspath(path)), "sites_awlub.json")
        if os.path.exists(whole) and path == DEFAULT:
            w = json.load(open(whole))
            by_size = {int(k): [tuple(s) for s in v] for k, v in w["by_size"].items()}
            by_type = {int(k): [tuple(s) for s in v] for k, v in w["by_type"].items()}
            for t, v in self.types.items():
                if t in self.lattice:
                    continue
                got = by_type.get(t) or by_size.get(v["size"])
                if got:
                    self.sites[t] = got
        self.goods = d["goods"]                                          # tradable goods (names)
        self.choices = {int(k): v for k, v in d.get("choices", {}).items()}   # kind -> production choice values
        self.buildable = [t for t in self.types if self.sites.get(t) or t in self.lattice]
        if not TWINS:
            # Of types that differ only in looks (the same kind of thing, the same price, the same
            # ground taken: five statues, twelve gardens of three sizes) one is kept: the lowest.
            seen = {}
            for t in sorted(self.buildable):
                seen.setdefault((self.types[t]["kind"], tuple(self.types[t].get("cost") or ()), self.types[t]["size"]), t)
            self.buildable = [t for t in self.buildable if t in seen.values()]
        ground = d.get("ground") or {}                                   # add_ground.py
        self.start_pile = ground.get("start_stockpile")
        if HOME and self.start_pile:
            px, py, cut = self.start_pile[0], self.start_pile[1], {}
            for t, v in self.sites.items():         # (types share a list: cut each list once)
                if id(v) not in cut:
                    cut[id(v)] = [s for s in v if max(abs(s[0] - px), abs(s[1] - py)) <= HOME]
                self.sites[t] = cut[id(v)]
            self.buildable = [t for t in self.buildable if self.sites.get(t) or t in self.lattice]
        self.ground = {"trees": [(x, y, 1) for x, y in ground.get("trees", [])],
                       "stone": [(x, y, 1) for x, y in ground.get("stone", [])]}
        whole = os.path.join(os.path.dirname(os.path.abspath(__file__)), "map_awlub.json")
        if os.path.exists(whole):               # the whole map's trees and stone, not only the old box's
            m = json.load(open(whole))
            self.ground = {"trees": [(o[1], o[2], 1) for o in m.get("objects", []) if o[5] == 3] or self.ground["trees"],
                           "stone": [(r[0], r[1], 1) for r in m.get("stone", [])] or self.ground["stone"]}
        self._to_ground = {}
        self._grids = {}
        self.sleep_kinds = sorted({v["kind"] for v in self.types.values() if v.get("kind") and v["kind"] <= 90})   # the game's sleep command takes kinds 0..90

    # --- the ground: how far a building's worker walks ---
    def stores(self, g):
        """Where the plan's stores are: {"stockpile"|"granary"|"armory": [(x, y, size)]}."""
        out = {"stockpile": [tuple(self.start_pile)] if self.start_pile else [], "granary": [], "armory": []}
        steps = [s for lane in g["lanes"] for s in lane] + [e[1] for e in g.get("timed", [])]
        for s in steps:
            if s[0] == "build" and s[1] in STORES:
                out[STORES[s[1]]].append((s[2], s[3], self.types[s[1]]["size"]))
        return out

    def walk(self, ty, x, y, stores):
        """Tiles a worker of a building of type `ty` at x, y walks one way: to what it gathers plus
        to its store (the nearest of each, straight: on open ground that is the walking length,
        map.md). None when the type walks nowhere or the plan has no such store."""
        if ty not in WALKS or not self.start_pile:
            return None
        me, total = (x, y, self.types[ty]["size"]), 0
        for what in WALKS[ty]:
            if what in self.ground:
                key = (ty, x, y, what)
                if key not in self._to_ground:
                    self._to_ground[key] = min((_gap(me, p) for p in self.ground[what]), default=None)
                d = self._to_ground[key]
            else:
                d = min((_gap(me, p) for p in stores.get(what, [])), default=None)
            if d is None:
                return None
            total += d
        return total

    # --- sampling (uniform: the search decides what is good) ---
    def site(self, rng, ty, near=None, radius=None):
        """A site for a type: anywhere it can be placed, or the closest few to `near`."""
        sites = self.sites.get(ty) or []
        if not sites:
            return None
        if near is None:
            return rng.choice(sites)
        r = radius or 12
        grid = self._grids.get(id(sites))           # sites by 16-tile square (lists of 70,000)
        if grid is None:
            grid = self._grids[id(sites)] = {}
            for st in sites:
                grid.setdefault((st[0] >> 4, st[1] >> 4), []).append(st)
        cells = [grid.get((cx, cy), ()) for cx in range((near[0] - r) >> 4, ((near[0] + r) >> 4) + 1)
                 for cy in range((near[1] - r) >> 4, ((near[1] + r) >> 4) + 1)]
        close = [s for c in cells for s in c if abs(s[0] - near[0]) <= r and abs(s[1] - near[1]) <= r]
        return rng.choice(close) if close else min(sites, key=lambda s: (s[0] - near[0]) ** 2 + (s[1] - near[1]) ** 2)

    def beside(self, rng, ty, at):
        """A tile next to a building of the same type at `at`: its footprint apart, in a random direction."""
        n = self.lattice.get(ty) or self.types[ty]["size"] or 1
        dx, dy = rng.choice([(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)])
        x, y = at[0] + dx * n, at[1] + dy * n
        if HOME and self.start_pile:        # (a neighbour of a building at the edge of home stays at home)
            px, py = self.start_pile[:2]
            x, y = min(max(x, px - HOME), px + HOME), min(max(y, py - HOME), py + HOME)
        return (x, y)

    def build(self, rng, ty=None, near=None):
        if ty is None:          # a kind first, then one of its looks (12 garden types are one kind)
            kinds = sorted({self.types[t]["kind"] for t in self.buildable})
            k = rng.choice(kinds)
            ty = rng.choice([t for t in self.buildable if self.types[t]["kind"] == k])
        s = self.site(rng, ty, near)
        if s is None:
            return None
        return ["build", ty, s[0], s[1]]

    def control(self, rng, lane=True):
        """A step that is not a building."""
        from . import genome as G
        kinds = ["tax", "rations", "market", "sleep"] + (["wait"] * 2 if lane and not G.NO_WAITS else [])
        k = rng.choice(kinds)
        if k == "tax":
            return ["tax", rng.randint(0, 11)]
        if k == "rations":
            return ["rations", rng.randint(0, 4)]
        if k == "market":
            return ["market", rng.choice(["buy", "sell"]), rng.choice(self.goods), rng.choice([1, 1, 2, 3, 5, 10, 20, 50])]
        if k == "sleep":
            return ["sleep", rng.choice(self.sleep_kinds), rng.randint(0, 1)]
        return self.wait(rng)

    # What a wait can look at besides a good: numbers a player reads off the screen at a glance.
    # (low, high) for "at least" / "below", and for "up" / "down" (None: those make no sense).
    LOOKS = {"people": ((5, 400), (2, 60)), "popularity": ((1, 100), (2, 40)), "food": ((1, 1500), (5, 300)),
             "mood": ((-20, 12), None), "beds": ((0, 40), None), "unstaffed": ((1, 12), None),
             "piles": ((0, 24), None), "idle": ((0, 24), None), "ale_coverage": ((1, 100), None), "blessed": ((1, 100), None),
             "granary_room": ((0, 500), None), "armory_room": ((0, 100), None),
             "housing": ((8, 500), None), "jobs": ((1, 400), None), "jobs_open": ((0, 30), None),
             "work_speed": ((50, 150), None), "pop_food": ((-8, 11), None), "pop_tax": ((-24, 7), None),
             "pop_crowding": ((-10, 0), None), "pop_fear": ((-5, 5), None), "pop_religion": ((0, 11), None),
             "pop_ale": ((0, 8), None),
             # (economy_data.md) months of food left x10; eaten, ale and drink this month and last;
             # the last tax day's gold and the gold a month at the current rate; popularity 0..10000
             # and its change over a month; peasants' longest wait at the fire; workers on a break.
             "food_months": ((0, 600), (5, 100)), "eaten_month": ((0, 600), None), "eaten_last": ((0, 600), None),
             "ale_month": ((0, 40), None), "ale_last": ((0, 40), None), "drink_month": ((0, 3000), None),
             "tax_last": ((-300, 600), None), "tax_rate": ((-300, 600), None),
             "popularity_exact": ((0, 10000), (100, 4000)), "popularity_change": ((-2000, 2000), None),
             "events": ((1, 5), None), "jobs_filled": ((1, 400), None), "peasants_hired": ((1, 600), None),
             "on_break": ((0, 30), None), "idle_longest": ((0, 5000), None),
             # (map_data.md) trees standing on the map, and within 20 tiles of the player's woodcutters' huts
             "trees": ((0, 3000), (5, 300)), "trees_near": ((0, 400), (2, 100)), "animals": ((0, 60), None)}

    # One building's readouts (the agent's `wait at:KIND:X:Y:FIELD`), with the range each can show.
    AT = {"delivered": (1, 200), "trips": (1, 50), "workers": (0, 3), "missing": (0, 3), "working": (0, 1),
          "asleep": (0, 1), "waiting": (0, 48), "progress": (0, 2800), "drink": (0, 800), "crop": (0, 20),
          "phase": (0, 8), "held": (0, 8)}

    def wait(self, rng, builds=None):
        """A wait step: ["wait", WHAT, N] (at least N), or with "below" / "up" / "down" / "still" after N
        (under N; risen or fallen by N since the step's turn came; unchanged for N ticks).
        `builds`: the plan's build steps so far, [type, x, y]: the wait may then look at one of them."""
        builds = builds or getattr(self, "plan_builds", None)     # (the mutations set it: see mutate.OPS)
        r = rng.random()
        if r < 0.2:
            return ["wait", "tick", rng.randint(1, END)]
        if builds and r < 0.4:              # one building of the plan
            ty, x, y = rng.choice(builds)
            field = rng.choice(list(self.AT))
            lo, hi = self.AT[field]
            if field == "held":
                field = f"held:{rng.choice(self.goods)}"
            what = f"at:{self.types[ty]['kind']}:{x}:{y}:{field}"
            mode = rng.choice(["", "below", "up", "down", "still"])
            n = int(math.exp(rng.uniform(math.log(50), math.log(3000)))) if mode == "still" else rng.randint(max(lo, 1), hi)
            return ["wait", what, n, mode] if mode else ["wait", what, n]
        if r < 0.45:                        # how many of a kind stand
            kind = rng.choice(sorted({v['kind'] for v in self.types.values()}))
            mode = rng.choice(["", "below"])
            n = rng.randint(1, 20)
            return ["wait", f"built:{kind}", n, mode] if mode else ["wait", f"built:{kind}", n]
        if r < 0.7:
            what = rng.choice(list(self.LOOKS))
            plain, moved = self.LOOKS[what]
            if what == "unstaffed" and rng.random() < 0.5:      # the sign over one kind of building
                what = f"unstaffed:{rng.choice(sorted({v['kind'] for v in self.types.values()}))}"
        else:
            what = rng.choice(["gold"] + self.goods)
            plain, moved = None, None
        mode = rng.choice(["", "", "below", "up", "down", "still"] if moved or plain is None else ["", "below"])
        if mode == "still":                 # unchanged for N ticks
            return ["wait", what, int(math.exp(rng.uniform(math.log(50), math.log(3000)))), mode]
        if plain is None:                   # a good: any amount, evenly over its size
            n = int(math.exp(rng.uniform(math.log(2), math.log(5000 if mode in ("", "below") else 1000))))
        else:
            lo, hi = moved if mode in ("up", "down") else plain
            n = rng.randint(lo, hi)
        return ["wait", what, n, mode] if mode else ["wait", what, n]
