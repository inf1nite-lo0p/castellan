"""A plan as the search sees it.

A genome is {"lanes": [[step, ...], ...], "timed": [[tick, step], ...]}:

* lanes: build orders with no ticks. The game runs the step at the head of each lane on the first
  tick it can (a building: when its cost is in the stores), all lanes side by side: the agent's
  `queue`. Changing one step does not break the timing of the rest.
* timed: steps on exact ticks (`at`), for things that are about the clock, like the end of the game.
* rules (optional; a genome without it has none): repeating rules, the agent's `rule`:
  {"when": [WHAT, N] or [WHAT, N, MODE], "every": TICKS, "times": N or null, "do": [step, ...]}.
  Whenever WHAT is as a wait would ask (MODE "below" / "up" / "down" / "still"; up, down and still
  count from the rule's last firing) and at least `every` ticks (20 or more) have passed since it
  last fired, the rule fires: its steps run one a tick, in order, like a lane's (no waits inside),
  at most `times` times (null: no limit). At most MAX_RULES rules of 1..=MAX_RULE_ACTIONS steps.

A step is a list: ["build", TYPE, X, Y] (or with a fifth item R: on the nearest free tile within R), ["tax", 0..11], ["rations", 0..4],
["market", "buy"|"sell", GOOD, BATCHES], ["sleep", KIND, 0|1], ["gap", 0|1|2] (the gap the policy keeps
around the buildings it places from then on: the move of `policy layout on`, replayed; not the game's),
["delete", KIND, X, Y] (the building of that kind built at X, Y), ["choose", KIND, X, Y, CHOICE]
(what a workshop at X, Y makes: the game's production choice); with `policy hands on`'s moves replayed:
["deleteof", TYPE, "newest"|"oldest"|"idle"], ["make", TYPE, GOOD], ["side", SIDE], ["reach", REACH]; and waits (lanes only):
["wait", WHAT, N] holds the lane until WHAT is at least N, ["wait", WHAT, N, "below"|"up"|"down"|"still"]
until it is under N, has risen / fallen by N since the step's turn came, or has not changed for N
ticks. WHAT is "tick", "people", a good, or another number a player reads off the screen: see
Space.LOOKS and the agent's `queue` help.

Plain lists and dicts, so a genome is JSON as it is. Nothing here knows what a good plan is.
"""
import hashlib
import json

LANES = 8
MAX_RULES = 16          # the agent's limits for rules
MAX_RULE_ACTIONS = 8
MIN_EVERY = 20


# (radius, types it does not apply to) when every build takes the nearest tile the game allows
# (search --near-all): a refused spot is then not something a plan can do, as it is not for a
# player, whose cursor shows red there. None: only a step that says so looks around.
NEAR_ALL = None


def command(step):
    """The agent's text for a step."""
    k = step[0]
    if k == "build" and NEAR_ALL and step[1] not in NEAR_ALL[1]:
        return f"build {step[1]} {step[2]} {step[3]} near {NEAR_ALL[0]}"
    if k == "build":
        # (["build", TYPE, X, Y, R]: at X, Y or, when the game refuses it there, the nearest tile
        # within R tiles where it allows it.)
        return f"build {step[1]} {step[2]} {step[3]}" + (f" near {int(step[4])}" if len(step) > 4 and step[4] else "")
    if k == "tax":
        return f"tax {step[1]}"         # (tax 0 quirk: see commands())
    if k == "rations":
        return f"rations {step[1]}"
    if k == "market":
        return f"market {step[1]} {step[2]} {step[3]}"
    if k == "sleep":
        return f"sleep {step[1]} {'on' if step[2] else 'off'}"
    if k == "gap":
        return f"gap {step[1]}"
    if k in ("side", "reach"):      # ["side", any|north|east|south|west], ["reach", near|mid|far]
        return f"{k} {step[1]}"
    if k == "deleteof":             # ["deleteof", TYPE, newest|oldest|idle]
        return f"deleteof {step[1]} {step[2]}"
    if k == "make":                 # ["make", TYPE, GOOD]: what the type's workshops make from now
        return f"make {step[1]} {step[2]}"
    if k == "delete":       # game command 29 [record, 50, stamp]: the agent fills record and stamp
        return f"commandat {step[1]} {step[2]} {step[3]} 29 0 50 0"
    if k == "choose":       # game command 33 [record, choice, stamp]
        return f"commandat {step[1]} {step[2]} {step[3]} 33 0 {step[4]} 0"
    if k == "wait":         # ["wait", WHAT, N] or ["wait", WHAT, N, "below"|"up"|"down"]
        return f"wait {step[1]} {step[3]} {step[2]}" if len(step) > 3 else f"wait {step[1]} {step[2]}"
    raise ValueError(f"unknown step {step!r}")


