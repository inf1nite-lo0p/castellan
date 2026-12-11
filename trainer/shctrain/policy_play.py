"""Play a game driven by the agent's policy network, or watch a plan game in teacher mode.

    w = Window(pid)
    spec = setup(w, space)                          # the action list; spec["n_obs"], spec["n_act"], spec["hash"]
    res, stats = play_policy(w, weights, rec, seed=1)   # rec: where the agent writes the record file
    res, stats = play_policy(w, weights, rec, seed=1, force=(K, A, None))   # decision K takes action A
    res, stats = watch_plan(w, genome, rec)         # the plan plays; its actions are recorded

Both go through evaluator.Window.play (the benchmark's settings preset, seed, tick-1 set-up lines,
snapshots, restart, wait for the end snapshot), with the policy's settings given first. The record
file is complete when play returns (the agent closes it at `until`, before that tick's snapshot).
Paths are this machine's (WSL) paths; the agent is given their Windows form.
"""
import subprocess

from shctrain import evaluator as E
from shctrain import policy_io as P


def winpath(path):
    return subprocess.run(["wslpath", "-w", path], capture_output=True, text=True, check=True).stdout.strip()


def setup(w, space, every=100, home=100, until=E.END, army=False, high=(), layout=False, wealth=False, info=False, hands=False, view=False, view_every=0, layout_every=0, ground=False, jobs=False, econ9=False):
    """Give the agent the action list (from a trainer Space) and the policy's settings; the spec.
    view_every / layout_every: the agent's `policy view|layout every N` (ticks; 0 every reading).
    ground: the agent's `policy ground` inputs (what ground is under his buildings).
    jobs: the agent's `policy jobs` inputs (the open jobs the game fills before a new one of each kind)."""
    w.a(P.space_command(space))
    w.a(f"policy every {every}")
    w.a(f"policy home {home}")
    w.a(f"policy until {until}")
    # (Always said, on or off: a window keeps what the run before it set.)
    w.a("policy high " + ("on " + " ".join(str(t) for t in high) if high else "off"))
    w.a("policy army " + ("on" if army else "off"))
    w.a("policy layout " + ("on" if layout else "off"))
    w.a("policy wealth " + ("on" if wealth else "off"))
    w.a("policy info " + ("on" if info else "off"))
    w.a("policy hands " + ("on" if hands else "off"))
    # view: False off; True every picture; a list of anchor names: pictures for those only.
    w.a("policy view " + ("off" if not view else "on" if view is True else "on " + " ".join(view)))
    _every(w, "view", view_every)
    _every(w, "layout", layout_every)
    _switch(w, "ground", ground)
    _switch(w, "jobs", jobs)
    # econ9: the agent's `policy econ9` input list (said last: it is made from all the others').
    _switch(w, "econ9", econ9)
    return w.a("policy spec")


def _switch(w, name, on):
    # (A newer agent's switch, which adds inputs: off is said only to an agent that has it; an
    # older one has nothing to turn off. On, to an agent without it, is an error.)
    try:
        w.a(f"policy {name} {'on' if on else 'off'}")
    except E.WindowError as e:
        if on or "policy takes" not in str(e):
            raise


def _every(w, name, n):
    # (`policy view|layout every N`: 0 is said only to an agent that has it; an older one makes
    # them at every reading anyway. N above 0, to an agent without it, is an error.)
    try:
        w.a(f"policy {name} every {int(n)}")
    except E.WindowError as e:
        if int(n) or "on or off" not in str(e):
            raise


def _washed(w):
    # (The window's first game after a load, or after one cut off, is not to be trusted:
    # evaluator.Window.wash. It is played with the policy off, so it writes no records.)
    if not w.clean:
        w.a("policy off")
        w.a("policy watch off")
        w.wash()


def play_policy(w, weights, record, seed=0, greedy=False, genome=None, force=None, end=None):
    """One game the network drives from tick 0 (the plan `genome`, default none, still runs: the
    tick-1 set-up lines always do). (Result, the agent's `policy stats`).
    force (K, A, reseed or None): at decision K (0-based) the agent takes action A instead of
    drawing (`policy force`; reseed: the random stream after K starts from it, else it goes on as
    in the game without the force). The record flags decision K forced (8), or "force not
    possible" (16) when A was masked or a build found no tile: the game then went on as drawn.
    end: the tick the game is played to (default the benchmark's)."""
    _washed(w)
    w.a("policy watch off")
    w.a(f"policy load {winpath(weights)}")
    w.a(f"policy seed {seed}")
    w.a(f"policy greedy {'on' if greedy else 'off'}")
    w.a(f"policy record {winpath(record)}")
    if force is not None:
        k, a, reseed = force
        w.a(f"policy force {int(k)} {int(a)}" + (f" reseed {int(reseed)}" if reseed is not None else ""))
    w.a("policy on")
    try:
        res = w.play(genome or {"lanes": [], "timed": []}, end=end)
        return res, w.a("policy stats")
    finally:
        w.a("policy off")
        if force is not None:
            # (A game cut off before its first decision leaves the force set for the next game.)
            w.a("policy force off")


def watch_plan(w, genome, record):
    """One plan game with teacher mode on. (Result, `policy stats`)."""
    _washed(w)
    w.a("policy off")
    w.a(f"policy watch {winpath(record)}")
    try:
        res = w.play(genome)
        return res, w.a("policy stats")
    finally:
        w.a("policy watch off")
