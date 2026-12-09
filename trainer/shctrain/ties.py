"""Buildings placed in relation to something: a tie says "this building stands at this offset
from that one" (another building of the plan, or a thing on the map: a tree, a stone or iron
tile, the keep, the first stockpile).

Why: a plan names tiles, and to the search every change of a tile is alike, whether a hut moves
one tile or to the other end of the map, and a farm does not follow the granary it was built
for. With ties, moving a building takes the buildings tied to it along (each to the site nearest
to its old offset), a tied building can be nudged (its offset changes a little) or given another
anchor of the same sort (the same offset from another tree), and a plan can add a building
beside an anchor. Which anchor and which offset is drawn evenly: a tie says where, never what
is worth being near.

A genome keeps them in "ties": [{"of": [type, x, y], "to": ["b", type, x, y] | ["f", name, i],
"d": [dx, dy]}]. The build steps keep their plain tiles (always the resolved place), so the rest
of the trainer and the game see nothing new; ties only steer the mutations, and are not part of
`genome.key` (two plans with the same steps are the same game).
"""
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
_FEATURES = None


def features():
    """The map's things a building can be tied to: {name: [(x, y)]} (shctrain/map_awlub.json)."""
    global _FEATURES
    if _FEATURES is None:
        f = {"tree": [], "stone": [], "iron": [], "keep": [], "pile": []}
        path = os.path.join(HERE, "map_awlub.json")
        if os.path.exists(path):
            m = json.load(open(path))
            f["tree"] = [(o[1], o[2]) for o in m.get("objects", []) if o[5] == 3]
            f["stone"] = [(r[0], r[1]) for r in m.get("stone", [])]
            f["iron"] = [(r[0], r[1]) for r in m.get("iron", [])]
            me = next((p for p in m.get("players", []) if p[0] == m.get("player", 1)), None)
            if me:
                f["keep"], f["pile"] = [(me[1], me[2])], [(me[5], me[6])]
        _FEATURES = {k: v for k, v in f.items() if v}
    return _FEATURES


def steps(g):
    """Every step of the plan (the lists themselves)."""
    out = [st for lane in g["lanes"] for st in lane] + [e[1] for e in g.get("timed", [])]
    return out + [st for r in g.get("rules") or [] for st in r["do"]]


def builds(g):
    return [st for st in steps(g) if st[0] == "build"]


def anchor(g, to):
    """Where a tie's anchor is, or None when it is gone."""
    if to[0] == "f":
        pts = features().get(to[1]) or []
        return pts[to[2]] if 0 <= to[2] < len(pts) else None
    return (to[2], to[3]) if any(st[1:4] == to[1:4] for st in builds(g)) else None


def nearest(sp, ty, x, y):
    """The site of a type nearest to a tile (None when the type has none)."""
    sites = sp.sites.get(ty) or []
    if not sites:
        return None
    for r in (3, 8, 20, 60):
        grid = sp._grids.get(id(sites))
        if grid is None:
            sp.site(_Zero(), ty, near=(x, y))
            grid = sp._grids[id(sites)]
        close = [s for cx in range((x - r) >> 4, ((x + r) >> 4) + 1) for cy in range((y - r) >> 4, ((y + r) >> 4) + 1)
                 for s in grid.get((cx, cy), ()) if abs(s[0] - x) <= r and abs(s[1] - y) <= r]
        if close:
            return min(close, key=lambda s: ((s[0] - x) ** 2 + (s[1] - y) ** 2, s))
    return min(sites, key=lambda s: ((s[0] - x) ** 2 + (s[1] - y) ** 2, s))


class _Zero:
    def choice(self, seq):
        return seq[0]


def relocate(g, sp, ty, x, y, nx, ny, _seen=None):
    """Move the plan's building of type `ty` from x, y to nx, ny: its build step, the steps and
    waits about it, its own tie, and the buildings tied to it (each to the site nearest to its
    offset from the new place, and so on down)."""
    seen = _seen if _seen is not None else set()
    if (ty, x, y) in seen or (x, y) == (nx, ny):
        return
    seen.add((ty, x, y))
    seen.add((ty, nx, ny))      # (a ring of ties must not come back to it at its new place)
    kind = sp.types.get(ty, {}).get("kind")
    for st in steps(g):
        if st[0] == "build" and st[1:4] == [ty, x, y]:
            st[2], st[3] = nx, ny
        elif st[0] in ("delete", "choose") and st[1] == kind and (st[2], st[3]) == (x, y):
            st[2], st[3] = nx, ny
    old, new = f"at:{kind}:{x}:{y}:", f"at:{kind}:{nx}:{ny}:"
    for st in steps(g):
        if st[0] == "wait" and isinstance(st[1], str) and st[1].startswith(old):
            st[1] = new + st[1][len(old):]
    for r in g.get("rules") or []:
        w = r.get("when")
        if w and isinstance(w[0], str) and w[0].startswith(old):
            w[0] = new + w[0][len(old):]
    moved = []
    for t in g.get("ties") or []:
        if t["of"] == [ty, x, y]:
            t["of"] = [ty, nx, ny]
            if _seen is None:               # moved by hand: its offset is what it now is
                a = anchor(g, t["to"])
                if a:
                    t["d"] = [nx - a[0], ny - a[1]]
        if t["to"][0] == "b" and t["to"][1:4] == [ty, x, y]:
            t["to"] = ["b", ty, nx, ny]
            moved.append(t)
    for t in moved:
        cty, cx, cy = t["of"]
        s = nearest(sp, cty, nx + t["d"][0], ny + t["d"][1])
        if s:
            relocate(g, sp, cty, cx, cy, s[0], s[1], seen)