def rule_command(i, rule):
    """The agent's `rule` command for a genome's rule number i."""
    w = rule["when"]
    when = f"{w[0]} {w[2]} {w[1]}" if len(w) > 2 and w[2] else f"{w[0]} {w[1]}"
    times = f" times {int(rule['times'])}" if rule.get("times") else ""
    do = " ; ".join(command(s) for s in rule["do"])
    return f"rule #{i} every {int(rule['every'])}{times} when {when} do {do}"


# True when a lane has no waits at all (search --no-waits): a lane then never stands still.
# A wait on a condition may never come true; a wait for a tick buries every step put behind it
# later (econ4's first start: a lane of 20 steps with "wait until tick 22,343" as its second).
# What should happen "when ..." is a rule's work and what should happen at a tick is a timed
# step's: neither holds anything up.
NO_WAITS = False


def idle_wait(step):
    """A lane's wait (on a condition or on a tick)."""
    return step[0] == "wait"


# The marketplace's building type when a plan with no marketplace in it cannot give market orders
# (search --needs-market): a player without one has nothing to click. None: it can (and the game
# refuses each).
MARKET = None


def commands(genome):
    """The plan as agent commands: `queue #LANE ...` and `at TICK ...`."""
    if MARKET is not None:
        steps = [s for l in genome["lanes"] for s in l] + [e[1] for e in genome.get("timed", [])] \
            + [s for r in genome.get("rules") or [] for s in r["do"]]
        if any(s[0] == "market" for s in steps) and not any(s[0] == "build" and s[1] == MARKET for s in steps):
            # The orders stay in the plan (they wake when a marketplace is added to it) and are
            # not given: a lane's order becomes a wait that is over at once, so the lane's steps
            # keep their numbers; a rule keeps its number too.
            idle = lambda s: ["wait", "tick", 0] if s[0] == "market" else s
            rules = [dict(r, do=[s for s in r["do"] if s[0] != "market"]) for r in genome.get("rules") or []]
            genome = {"lanes": [[idle(s) for s in l] for l in genome["lanes"]],
                      "timed": [e for e in genome.get("timed", []) if e[1][0] != "market"], "rules": rules}
    # tax 0 quirk: the game ignores `tax 0` when it is a game's first tax command (a fresh game's
    # committed level is already 0 while the level in force is 3: fear.md). Setting the level in
    # force first changes nothing else and makes every later tax step do what it says.
    out = ["at 1 tax 3"]
    for i, lane in enumerate(genome["lanes"][:LANES]):
        out += [f"queue #{i} {command(s)}" for s in lane]
    for tick, step in sorted(genome.get("timed", []), key=lambda e: e[0]):
        if step[0] == "wait":
            continue
        out.append(f"at {int(tick)} {command(step)}")
    out += [rule_command(i, r) for i, r in enumerate(genome.get("rules") or []) if r["do"]]
    return out


def key(genome):
    """A stable id of what the genome does (equal plans, equal keys)."""
    return hashlib.sha1("\n".join(commands(genome)).encode()).hexdigest()[:16]


def size(genome):
    return (sum(len(l) for l in genome["lanes"]) + len(genome.get("timed", []))
            + sum(len(r["do"]) for r in genome.get("rules") or []))


def copy(genome):
    return json.loads(json.dumps(genome))
