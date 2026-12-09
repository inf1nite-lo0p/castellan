"""Where a child's game can first differ from its parent's: the tick up to which the two games
are the same game, so that a child could be played from a save of its parent's game at that
tick and not from the start.

Judged from the parent's logged game (the tick each lane step ran: diag["ticks"]) and the two
plans alone, and always on the safe side (never later than the true first difference):

* A lane: the steps before the first one that differs ran alike. The first differing step is
  taken up when the step before it has run, so that tick is the lane's answer (a wait or a
  build waiting for its cost may act any time from then). A lane changed only past where the
  parent's game got to cannot differ at all.
* Timed steps: the earliest tick among those only one of the plans has.
* Rules are looked at from the first tick: any change in them means tick 0.
* Ties are not part of a game.
"""
from . import genome as G

NEVER = float("inf")


def _lane(pl, cl, ticks):
    """One lane: parent's steps, child's steps, the ticks the parent's steps ran at."""
    p = 0
    while p < len(pl) and p < len(cl) and pl[p] == cl[p]:
        p += 1
    if p == len(pl) == len(cl):
        return NEVER
    if p == 0:
        return 0
    if p - 1 >= len(ticks):         # the step before the change never ran in the parent's game
        return NEVER
    return ticks[p - 1]


def first_change(parent, ticks, child):
    """The first tick at which child's game can differ from parent's (NEVER: the same game).
    parent, child: genomes; ticks: {lane: [tick of each step that ran]} of the parent's game."""
    t = NEVER
    pl, cl = parent["lanes"][:G.LANES], child["lanes"][:G.LANES]
    for li in range(max(len(pl), len(cl))):
        a = pl[li] if li < len(pl) else []
        b = cl[li] if li < len(cl) else []
        t = min(t, _lane(a, b, ticks.get(str(li), ticks.get(li, []))))
    timed = lambda g: {(int(k), G.command(s)) for k, s in g.get("timed", []) if s[0] != "wait"}
    only = timed(parent) ^ timed(child)
    if only:
        t = min(t, min(k for k, _ in only))
    rules = lambda g: [G.rule_command(i, r) for i, r in enumerate(g.get("rules") or [])]
    if rules(parent) != rules(child):
        t = 0
    return t