def loops(g, of, to):
    """Whether tying building `of` to anchor `to` would close a ring (of -> ... -> of)."""
    by = {tuple(t["of"]): t["to"] for t in g.get("ties") or []}
    seen = {tuple(of)}
    while to and to[0] == "b":
        b = tuple(to[1:4])
        if b in seen:
            return True
        seen.add(b)
        to = by.get(b)
    return False


def clean(g):
    """Drop the ties whose building or anchor the plan no longer has; one tie a building."""
    if not g.get("ties"):
        g.pop("ties", None)
        return g
    have = {tuple(st[1:4]) for st in builds(g)}
    out, done = [], set()
    for t in g["ties"]:
        of = tuple(t["of"])
        if of in have and of not in done and anchor(g, t["to"]) and not (t["to"][0] == "b" and tuple(t["to"][1:4]) == of):
            out.append(t)
            done.add(of)
    kept = []
    for t in out:                           # no rings: a tie that closes one is dropped
        g["ties"] = kept
        if not loops(g, t["of"], t["to"]):
            kept.append(t)
    g["ties"] = out = kept
    if not out:
        del g["ties"]
    return g


def _free(g):
    tied = {tuple(t["of"]) for t in g.get("ties") or []}
    return [st for st in builds(g) if tuple(st[1:4]) not in tied]


def _pick_anchor(rng, g, but=None):
    """An anchor drawn evenly over the sorts there are (another building, or each map feature), then
    evenly within the sort: ("b", type, x, y) or ("f", name, i), with its tile."""
    others = [st for st in builds(g) if st[1:4] != but]
    sorts = (["b"] if others else []) + sorted(features())
    if not sorts:
        return None, None
    s = rng.choice(sorts)
    if s == "b":
        st = rng.choice(others)
        return ["b", st[1], st[2], st[3]], (st[2], st[3])
    i = rng.randrange(len(features()[s]))
    return ["f", s, i], features()[s][i]


# --- the mutations (names start with tie_; all return True when the genome changed) ---
def tie_add(rng, sp, g):
    """Tie a building that has no tie to an anchor, where it stands (its offset is what it is)."""
    free = _free(g)
    if not free:
        return False
    st = rng.choice(free)
    to, at = _pick_anchor(rng, g, but=st[1:4])
    if to is None or loops(g, st[1:4], to):
        return False
    g.setdefault("ties", []).append({"of": st[1:4], "to": to, "d": [st[2] - at[0], st[3] - at[1]]})
    return True


def tie_drop(rng, sp, g):
    if not g.get("ties"):
        return False
    g["ties"].pop(rng.randrange(len(g["ties"])))
    return True


def tie_nudge(rng, sp, g):
    """A tied building a little nearer to or further from its anchor (its offset changes by up to 3)."""
    if not g.get("ties"):
        return False
    t = rng.choice(g["ties"])
    a = anchor(g, t["to"])
    d = [t["d"][0] + rng.randint(-3, 3), t["d"][1] + rng.randint(-3, 3)]
    ty, x, y = t["of"]
    s = nearest(sp, ty, a[0] + d[0], a[1] + d[1]) if a else None
    if not s or (s[0], s[1]) == (x, y):
        return False
    t["d"] = d
    relocate(g, sp, ty, x, y, s[0], s[1], set())
    return True


def tie_retarget(rng, sp, g):
    """A tied building at the same offset from another anchor of the same sort (another tree,
    another building)."""
    if not g.get("ties"):
        return False
    t = rng.choice(g["ties"])
    ty, x, y = t["of"]
    if t["to"][0] == "f":
        n = len(features()[t["to"][1]])
        if n < 2:
            return False
        to = ["f", t["to"][1], rng.choice([i for i in range(n) if i != t["to"][2]])]
    else:
        others = [st for st in builds(g) if st[1:4] not in (t["of"], t["to"][1:4])]
        if not others:
            return False
        st = rng.choice(others)
        to = ["b", st[1], st[2], st[3]]
        rest = [u for u in g["ties"] if u is not t]
        if loops(dict(g, ties=rest), t["of"], to):
            return False
    a = anchor(g, to)
    s = nearest(sp, ty, a[0] + t["d"][0], a[1] + t["d"][1])
    if not s or (s[0], s[1]) == (x, y):
        return False
    t["to"] = to
    relocate(g, sp, ty, x, y, s[0], s[1], set())
    return True


def tie_build(rng, sp, g):
    """A new building beside an anchor (within 8 tiles of it), tied to it; in a lane at a random place."""
    to, at = _pick_anchor(rng, g)
    if to is None:
        return False
    kinds = sorted({sp.types[t]["kind"] for t in sp.buildable})     # a kind first, as Space.build does
    k = rng.choice(kinds)
    ty = rng.choice([t for t in sp.buildable if sp.types[t]["kind"] == k])
    if ty in sp.lattice:
        return False
    d = [rng.randint(-8, 8), rng.randint(-8, 8)]
    s = nearest(sp, ty, at[0] + d[0], at[1] + d[1])
    if not s or any(st[1:4] == [ty, s[0], s[1]] for st in builds(g)):
        return False
    lane = rng.choice(g["lanes"])
    lane.insert(rng.randint(0, len(lane)), ["build", ty, s[0], s[1]])
    g.setdefault("ties", []).append({"of": [ty, s[0], s[1]], "to": to, "d": [s[0] - at[0], s[1] - at[1]]})
    return True


OPS = {"tie_add": tie_add, "tie_drop": tie_drop, "tie_nudge": tie_nudge, "tie_retarget": tie_retarget,
       "tie_build": tie_build}
