"""A run in which a network learns to play (econ5 on): play a round of games, learn, repeat.

    python -m shctrain.rl teach RUN --from econ4 econ3 --top 300 --pids ...   # old plan games -> imitation records
    python -m shctrain.rl clone RUN                                            # the network learns to imitate them
    python -m shctrain.rl play RUN --pids ... [--rounds N] [--resume]          # play, learn, repeat

Run with the .venv-learn environment (torch). The game-side agent plays whole games with the
network (policy mode) and writes one record file a game; learn.py makes the next network from a
round's records. A run's folder (runs/train/RUN):
    settings.json   what the run was started with (a resume uses it)
    games.jsonl     one line a game: id, round, seed, score [value, gold, people], what it did
    rounds.jsonl    one line a round: scores, what learning did, how much the curiosity bonus weighed
    net.pt          the networks and their optimisers (the newest); weights.bin the agent's file
    teach/          imitation records (teacher mode);  rec/ the games' record files (all kept)
The limits are the agent's and the space's: only possible actions are offered, look-alikes once,
buildings at home (--home), no market without a marketplace.
"""
import argparse
import concurrent.futures as cf
import json
import os
import shutil
import sys
import time

import numpy as np
import torch

from . import evaluator as E
from . import learn as L
from . import policy_io as P
from . import policy_play as PP
from . import search as S
from . import space as SPACE
from .paths import RUNS

DEFAULTS = {"every": 100, "home": 100, "hidden": 256, "games": 128, "lr": 3e-4, "entropy": 0.01,
            "curiosity": 0.003, "epochs": 10, "batch": 512, "quiet": 0.9, "seed": 5, "kl": 0.01, "lam": 0.95, "tree": False,
            # army: the goal is the horse archers he could hire at the end (the agent's `policy army`),
            # and the mercenary post is in his list; high: types he may also build on cut-off high
            # ground ("54,77"; "" none)
            "army": False, "high": "",
            # moods: the spread of a game's lean for or against each group of moves (0: none; needs
            # tree); moody: the share of a round's games played with one (the rest are his plain play)
            "moods": 0.0, "moody": 0.5,
            # goal: "" gold and people (search.value); "people": the people in his town at the end.
            # warm: for a run's first rounds only the value network learns (a network brought from
            # another goal: its sense of a town's worth must be learned again before it steers him)
            # "wealth": people and wealth (his gold and the goods in his stores at the game's selling
            # prices) by the old rule (search.value with wealth for gold).
            # rest: ticks the game is played on after his last decision, with nothing acting, before
            # the count (a town that cannot keep itself loses people there).
            # layout: he may set the gap his buildings keep (the agent's `policy layout`).
            "goal": "", "warm": 0, "rest": 0, "layout": False,
            # norm: his networks read each input levelled (less its usual value, over its usual
            # spread, taken from his own games each round: learn.Scaled); the agent's file is unchanged.
            "norm": False,
            # info: the agent's `policy info` inputs; hands: the agent's `policy hands` moves
            # (delete, make, side, reach, lots of 50 and 100, builds near trees2/trees3/stone2/iron2)
            # and their inputs; view: the agent's `policy view` inputs ("" off, "all" every picture,
            # or the anchors pictured, "keep,stockpile,trees,last").
            "info": False, "hands": False, "view": "",
            # ground: the agent's `policy ground` inputs: per building type, the stone, iron and
            # farm tiles under his buildings of it (information only: no move changes).
            "ground": False,
            # jobs: the agent's `policy jobs` inputs: per type that takes workers, the open jobs
            # the game fills before a new one of its kind, and how many of those the waiting
            # peasants cannot fill (information only: no move changes).
            "jobs": False,
            # econ9: the agent's `policy econ9` input list (docs/econ9-plan.md, step 1): the
            # wrong inputs, copies and constants left out, the corrected ones in. A run made with
            # it cannot be continued without it (another input list).
            "econ9": False,
            # view_every / layout_every: the agent's `policy view|layout every N`: those inputs made
            # only at the first decision of each N-tick period and held between (0: every decision).
            "view_every": 0, "layout_every": 0,
            # branches: each round N more games, each a game of the round played again with one
            # decision forced by the neutral rule (branch.pick; runs/research/counterfactual-rollouts.md,
            # "use B"): practice in towns he seldom reaches. Only the decisions after the forced one
            # are learned from; the games stay out of the round's scores (0: none, as before).
            "branches": 0,
            # mood_step: a second, game-level learning step from the mood games (0: off). A mood is
            # a random lean on each group of moves for a whole game, so the mood games of the last
            # mood_rounds rounds are experiments: the score's slope along each group's lean is
            # measured (a least-squares fit over all groups at once), and a group whose slope is
            # clear (|z| >= mood_z) has its own number moved mood_step logits a point-per-logit of
            # slope, at most mood_cap a round. Every group is treated alike; none is named.
            "mood_step": 0.0, "mood_cap": 0.02, "mood_z": 3.0, "mood_rounds": 22,
            # mood_spikes: in a share mood_spiky of the mood games, this many groups of moves (drawn
            # uniformly among the middle groups: a build's type, a good bought or sold, ...) lean
            # mood_spike logits more, all game: a game with much more of one random thing, which a
            # small lean on a rarely chosen group never gives. From round mood_spikes_from on (so
            # an older game's mood is still what it was). 0: none.
            "mood_spikes": 0, "mood_spike": 0.0, "mood_spiky": 0.5, "mood_spikes_from": 0,
            # elite: his own best games as a second teacher (self-imitation; 0: off). The best
            # plain games of the last elite_rounds rounds (about the top twentieth, at most
            # elite_games) are kept, and every learning step also makes their choices more likely,
            # by this weight, each decision by how much better the game went from there than the
            # value network expected. The round's distance limit (kl) holds the whole step.
            "elite": 0.0, "elite_games": 48, "elite_rounds": 12,
            # beta: the count weight (with tree; learn.Policy, tree.py): 1 the number of moves a
            # kind has counts in full (as without it), 0 every kind of move starts alike.
            "beta": 1.0,
            # vlr: the value network's own pace (0: the same as lr). His choices' pace has to be
            # small where his inputs are levelled (norm): every input then counts for much more.
            "vlr": 0.0,
            # skip: building types left out of his list (ids, comma-separated). For kinds that do
            # the same thing as one kept (the good things, the bad things): one of each is enough.
            "skip": ""}
def view_setting(v):
    """rl's "view" setting as policy_play.setup's view: "" off, "all" every picture, else the names."""
    v = str(v or "").strip()
    return False if not v else True if v == "all" else [a for a in v.split(",") if a]


FLAG_FORCED, FLAG_FORCE_NOT_POSSIBLE = 8, 16      # record flags (the agent's core.rs)
FLAG_DROPPED = 32                                 # a dropped draw, a record of its own (econ9)
POST = 86               # the mercenary post (kind 8, 10 wood; trainer/atlas/mechanics/troops.md)
BUILD_ANCHORS = 8


def the_space(army=False, skip=()):
    SPACE.TWINS = False
    sp = SPACE.Space()
    sp.buildable = [t for t in sp.buildable if t not in set(skip)]
    if army and POST not in sp.types:
        sp.types[POST] = {"name": "Mercenary Post", "kind": 8, "size": 5, "cost": [10, 0, 0, 0, 0]}
        sp.sites[POST] = sp.sites[77]       # (the marketplace's: the same footprint on ordinary ground)
        sp.buildable.append(POST)
    return sp


HUMAN_GOODS = 1479       # the goods in the human's game's stores at tick 24,000, at selling prices (825 wood,
                         # 7 crossbows, 45 apples, 6 metal armour, 12 stone: runs/bot/human-play-2-13017g.json)
HUMAN_PEOPLE = 304      # the people in the human's game: 100 on the people goal's scale


def people_score(people):
    """The people goal's score: his people as a share of the human's game's (100 = 304 people)."""
    return round(100.0 * people / HUMAN_PEOPLE, 2)


def army_score(army):
    """The army goal's score: the horse archers he could hire (0 without a post)."""
    return float((army or {}).get("archers") or 0)


def wealth_score(wealth, people):
    """The wealth goal's score: √(wealth / the human's gold × people / 300) × 100. People count
    without a limit (the user, 2026-12-10: the 300 limit of the gold-and-people rule is not here)."""
    return round(100 * (max(float(wealth), 0.0) / S.HUMAN["no_rush"]["gold"] * max(float(people), 0.0) / S.PEOPLE_ENOUGH) ** 0.5, 2)


# The scale of the agent's `wealth:goods` input (policy/core.rs, `observe`: goods / 100000).
GOODS_SCALE = 100000.0


def scores_at(g, names):
    """The wealth score at each decision of a recorded game: the record's own gold and people (the
    game's figures, not inputs) and his goods' value, which the record carries only as the input
    `wealth:goods` (never levelled or changed on the way: the record holds what the agent made).
    The reward is the change in this, so it must be wealth_score of the raw figures exactly: an
    input list without `wealth:goods` is an error here, never a silent zero."""
    if "wealth:goods" not in names:
        raise ValueError("the wealth goal needs the input wealth:goods in the run's input list (the agent's `policy wealth on`)")
    goods = g["obs"][:, names.index("wealth:goods")].astype(np.float64) * GOODS_SCALE
    return [wealth_score(float(a) + float(b), int(c)) for a, b, c in zip(g["gold"], goods, g["people"])]


def score_block(st):
    """How the run's score reads, for the console (settings.json "score", written when a run is
    made or resumed). The console only shows what is here and never decides by the goal's name,
    so a new goal needs a new block here and no change there:
        kind      a name for the scale (two runs of one kind are on the same scale)
        label     the score's name over a column or an axis;  short: a tag for mixed lists
        long      one line saying how it is counted (a game's page)
        unit      what one point is;  you: your own game on this scale (None: not comparable)
        decimals  how a score is written
        parts     what a game is worth showing beside its score, in order: key, label, `at` (where
                  it is in a games.jsonl line: dotted, an array index may count from the end, so
                  score.-2 is the gold of both [score, gold, people] and the old [gold, people]),
                  and `you` (your game's figure, when there is one)
        live      how a score is worked out from a game being played (the console's camera tiles):
                  times x the product of (min(value, cap) / per) ** pow over its terms; a term's
                  value is gold, people, housing or tick of the agent's state, or `cmd.key` of
                  an agent command listed in cmds; a value the agent does not give leaves the
                  score to the end of the game (note says what is missing). None: no live score.
    It must say what Run.score counts."""
    hg, hp, enough = S.HUMAN["no_rush"]["gold"], S.HUMAN["no_rush"]["people"], S.PEOPLE_ENOUGH
    gold = {"key": "gold", "label": "gold", "at": "score.-2", "you": hg}
    people = {"key": "people", "label": "people", "at": "score.-1", "you": hp}
    both = [{"of": "gold", "per": hg, "pow": 0.5}, {"of": "people", "per": enough, "cap": enough, "pow": 0.5}]
    goal = st.get("goal") or ""
    if goal == "people":
        return {"kind": "people", "label": f"score (your {hp} people = 100)", "short": "people",
                "long": f"His people at the end as a share of your game's {hp}: 100 × people / {hp}. Gold does not count.",
                "unit": "% of your people", "you": 100, "decimals": 2, "parts": [people, gold],
                "live": {"times": 100, "terms": [{"of": "people", "per": hp}]}}
    if goal == "wealth":
        you = wealth_score(hg + HUMAN_GOODS, hp)
        return {"kind": "wealth", "label": f"wealth score (you = {you:g})", "short": "wealth × people",
                "long": f"People and wealth together, by the gold-and-people rule with wealth (his gold and the goods in his stores at the "
                        f"game's selling prices) in place of gold: √(wealth / {hg:,} × people / {enough}) × 100, people without a limit. Your "
                        f"game ({hg:,} gold, {HUMAN_GOODS:,} of goods in its stores, {hp} people) is {you:g}.",
                "unit": "% of your game's gold and people", "you": you, "decimals": 2,
                "parts": [people, gold, {"key": "goods", "label": "goods value", "at": "wealth.goods"}],
                "live": {"times": 100, "terms": [{"of": "wealth", "per": hg, "pow": 0.5}, {"of": "people", "per": enough, "pow": 0.5}],
                         "note": "the agent's state has no wealth (the goods in his stores at selling prices); with such a figure the tiles could count it"}}
    if st.get("army"):
        return {"kind": "army", "label": "horse archers", "short": "archers",
                "long": "The horse archers he could hire at the end: min(people, gold / 80, the post's room); 0 without a mercenary post.",
                "unit": "horse archers", "you": None, "decimals": 0,
                "parts": [people, gold, {"key": "post", "label": "mercenary post", "at": "army.post"},
                          {"key": "short", "label": "held back by", "at": "army.short"}],
                "live": {"cmds": ["army"], "terms": [{"of": "army.archers"}]}}
    return {"kind": "gold_people", "label": "score (you = 100)", "short": "gold × people",
            "long": f"Gold and people together against your game: √(gold / {hg:,} × min(people, {enough}) / {enough}) × 100. Your game "
                    f"({hg:,} gold, {hp} people) is 100; people past {enough} add nothing.",
            "unit": "% of your game", "you": 100, "decimals": 2, "parts": [gold, people], "live": {"times": 100, "terms": both}}


def game(path):
    """A record file as arrays: obs [T, D], mask [T, N] (1 possible), action, logp, gold, people,
    tick, source, accepted, code, x, y, flags, forced (the decision `policy force` took: not a
    draw) and force_not_possible (the forced action could not be taken there: drawn as usual); and
    the header.
    With `--econ9` a draw that was dropped (a build with no tile) is a record of its own before
    its decision's. Those are not decisions and are left out of the arrays above; they come as
    drops: {at: the decision each belongs to, mask, action, logp} (None when there are none),
    which learn.batch scores beside the decision, so that the whole path of draws is learned
    from and not only its last."""
    h, c = P.columns(path)
    n, d, a = c["n"], h["n_obs"], h["n_act"]
    mask = np.unpackbits(np.frombuffer(c["mask"], dtype=np.uint8).reshape(n, -1), axis=1, bitorder="little")[:, :a]
    out = {k: np.asarray(c[k]) for k in ("tick", "gold", "people", "action", "source", "accepted", "code", "x", "y", "flags", "dropped")}
    out.update(obs=np.asarray(c["obs"], dtype=np.float32).reshape(n, d), mask=mask.astype(np.float32),
               logp=np.asarray(c["logp"], dtype=np.float32), n=n)
    out["drops"] = None
    sub = (out["flags"] & FLAG_DROPPED) != 0
    if sub.any():
        keep = ~sub
        # (A dropped draw's decision is the next record that is not one: the count of kept
        # records before it. One with no decision after it, a game cut off, is left out.)
        at = np.cumsum(keep)[sub]
        ok = at < int(keep.sum())
        out["drops"] = {"at": at[ok].astype(np.int64), "mask": out["mask"][sub][ok], "action": out["action"][sub][ok], "logp": out["logp"][sub][ok]}
        for k, v in list(out.items()):
            if isinstance(v, np.ndarray):
                out[k] = v[keep]
        out["n"] = int(keep.sum())
    out.update(forced=(out["flags"] & FLAG_FORCED) != 0, force_not_possible=(out["flags"] & FLAG_FORCE_NOT_POSSIBLE) != 0)
    return h, out


def forced_at(g):
    """The decision a record says was forced (None: none); whether a force was not possible."""
    at = np.flatnonzero(g["forced"])
    return (int(at[0]) if len(at) else None), bool(g["force_not_possible"].any())


def what_it_did(spec, g):
    """A game's accepted actions as steps on ticks ([[tick, step]], the plan form the console and
    the replay window read): a build with the tile it took."""
    out = []
    for t, a, ok, x, y in zip(g["tick"], g["action"], g["accepted"], g["x"], g["y"]):
        if a == 0 or not ok:
            continue
        w = spec["actions"][a].split()
        if w[0] == "build":
            out.append([int(t), ["build", int(w[1]), int(x), int(y)]])
        elif w[0] in ("tax", "rations"):
            out.append([int(t), [w[0], int(w[1])]])
        elif w[0] == "market":
            out.append([int(t), ["market", w[1], w[2], int(w[3])]])
        elif w[0] == "sleep":
            out.append([int(t), ["sleep", int(w[1]), 1 if w[2] == "on" else 0]])
        elif w[0] in ("gap",):
            out.append([int(t), ["gap", int(w[1])]])
        elif w[0] in ("side", "reach"):
            out.append([int(t), [w[0], w[1]]])
        elif w[0] == "delete":
            out.append([int(t), ["deleteof", int(w[1]), w[2]]])
        elif w[0] == "make":
            out.append([int(t), ["make", int(w[1]), w[2]]])
    return out


TAX_R10 = [-10, -8, -6, 0, 6, 8, 10, 12, 14, 16, 18, 20]    # gold a person a month in tenths, tax levels 0..11


def mood_vector(seed, n, nk, st, round_no):
    """The mood of the game with this seed, played in round round_no (None: plain play): one lean
    in logits for each group of moves (nk kinds, then the middle groups), the same all game. Drawn
    from the seed alone, so a game played again, or looked at later, has the same."""
    spread = st.get("moods") or 0
    if not (n and spread):
        return None
    rng = np.random.default_rng(seed)
    if rng.random() >= st.get("moody", 0.5):
        return None
    m = rng.standard_normal(n) * spread
    k, size = int(st.get("mood_spikes") or 0), float(st.get("mood_spike") or 0)
    if k and size and n > nk and round_no >= int(st.get("mood_spikes_from") or 0) and rng.random() < st.get("mood_spiky", 0.5):
        m[nk + rng.choice(n - nk, size=min(k, n - nk), replace=False)] += size
    return m.astype(np.float32)


def safely(f, *args):
    """f(*args), or [] if it fails: for a figure that is only reported, which must never stop a round."""
    try:
        return f(*args)
    except Exception:
        return []


def taxed(spec, g, end_people, end=24_000):
    """What each tax setting brought in: [[tick it was set, level, gold, counts]], the first from
    tick 0 at level 3 (no tax). The game counts the people four times a month (ticks 200, 400, 600
    and 800 of it) at the level in force just before a move on that tick, a quarter of the month's
    rate each time (atlas/mechanics/population.md; 77 of 80 econ8 games' tax gold to the coin).
    counts: how many of those counts fell in the stretch. Gold is to the nearest coin (the game
    drops a month's fraction), negative for a bribe."""
    out, level = [[0, 3, 0.0, 0]], 3
    people = {int(t): int(p) for t, p in zip(g["tick"], g["people"])}
    moves = {}
    for t, a, ok in zip(g["tick"], g["action"], g["accepted"]):
        w = spec["actions"][a].split()
        if ok and w[0] == "tax":
            moves[int(t)] = int(w[1])
    last = 0
    for q in range(200, end + 1, 200):
        for t in sorted(k for k in moves if last <= k < q):     # (a move on the count's own tick comes after it)
            out.append([t, moves[t], 0.0, 0])
        last = q
        p = end_people if q >= end else people.get(q)
        if p is None:
            continue
        out[-1][2] += p * TAX_R10[out[-1][1]] / 40.0
        out[-1][3] += 1
    for t in sorted(k for k in moves if k >= last):
        out.append([t, moves[t], 0.0, 0])
    return [[t, lv, int(round(gold)), n] for t, lv, gold, n in out]


def in_words(space, timed, round_no):
    """A game in a line, for lists: the round, how many moves, and the buildings he placed most."""
    import collections
    builds = collections.Counter(space.types[st[1]]["name"] for _, st in timed if st[0] == "build" and st[1] in space.types)
    other = collections.Counter(st[0] for _, st in timed if st[0] != "build")
    parts = [f"{n} {name}" for name, n in builds.most_common(5)]
    if len(builds) > 5:
        parts.append(f"{len(builds) - 5} other kinds")
    parts += [f"{n} {'market orders' if k == 'market' else k + ' changes'}" for k, n in other.most_common()]
    return f"round {round_no} · {len(timed)} moves" + (": " + ", ".join(parts) if parts else "")


class Run:
    def __init__(self, name, pids, settings=None, resume=False):
        self.dir = os.path.join(RUNS, name)
        self.name = name
        for d in ("", "rec", "teach"):
            os.makedirs(os.path.join(self.dir, d), exist_ok=True)
        sp = os.path.join(self.dir, "settings.json")
        if os.path.exists(sp):
            self.st = json.load(open(sp))               # a run keeps what it was started with
        else:
            self.st = {**DEFAULTS, **(settings or {})}
            json.dump(self.st, open(sp, "w"))
        # How its score reads, for the console: brought up to date on every start (an older run
        # gets it on its next resume; until then the console works it out from "goal" and "army").
        block = score_block(self.st)
        if self.st.get("score") != block:
            self.st["score"] = block
            with open(sp + ".tmp", "w") as f:
                json.dump(self.st, f)
            os.replace(sp + ".tmp", sp)
        print("settings:", {k: v for k, v in self.st.items() if k != "score"}, flush=True)
        self.space = the_space(self.st.get("army"), [int(t) for t in str(self.st.get("skip") or "").split(",") if t])
        self.high = [int(t) for t in str(self.st.get("high") or "").split(",") if t]
        SPACE.HOME = None
        self.windows = [E.Window(p) for p in pids]
        self.spec = None
        for w in self.windows:
            self.spec = PP.setup(w, self.space, every=self.st["every"], home=self.st["home"], army=bool(self.st.get("army")), high=self.high,
                                 layout=bool(self.st.get("layout")), info=bool(self.st.get("info")), hands=bool(self.st.get("hands")),
                                 view=view_setting(self.st.get("view")),
                                 view_every=int(self.st.get("view_every") or 0), layout_every=int(self.st.get("layout_every") or 0),
                                 ground=bool(self.st.get("ground")), jobs=bool(self.st.get("jobs")), econ9=bool(self.st.get("econ9")),
                                 **({"wealth": True} if self.st.get("goal") == "wealth" else {}))
        self.device = "cuda" if torch.cuda.is_available() else "cpu"
        sj = os.path.join(self.dir, "spec.json")
        self.was = json.load(open(sj)) if os.path.exists(sj) else None      # the lists the saved network was made for
        if self.spec:
            if self.was and self.was["hash"] != self.spec["hash"]:
                json.dump(self.was, open(os.path.join(self.dir, f"spec-{self.was['hash']}.json"), "w"))
            json.dump(self.spec, open(sj, "w"))
        else:
            self.spec = json.load(open(os.path.join(self.dir, "spec.json")))
        torch.manual_seed(self.st["seed"])
        d, a, h = self.spec["n_obs"], self.spec["n_act"], self.st["hidden"]
        self.policy, self.critic, self.curious = L.Policy(d, a, h, quiet=self.st.get("quiet"), tree=L.groups(self.spec["actions"]) if self.st.get("tree") else None, beta=self.st.get("beta", 1.0)).to(self.device), L.Critic(d, h, extra=0).to(self.device), L.Curiosity(d).to(self.device)
        if self.st.get("moods") and self.policy.moods():
            self.critic = L.Critic(d, h, extra=self.policy.moods()).to(self.device)        # (the value network is told the game's mood)
        self.opt = torch.optim.Adam(self.policy.parameters(), self.st["lr"])
        self.vopt = torch.optim.Adam(self.critic.parameters(), self.st.get("vlr") or self.st["lr"])
        self.round, self.games, self.best = 0, 0, None
        # "forecast": the frozen score forecaster's file (forecast.py). With it every full game's
        # forecast is logged beside its ending; "cut": {"tick", "n"} also needs it.
        self.forecast = None
        if self.st.get("forecast"):
            from . import forecast as F
            self.forecast = F.Forecast.load(self.st["forecast"])
            if self.forecast.hash not in (None, self.spec["hash"]):
                sys.exit(f"the forecaster {self.st['forecast']} was fitted for another list of inputs")
        if self.st.get("cut") and (self.forecast is None or self.forecast.tick != self.st["cut"]["tick"] or self.st.get("goal") != "wealth"):
            sys.exit('"cut" needs the wealth goal and a "forecast" fitted for the cut\'s tick')
        self.net = os.path.join(self.dir, "net.pt")
        if os.path.exists(self.net):
            self.load()
            for g in self.opt.param_groups:          # the settings file decides the pace, not the saved optimiser
                g["lr"] = self.st["lr"]
            for g in self.vopt.param_groups:
                g["lr"] = self.st.get("vlr") or self.st["lr"]
        self.weights = os.path.join(self.dir, "weights.bin")
        # (The console's Training tab follows this file while a run plays; its windows get the run's name.)
        from shcbot import man
        self.progress = None
        if pids:
            path = os.path.join(str(man.QUEUE), f"train-{name}.csv")
            new = not os.path.exists(path) or self.games == 0
            self.progress = open(path, "w" if new else "a")
            if new:
                self.progress.write("id,time,score,gold,people,peak,got,cells,ops\n")
            man.set_role(pids, f"training {name}")

    # --- the networks' file ---
    def save(self):
        tmp = self.net + ".tmp"
        torch.save({"policy": self.policy.state_dict(), "critic": self.critic.state_dict(), "curious": self.curious.state_dict(),
                    "opt": self.opt.state_dict(), "vopt": self.vopt.state_dict(), "copt": self.curious.opt.state_dict(),
                    "round": self.round, "games": self.games, "best": self.best, "hash": self.spec["hash"],
                    "settings": self.st, "rng": torch.get_rng_state()}, tmp)
        os.replace(tmp, self.net)

    # The safety net: his best stretch (the average of KEEP rounds in a row) is kept as
    # net-best.pt. If FALL rounds in a row each average under SHARE of it, he goes back to
    # that copy (the fallen one is kept as net-fell-rNNNN.pt) and carries on from there.
    KEEP, FALL, SHARE = 3, 4, 0.75

    def safety(self, mean):
        f = os.path.join(self.dir, "safety.json")
        s = json.load(open(f)) if os.path.exists(f) else {"best": None, "round": None, "means": []}
        s["means"] = (s["means"] + [mean])[-max(self.KEEP, self.FALL):]
        best = os.path.join(self.dir, "net-best.pt")
        went = None
        if len(s["means"]) >= self.KEEP:
            m = sum(s["means"][-self.KEEP:]) / self.KEEP
            if s["best"] is None or m > s["best"]:
                s["best"], s["round"] = round(m, 2), self.round
                shutil.copyfile(self.net, best)
        if s["best"] and len(s["means"]) >= self.FALL and all(x < self.SHARE * s["best"] for x in s["means"][-self.FALL:]) and os.path.exists(best):
            shutil.copyfile(self.net, os.path.join(self.dir, f"net-fell-r{self.round:04d}.pt"))
            b = torch.load(best, map_location=self.device, weights_only=False)
            self.policy.load_state_dict(b["policy"])
            self.critic.load_state_dict(self.wide(b["critic"])[0])
            self.opt = torch.optim.Adam(self.policy.parameters(), self.st["lr"])
            self.vopt = torch.optim.Adam(self.critic.parameters(), self.st.get("vlr") or self.st["lr"])
            self.save()
            went, s["means"] = s["round"], []
        json.dump(s, open(f, "w"))
        return went, s

    def load(self):
        s = torch.load(self.net, map_location=self.device, weights_only=False)
        grew = False
        if s["hash"] != self.spec["hash"]:
            # More inputs, added after the old ones (the same actions): the network is widened
            # (`widen`): each new input starts with no say, so he plays as he did and learns to
            # use them from there.
            was = self.was if self.was and self.was["hash"] == s["hash"] else None
            old = os.path.join(self.dir, f"spec-{s['hash']}.json")
            if not was and os.path.exists(old):
                was = json.load(open(old))
            n = len(was["obs"]) if was else 0
            if was and self.cut(s, was):
                self.round, self.games, self.best = s["round"], s["games"], s["best"]
                print(f"went on from round {self.round}, {self.games} games, best {self.best}", flush=True)
                self.save()
                if os.path.exists(os.path.join(self.dir, "net-best.pt")):       # (the safety net's copy has to fit too)
                    shutil.copyfile(os.path.join(self.dir, "net-best.pt"), os.path.join(self.dir, f"net-best-{s['hash']}.pt"))
                    shutil.copyfile(self.net, os.path.join(self.dir, "net-best.pt"))
                return
            if not (was and was["actions"] == self.spec["actions"] and self.spec["obs"][:n] == was["obs"] and len(self.spec["obs"]) > n):
                sys.exit(f"{self.net} was made for another list of inputs and actions (hash {s['hash']}, now {self.spec['hash']})")
            # (The old files are kept as net-HASH.pt and net-best-HASH.pt; the safety net's copy is
            # widened too, so that going back to it fits.)
            shutil.copyfile(self.net, os.path.join(self.dir, f"net-{s['hash']}.pt"))
            best = os.path.join(self.dir, "net-best.pt")
            if os.path.exists(best):
                b = torch.load(best, map_location=self.device, weights_only=False)
                if b["hash"] == s["hash"]:
                    shutil.copyfile(best, os.path.join(self.dir, f"net-best-{s['hash']}.pt"))
                    torch.save(self.widen(b, n), best + ".tmp")
                    os.replace(best + ".tmp", best)
            s, grew = self.widen(s, n), True
            print(f"the network was widened: {n} inputs -> {len(self.spec['obs'])} (the new ones start with no say)", flush=True)
        grown = self.st.get("tree") and "kind.weight" not in s["policy"]
        self.policy.load_state_dict(s["policy"], strict=not grown)
        cst, widened = self.wide(s["critic"])
        self.critic.load_state_dict(cst)
        self.curious.load_state_dict(s["curious"])
        if "vopt" in s:                           # (an older save: one optimiser for both, begun again)
            if grown:
                # A network saved without the tree: the groups start with no say, so he plays
                # exactly as he did. The optimiser keeps what it knew of the old weights; the
                # groups' own state begins at their first step.
                s["opt"]["param_groups"][0]["params"] = list(range(len(list(self.policy.parameters()))))
                print("the tree was added: the groups start with no say", flush=True)
            self.opt.load_state_dict(s["opt"])
            if widened:
                print("the value network was widened for the moods: its optimiser starts again", flush=True)
            else:
                self.vopt.load_state_dict(s["vopt"])
        self.curious.opt.load_state_dict(s["copt"])
        self.round, self.games, self.best = s["round"], s["games"], s["best"]
        print(f"went on from round {self.round}, {self.games} games, best {self.best}", flush=True)
        if grew:
            self.save()

    def cut(self, s, was, rest=None):
        """A saved network made for a longer list, where every input and action of this list was
        in that one (types left out: `skip`): each kept input and action keeps its own weights,
        by name. An input left out is taken to stay at `rest` (its value in a town with none of
        those buildings: a game's first reading; one row of the old inputs), which goes into the
        first layer's bias: so he plays as he did in such a town. The optimisers start again.
        False if this list is not a part of that one."""
        obs, acts = self.spec["obs"], self.spec["actions"]
        if not (set(acts) <= set(was["actions"]) and (len(obs) < len(was["obs"]) or len(acts) < len(was["actions"]))):
            return False
        dev = self.device
        # (An input this list has and that one had not, as a shorter list of types can bring
        # (the footprint sizes "fit" is told for): it starts with no say, as a widened one does.)
        new = [n not in set(was["obs"]) for n in obs]
        keep = torch.tensor([not x for x in new], device=dev)
        oi = torch.tensor([was["obs"].index(n) if n in set(was["obs"]) else 0 for n in obs], device=dev)
        ai = torch.tensor([was["actions"].index(a) for a in acts], device=dev)
        pst, cst, ust = dict(s["policy"]), dict(s["critic"]), dict(s["curious"])
        gone = torch.tensor([i for i, n in enumerate(was["obs"]) if n not in set(obs)], dtype=torch.long, device=dev)
        if rest is None:
            rest = self.rest_row(len(was["obs"]))
        for st in (pst, cst):
            if len(gone) and rest is not None:
                at = (torch.as_tensor(rest, dtype=torch.float32, device=dev)[gone] - st["mu"][gone]) / st["sd"][gone]
                st["body.0.bias"] = st["body.0.bias"] + st["body.0.weight"][:, gone] @ at
            st["mu"], st["sd"] = torch.where(keep, st["mu"][oi], torch.zeros_like(st["mu"][oi])), torch.where(keep, st["sd"][oi], torch.ones_like(st["sd"][oi]))
        pst["body.0.weight"] = pst["body.0.weight"][:, oi] * keep
        last = max(int(k.split(".")[1]) for k in pst if k.startswith("body.") and k.endswith(".weight"))
        pst[f"body.{last}.weight"], pst[f"body.{last}.bias"] = pst[f"body.{last}.weight"][ai], pst[f"body.{last}.bias"][ai]
        cols = [oi]
        if "kind.weight" in pst:
            _, _, k0, m0 = L.groups(was["actions"])
            _, _, k1, m1 = L.groups(acts)
            ki = torch.tensor([k0.index(k) for k in k1], device=dev)
            mi = torch.tensor([m0.index(m) for m in m1], device=dev)
            pst["kind.weight"], pst["kind.bias"] = pst["kind.weight"][ki], pst["kind.bias"][ki]
            pst["mid.weight"], pst["mid.bias"] = pst["mid.weight"][mi], pst["mid.bias"][mi]
            if cst["body.0.weight"].shape[1] == len(was["obs"]) + len(k0) + len(m0):     # (the value network is told the mood)
                cols += [len(was["obs"]) + ki, len(was["obs"]) + len(k0) + mi]
        full = torch.cat([keep] + [torch.ones(len(c), dtype=torch.bool, device=dev) for c in cols[1:]])
        cst["body.0.weight"] = cst["body.0.weight"][:, torch.cat(cols)] * full
        for k in ("mean", "var"):
            if k in ust and ust[k].shape == (len(was["obs"]),):
                ust[k] = ust[k][oi]
        for k in ("target.0.weight", "guess.0.weight"):
            ust[k] = ust[k][:, oi] * keep
        self.policy.load_state_dict(pst)
        self.critic.load_state_dict(self.wide(cst)[0])
        self.curious.load_state_dict(ust)
        print(f"the network was cut to the shorter lists: {len(was['obs'])} inputs -> {len(obs)} ({sum(new)} of them new, with no say), {len(was['actions'])} actions -> {len(acts)} "
              f"(each kept one keeps its own weights; the optimisers start again)", flush=True)
        return True

    def rest_row(self, n):
        """A game's first reading from this run's records (the inputs of a town with nothing built
        yet), if one with n inputs is there."""
        import glob
        for f in sorted(glob.glob(os.path.join(self.dir, "rec", "g*.rec")), key=os.path.getmtime, reverse=True)[:20]:
            try:
                h, g = game(f)
            except Exception:
                continue
            if g["obs"].shape[1] == n and len(g["obs"]):
                return g["obs"][0]
        return None

    def wide(self, st):
        """A saved value network for this one: one saved before the moods gets their inputs, with
        no say. (state, whether it was widened)"""
        w, want = st["body.0.weight"], self.critic.body[0].weight.shape[1]
        if w.shape[1] == want:
            return st, False
        return {**st, "body.0.weight": torch.cat([w, torch.zeros(w.shape[0], want - w.shape[1], device=w.device)], 1)}, True

    def widen(self, s, n):
        """A saved run (net.pt's contents) made for the first n inputs of this list, for the whole
        list: every network that reads the inputs gets the new ones with no say. The policy's and
        the value network's first layers and both curiosity networks' get a column of 0 for each
        (the value network's mood inputs stay after them); the levelling (mu, sd) and the curiosity's
        running figures (mean, var) start at 0 and 1 ("no change"; learn.Scaled.fit then takes a
        new input's own figures at once). So every answer is the same as before, whatever the new
        inputs are. The optimisers go on: a new column's step sizes start as those of its row's old
        columns (Adam's running square: the row's mean), its running step at 0."""
        import copy
        k = len(self.spec["obs"]) - n

        def cols(w, fill=0.0):
            return torch.cat([w[:, :n], torch.full((w.shape[0], k), fill, dtype=w.dtype, device=w.device), w[:, n:]], 1)

        def pad(v, fill):
            return torch.cat([v, torch.full((k,), fill, dtype=v.dtype, device=v.device)])

        def moments(o, net, name):
            o = copy.deepcopy(o)
            st = o["state"].get([x for x, _ in net.named_parameters()].index(name))
            if st and "exp_avg" in st:
                sq = st["exp_avg_sq"]
                st["exp_avg"] = cols(st["exp_avg"])
                st["exp_avg_sq"] = torch.cat([sq[:, :n], sq[:, :n].mean(1, keepdim=True).expand(-1, k), sq[:, n:]], 1)
            return o

        out = dict(s)
        for key in ("policy", "critic"):
            st = dict(s[key])
            st["body.0.weight"] = cols(st["body.0.weight"])
            if "mu" in st:
                st["mu"], st["sd"] = pad(st["mu"], 0.0), pad(st["sd"], 1.0)
            out[key] = st
        u = dict(s["curious"])
        for name in ("target.0.weight", "guess.0.weight"):
            u[name] = cols(u[name])
        u["mean"], u["var"] = pad(u["mean"], 0.0), pad(u["var"], 1.0)
        out["curious"] = u
        out["opt"] = moments(s["opt"], self.policy, "body.0.weight")
        if "vopt" in s:
            out["vopt"] = moments(s["vopt"], self.critic, "body.0.weight")
        out["copt"] = moments(s["copt"], self.curious.guess, "0.weight")
        out["hash"] = self.spec["hash"]
        return out

    def mood_of(self, seed):
        """The mood of the game with this seed, played now (mood_vector; None: his plain play)."""
        n = self.policy.moods()
        return mood_vector(seed, n, self.policy.kind.out_features, self.st, self.round) if n else None

    def elite_set(self, games):
        """His best plain games of the last rounds, with this round's (games: learn_round's),
        as improve()'s elite: {"obs", "mask", "action", "w"}; None when there are none yet."""
        if getattr(self, "elite_pool", None) is None:
            self.elite_pool, self.elite_seen = [], []
        since = self.round - int(self.st.get("elite_rounds", 12)) + 1
        for g in games:
            if g.get("mood") is None and g.get("learn_from") is None and "scores" in g and not g.get("cut"):
                self.elite_seen.append(self.round)
                self.elite_pool.append((float(g["scores"][-1]), self.round, {k: np.asarray(g[k]) for k in ("obs", "mask", "action", "scores")}))
        self.elite_seen = [r for r in self.elite_seen if r >= since]
        keep = min(int(self.st.get("elite_games", 48)), max(4, len(self.elite_seen) // 20))
        self.elite_pool = sorted((e for e in self.elite_pool if e[1] >= since), key=lambda e: -e[0])[:keep]
        if not self.elite_pool:
            return None
        f = lambda a: torch.as_tensor(np.concatenate(a), dtype=torch.float32, device=self.device)
        obs = f([e[2]["obs"] for e in self.elite_pool])
        togo = f([(e[2]["scores"][-1] - e[2]["scores"][:-1]) / L.SCALE for e in self.elite_pool])
        with torch.no_grad():
            extra = getattr(self.critic, "extra", 0)
            val = torch.cat([self.critic(o, torch.zeros(len(o), extra, device=self.device) if extra else None) for o in obs.split(8192)])
        w = (togo - val).clamp(min=0.0)
        w = (w / (w.mean() + 1e-8)).clamp(max=5.0)
        self.elite_line = {"games": len(self.elite_pool), "from": len(self.elite_seen), "low": round(self.elite_pool[-1][0], 2), "mean": round(float(np.mean([e[0] for e in self.elite_pool])), 2)}
        return {"obs": obs, "mask": f([e[2]["mask"] for e in self.elite_pool]), "w": w,
                "action": torch.as_tensor(np.concatenate([e[2]["action"] for e in self.elite_pool]), dtype=torch.long, device=self.device)}

    def mood_slopes(self, games, ridge=1.0):
        """The score's slope along each group's lean, from mood games: games [(round, seed, score
        above the round's plain mean)]. -> (points a logit [n], z [n]); None with too few games."""
        n, nk = self.policy.moods(), self.policy.kind.out_features
        # Only the games with small leans: a slope is what a little more of a group does. A spike
        # game (a hard lean) says what a lot more does, which for a group he already uses much is
        # another thing; one such game would outweigh many small ones in the fit.
        small = {**self.st, "moody": 2.0, "mood_spikes": 0}                        # (moody 2: it was a mood game, the log says so)
        rows = []
        for rd, seed, s in games:
            m = mood_vector(seed, n, nk, small, rd)
            if np.array_equal(m, mood_vector(seed, n, nk, {**self.st, "moody": 2.0}, rd)):
                rows.append((m, s))
        if len(rows) < 3 * n:
            return None
        Z = np.empty((len(rows), n + 1))
        Z[:, n] = 1.0
        for i, (m, _) in enumerate(rows):
            Z[i, :n] = m
        y = np.array([s for _, s in rows], dtype=np.float64)
        G = Z.T @ Z + ridge * np.eye(n + 1) / max(self.st.get("moods") or 1.0, 1e-6) ** 2
        inv = np.linalg.inv(G)
        b = inv @ Z.T @ y
        e = y - Z @ b
        se = np.sqrt(np.diag(inv) * e.var() * len(y) / max(len(y) - n - 1, 1))
        return b[:n], b[:n] / se[:n]

    def mood_step(self):
        """The game-level step (DEFAULTS "mood_step"): moves the groups' own numbers along the
        clear slopes of the last rounds' mood games. -> what it did, for the round's line."""
        lr, spread = self.st.get("mood_step") or 0, self.st.get("moods") or 0
        if not (lr and spread and self.policy.moods()):
            return None
        if getattr(self, "moodlog", None) is None:          # (after a start: the log's own last games)
            import subprocess
            self.moodlog = []
            tail = subprocess.run(["tail", "-n", "6000", os.path.join(self.dir, "games.jsonl")], capture_output=True, text=True).stdout.splitlines()
            for l in tail:
                try:
                    r = json.loads(l)
                except ValueError:
                    continue
                if "id" in r and "branch" not in r and "seed" in r:
                    self.moodlog.append((r["round"], r["seed"], float(r["score"][0]), bool(r.get("mood"))))
        since = self.round - int(self.st.get("mood_rounds", 22)) + 1
        self.moodlog = [g for g in self.moodlog if g[0] >= since]
        plain = {}
        for rd, _, s, mood in self.moodlog:
            if not mood:
                plain.setdefault(rd, []).append(s)
        games = [(rd, seed, s - float(np.mean(plain[rd]))) for rd, seed, s, mood in self.moodlog if mood and rd in plain]
        fit = self.mood_slopes(games)
        if fit is None:
            return {"games": len(games), "moved": {}}
        slope, z = fit
        cap = float(self.st.get("mood_cap", 0.02))
        step = np.where(np.abs(z) >= float(self.st.get("mood_z", 3.0)), np.clip(lr * slope, -cap, cap), 0.0).astype(np.float32)
        nk = self.policy.kind.out_features
        with torch.no_grad():
            self.policy.kind.bias += torch.as_tensor(step[:nk], device=self.policy.kind.bias.device)
            self.policy.mid.bias += torch.as_tensor(step[nk:], device=self.policy.mid.bias.device)
        _, _, kinds, mids = L.groups(self.spec["actions"])
        names = ["kind " + k for k in kinds] + list(mids)
        return {"games": len(games), "moved": {names[i]: [round(float(step[i]), 4), round(float(slope[i]), 2), round(float(z[i]), 1)] for i in np.nonzero(step)[0]}}

    def mood_weights(self, mood, path):
        """The round's weights file with a mood folded in: only the last layer's bias differs."""
        if self.policy.beta != 1.0:         # (a tree file ends with the groups' bias: kinds, then middle groups)
            n, lean = self.policy.moods(), np.asarray(mood, dtype=np.float32)
        else:
            n = self.spec["n_act"]
            k, m = self.policy.kind_of.cpu().numpy(), self.policy.mid_of.cpu().numpy()
            nk = self.policy.kind.out_features
            lean = mood[:nk][k] + np.append(mood[nk:], 0.0)[m]
        bias = np.frombuffer(self.base[-4 * n:], dtype="<f4") + lean
        with open(path, "wb") as f:
            f.write(self.base[:-4 * n] + bias.astype("<f4").tobytes())
        return path

    def write_weights(self, path=None):
        if self.policy.beta != 1.0:
            layers, (wg, bg) = self.policy.tree_layers()
            P.write_tree_weights(path or self.weights, [(w.tolist(), b.tolist()) for w, b in layers], (wg.tolist(), bg.tolist()), self.policy.beta, spec_hash=self.spec["hash"])
            return
        P.write_weights(path or self.weights, [(w.tolist(), b.tolist()) for w, b in self.policy.layers()], spec_hash=self.spec["hash"])

    # --- playing ---
    def play_round(self, n, greedy=1):
        """n games with the dice and `greedy` games without (his first choice every time: what he
        would do if asked to play his best), over the windows. [(kind, seed, record path, result)]"""
        self.write_weights()
        self.base = open(self.weights, "rb").read()
        jobs = [("greedy", self.round, os.path.join(self.dir, "rec", f"r{self.round:05d}-greedy.rec"))][:greedy]
        c = self.st.get("cut")
        if not c:
            jobs += [("play", self.st["seed"] * 1_000_000 + self.games + i, os.path.join(self.dir, "rec", f"g{self.games + i:07d}.rec")) for i in range(n)]
        else:
            jobs += self.cut_jobs(n, c["n"])
        played = self.play_jobs(jobs)
        if self.st.get("branches"):
            played += self.branch_jobs(played, self.st["branches"])
        return played

    def cut_jobs(self, n, cuts):
        """A round's n games when some are cut short on purpose ("cut": {"tick", "n"}): which ones
        is settled here, before any of them has made a move, so it cannot depend on how they go.
        Only games without a mood are cut (the forecaster is not good enough on mood games: they
        all play in full, as many as in any round). The seeds are the round's own (seed x 1e6 +
        round x 1000 + i): the full games keep consecutive numbers, as their records' names need."""
        base = self.st["seed"] * 1_000_000 + self.round * 1000
        seeds = [base + i for i in range(n)]
        plain = [i for i, s in enumerate(seeds) if self.mood_of(s) is None]
        rng = np.random.default_rng([self.st["seed"], self.round, 13])
        pick = set(rng.choice(plain, size=min(cuts, len(plain)), replace=False).tolist()) if plain else set()
        jobs, k = [], 0
        for i, s in enumerate(seeds):
            if i in pick:
                jobs.append(("cut", s, os.path.join(self.dir, "rec", f"c{self.round:05d}-{i:03d}.rec")))
            else:
                jobs.append(("play", s, os.path.join(self.dir, "rec", f"g{self.games + k:07d}.rec")))
                k += 1
        return jobs

    def branch_jobs(self, played, n):
        """n branch games of this round's games (played): each one of them, drawn uniformly, played
        again (the same seed, the same weights and mood) with one decision forced by the neutral
        rule (branch.pick: K uniform over the game's decisions, the move from what its record says
        was possible at K). The game being the same up to K, what was possible at K is the same,
        so the force can be taken (a build may still find no tile: "force not possible", and the
        game is not learned from). After K the random stream starts afresh (reseed): his own play
        from the new town, not a copy of the old game's draws. [(kind, seed, record, result)]"""
        from . import branch as B
        done = [(seed, rec) for kind, seed, rec, res in played if kind == "play" and res is not None]
        if not done:
            return []
        rng = np.random.default_rng([self.st["seed"], self.round, 11])
        self.forced = {}        # (record path -> what was forced; read by learn_round)
        jobs = []
        for i in range(n):
            seed, rec = done[int(rng.integers(len(done)))]
            _, g = game(rec)
            k, a = B.pick(g, self.spec["actions"], rng)
            if a is None:
                continue
            path = os.path.join(self.dir, "rec", f"b{self.round:05d}-{i:03d}.rec")
            reseed = B.reseed_of(seed, k, a)
            self.forced[path] = {"of": int(os.path.basename(rec)[1:8]), "k": k, "tick": int(g["tick"][k]), "a": int(a), "action": self.spec["actions"][a],
                                 "drawn": self.spec["actions"][int(g["action"][k])], "reseed": reseed}
            jobs.append(("branch", seed, path, (k, a, reseed)))
        return self.play_jobs(jobs)

    def now(self, **kw):
        """RUN/now.json, for the console's top bar: what the run is doing this minute (phase: exam,
        playing, practice or learning; played of `of` games of the phase; games a minute over the
        last two minutes of play; the round; the games learned from so far). Written whole each time."""
        import threading
        if not hasattr(self, "_now"):
            self._now, self._ends, self._now_lock = {"run": os.path.basename(self.dir)}, [], threading.Lock()
        with self._now_lock:
            t = time.time()
            if kw.pop("game", False):
                self._ends.append(t)
                self._now["played"] = self._now.get("played", 0) + 1
            self._ends = [e for e in self._ends if t - e < 120]
            self._now.update(kw, round=self.round, games=self.games, per_min=round(len(self._ends) / 2, 1), time=round(t, 1))
            try:
                tmp = os.path.join(self.dir, "now.json.tmp")
                with open(tmp, "w") as f:
                    json.dump(self._now, f)
                os.replace(tmp, os.path.join(self.dir, "now.json"))
            except OSError:
                pass

    def play_jobs(self, jobs):
        todo, out = list(jobs), []
        if jobs:
            self.now(phase={"exam": "exam", "branch": "practice"}.get(jobs[-1][0], "playing"), played=0, of=len(jobs))

        def work(w):
            got = []
            while True:
                try:
                    job = todo.pop(0)
                except IndexError:
                    return got
                kind, seed, rec = job[:3]
                force = job[3] if len(job) > 3 else None       # (a branch game: (K, A, reseed))
                for attempt in range(3):
                    try:
                        mood = self.mood_of(seed) if kind in ("play", "branch", "cut") else None
                        ends = {"end": self.st["cut"]["tick"] + self.st["every"]} if kind == "cut" else ({"end": E.END + self.st["rest"]} if self.st.get("rest") else {})
                        file = self.weights if mood is None else self.mood_weights(mood, os.path.join(self.dir, f"weights-{w.pid}.bin"))
                        res, _ = PP.play_policy(w, file, rec, seed=seed, greedy=kind == "greedy", **ends,
                                                **({"force": force} if force else {}))
                        got.append((kind, seed, rec, res))
                        self.now(game=True)
                        if self.progress:       # (a sign of life for the console: a round's rows are written at its end)
                            try:
                                os.utime(self.progress.name)
                                os.utime(os.path.join(self.dir, "games.jsonl"))
                            except OSError:
                                pass
                        break
                    except Exception as e:      # (a window that lost a game plays it again)
                        print(f"  game failed on {w.pid} ({str(e)[:120]}), again", flush=True)
                        w.clean = False
                        if "shcman is not running" in str(e):       # the manager is away: wait for it (up to
                            from shcbot import man                  # ten minutes) before the game's next try
                            end = time.time() + 600
                            while time.time() < end and not man.up():
                                time.sleep(2)
                            time.sleep(3)
                else:
                    got.append((kind, seed, rec, None))

        with cf.ThreadPoolExecutor(len(self.windows)) as ex:
            for got in ex.map(work, self.windows):
                out += got
        return sorted(out, key=lambda j: j[2])

    # --- the exam: the same EXAM games (the same dice) for every version of him, never learned from ---
    EXAM, EXAM_EVERY, EXAM_SEED = 64, 4, 77_000_000

    def cut_game(self, g, at, mood):
        """A game cut short on purpose, as a game to learn from. g: its record, which has the
        decision at the cut's tick (the town there is what the forecaster reads; the move he made
        there is not learned from, nothing having come of it) and may run a little past it (the
        game goes on until its end is read: those decisions are dropped). at: his score at each decision.
        Returns (game, facts): its decisions before the cut, with scores ending in score at the
        cut + the forecast of what was still to come; "edge" is the town at the cut."""
        i = self.st["cut"]["tick"] // self.st["every"] - 1
        if int(g["n"]) <= i or int(g["tick"][i]) != self.st["cut"]["tick"]:
            raise ValueError(f"a cut game's record has no decision at tick {self.st['cut']['tick']}")
        gain = self.forecast.gain(g["obs"][i], mood)
        out = {k: g[k][:i] for k in ("obs", "mask", "action", "logp", "gold", "people")}
        if g.get("drops") is not None:
            d = g["drops"]
            out["drops"] = {k: v[d["at"] < i] for k, v in d.items()}
        out.update(scores=np.append(np.asarray(at[:i], dtype=np.float32), np.float32(at[i] + gain)), mood=mood, cut=True, edge=g["obs"][i], at=float(at[i]))
        return out, {"at": round(float(at[i]), 2), "forecast": round(float(at[i] + gain), 2)}

    def tails(self, games):
        """For this round's cut games: the curiosity reward each would still have met (weight
        included). The town at the cut gives its own bonus. For the rest of the game: what this
        round's full games without a mood met after that tick, as a line on two things known at the
        cut, the score there and the bonus of the town there (least squares over those games; with
        fewer than 12 of them, their average). A plain average would give every town the same,
        and a weak or unusual town really meets more: measured, runs/research/critic-audit."""
        cuts = [g for g in games if g.get("cut")]
        w = self.st["curiosity"]
        if not cuts or not w:
            return
        i = self.st["cut"]["tick"] // self.st["every"] - 1       # (the decision at the cut's tick)
        f = lambda a: torch.as_tensor(np.asarray(a), dtype=torch.float32).to(self.device)
        full = [g for g in games if not g.get("cut") and g.get("learn_from") is None and g.get("mood") is None and len(g["obs"]) > i + 1 and "scores" in g]
        rest = np.array([float(self.curious.bonus(f(g["obs"][i + 1:])).sum()) for g in full])
        edge = lambda obs: float(self.curious.bonus(f(obs[None]))[0])
        line = None
        if len(full) >= 12:
            X = np.array([[1.0, float(g["scores"][i]), edge(g["obs"][i])] for g in full])
            line = np.linalg.lstsq(X, rest, rcond=None)[0]
        for g in cuts:
            e = edge(g["edge"])
            more = float(np.dot(line, [1.0, g["at"], e])) if line is not None else (float(rest.mean()) if len(rest) else 0.0)
            g["tail"] = w * (e + max(more, 0.0))

    def score(self, res):
        if self.st.get("goal") == "people":
            return people_score(res.people)
        if self.st.get("goal") == "wealth":
            return wealth_score(res.gold + (res.wealth or {}).get("goods", 0), res.people)
        return army_score(res.army) if self.st.get("army") else S.value(res.gold, res.people)

    def exam(self):
        self.write_weights()
        d = os.path.join(self.dir, "exam")
        os.makedirs(d, exist_ok=True)
        got = self.play_jobs([("exam", self.EXAM_SEED + i, os.path.join(d, f"r{self.round:05d}-{i:03d}.rec")) for i in range(self.EXAM)])
        sc = sorted((self.score(r), r.gold, r.people) for _, _, _, r in got if r is not None)
        if not sc:
            return None
        a = np.array(sc)
        line = {"round": self.round, "games": self.games, "time": time.time(), "n": len(sc), "mean": round(float(a[:, 0].mean()), 2),
                "median": float(a[len(a) // 2, 0]), "low": float(a[len(a) // 10, 0]), "worst": float(a[0, 0]), "top": float(a[-1, 0]),
                "gold": round(float(a[:, 1].mean())), "people": round(float(a[:, 2].mean()), 1)}
        with open(os.path.join(self.dir, "exams.jsonl"), "a") as f:
            f.write(json.dumps(line) + "\n")
        print(f"exam before round {self.round}: {line['n']} set games, mean {line['mean']}, median {line['median']}, the low tenth {line['low']}, worst {line['worst']}, top {line['top']}", flush=True)
        return line

    # --- drift: his chance of each kind of move in the same set of situations, after every round ---
    def kinds(self):
        """For each action the kind it counts under: a build by its building, the rest by their word."""
        names = {str(t): v["name"] for t, v in self.space.types.items()}
        out = []
        for a in self.spec["actions"]:
            p = a.split()
            out.append(names.get(p[1], p[1]) if p[0] == "build" else (" ".join(p[:2]) if p[0] == "market" else p[0]))
        return out

    def gold_kinds(self):
        return {v["name"] for v in self.space.types.values() if (v.get("cost") or [0])[-1] >= 100}

    def drift(self):
        f = os.path.join(self.dir, "probe.npz")
        if not os.path.exists(f):                       # the situations: every decision of 40 games just played
            recs = sorted(x for x in os.listdir(os.path.join(self.dir, "rec")) if x.startswith("g"))[-40:]
            gs = [game(os.path.join(self.dir, "rec", x))[1] for x in recs]
            np.savez_compressed(f, obs=np.concatenate([g["obs"] for g in gs]), mask=np.concatenate([g["mask"] for g in gs]), round=self.round)
        z = np.load(f)
        with torch.no_grad():
            pr = self.policy.dist(torch.as_tensor(z["obs"], dtype=torch.float32, device=self.device), torch.as_tensor(z["mask"], dtype=torch.float32, device=self.device)).probs.mean(0).cpu().numpy()
        out = {}
        for k, v in zip(self.kinds(), pr):
            out[k] = out.get(k, 0.0) + float(v)
        with open(os.path.join(self.dir, "drift.jsonl"), "a") as fh:
            fh.write(json.dumps({"round": self.round, "chance": {k: round(v, 6) for k, v in out.items()}}) + "\n")
        return out

    def replay(self, row, res, name):
        """A game as a replay file the console can play in a game window (replays/NAME.json):
        the game's settings and seed, and what he did as steps on ticks (played again they give
        the same game: checked on econ5's game 935)."""
        from . import genome as G
        f = res.replay_file(f"{self.name} game {row['id']}: score {row['score'][0]} ({row['score'][1]:,} gold, {row['score'][2]} people), round {row['round']}")
        f["steps"] = [{"tick": 1, "cmd": r} for r in E.RULES] + [{"tick": t, "cmd": G.command(st)} for t, st in row["genome"]["timed"]]
        os.makedirs(S.REPLAYS, exist_ok=True)
        json.dump(f, open(os.path.join(S.REPLAYS, name + ".json"), "w"))

    def learn_round(self, played):
        games, rows, results = [], [], {}
        took, t0 = {}, [time.time()]

        def lap(name):      # (seconds each part of the round's learning took: rounds.jsonl "took")
            t = time.time()
            took[name] = round(took.get(name, 0.0) + t - t0[0], 1)
            t0[0] = t
        cutlog = []
        for kind, seed, rec, res in played:
            if res is None:
                continue
            _, g = game(rec)
            if kind == "cut":
                at = scores_at(g, self.spec["obs"])
                mood = self.mood_of(seed)
                cg, facts = self.cut_game(g, at, mood)
                games.append(cg)
                cutlog.append({"round": self.round, "seed": seed, "mood": mood is not None, **facts})
                continue
            score = self.score(res)
            army = {}
            if self.st.get("army"):
                # His score at each decision is the figure he was shown there; the end's is the game's.
                at = g["obs"][:, self.spec["obs"].index("army:archers")] * 1000.0
                g = {**g, "scores": np.append(np.round(at), score)}
                a = res.army or {}
                can = (a.get("gold") or 0) // max(a.get("price") or 80, 1)
                army = {"army": {"archers": int(score), "post": int(bool(a.get("post"))), "idle": a.get("idle"), "people": a.get("people"), "gold": a.get("gold"),
                                 # what held it back: no post, his gold, or his people
                                 "short": "post" if not a.get("post") else ("gold" if can < (a.get("people") or 0) else "people")}}
            if self.st.get("goal") == "people":
                # (He is rewarded in people, as counted at each decision and at the end.)
                g = {**g, "scores": np.append(g["people"].astype(np.float32), float(res.people))}
            if self.st.get("goal") == "wealth":
                # His score at each decision, by the same rule, from what he was shown there.
                at = scores_at(g, self.spec["obs"])
                g = {**g, "scores": np.append(np.array(at, dtype=np.float32), score)}
                # (What the forecaster says of this full game at its tick, beside the real ending:
                # a measurement only.)
                fi = self.forecast.tick // self.st["every"] - 1 if getattr(self, "forecast", None) and kind == "play" else None
                if fi is not None and g["n"] > fi:
                    cutlog.append({"round": self.round, "id": self.games, "full": True, "mood": self.mood_of(seed) is not None,
                                   "at": round(float(at[fi]), 2), "forecast": round(float(at[fi] + self.forecast.gain(g["obs"][fi], self.mood_of(seed))), 2), "final": score})
            mood = self.mood_of(seed) if kind in ("play", "branch") else None
            tag = {}
            if kind == "branch":
                # A branch game (branch_jobs): learned from after its forced decision only, and
                # only when the record says that decision was the one forced.
                info = self.forced.pop(rec)
                at, impossible = forced_at(g)
                ok = at == info["k"]
                tag = {"branch": {**info, "forced": ok, "not_possible": impossible}}
                if ok:
                    games.append({**g, "end": (res.gold, res.people), "mood": mood, "learn_from": at + 1})
            if kind in ("play", "branch"):
                if kind == "play":
                    games.append({**g, "end": (res.gold, res.people), "mood": mood})
                if self.progress and kind == "play":
                    self.progress.write(f"{self.games},{int(time.time())},{score},{res.gold},{res.people},{int(max(g['people'].max(), res.people))},0,0,policy\n")
                results[self.games] = res
                extra = {}
                try:        # (what the console's replay view reads: the town at its checkpoints, the works)
                    from . import diagnose as D
                    extra = {"summary": S.Search.summary(res), "diag": D.diagnose(res, self.space)}
                except Exception as err:
                    extra = {"summary": res.summary()}
                did = what_it_did(self.spec, g)
                rows.append({"id": self.games, "round": self.round, "seed": seed, "score": [score, res.gold, res.people],
                             "what": in_words(self.space, did, self.round),
                             "peak": int(max(g["people"].max(), res.people)),
                             # dropped: builds he chose that had no ground and were chosen again
                             "dropped": int(g["dropped"].sum()),
                             "decisions": int(g["n"]), "did": int((g["action"] > 0).sum()), "refused": int(((g["action"] > 0) & (g["accepted"] == 0)).sum()),
                             "taxed": safely(taxed, self.spec, g, res.people),
                             "genome": {"lanes": [], "timed": did}, "ops": ["branch" if tag else "policy"], "parent": None, **({"mood": True} if mood is not None else {}), **army, **tag,
                             **({"wealth": res.wealth} if self.st.get("goal") == "wealth" else {}), **extra})
                self.games += 1
            else:
                rows.append({"round": self.round, "greedy": True, "score": [score, res.gold, res.people],
                             "genome": {"lanes": [], "timed": what_it_did(self.spec, g)}})
        lap("read")
        if self.st.get("norm") and games:
            seen = np.concatenate([np.asarray(g["obs"], dtype=np.float32) for g in games])
            self.policy.fit(seen)
            self.critic.fit(seen)
        lap("level")
        self.tails(games)
        if cutlog:
            with open(os.path.join(self.dir, "forecasts.jsonl"), "a") as f:
                for c in cutlog:
                    f.write(json.dumps(c) + "\n")
        b = L.batch(games, self.critic, self.device, curiosity=self.curious, weight=self.st["curiosity"], lam=self.st.get("lam", 0.95))
        plain = L.batch(games, self.critic, self.device, lam=self.st.get("lam", 0.95))
        fit = L.explained(plain, self.critic)
        lap("batch")
        elite = self.elite_set(games) if self.st.get("elite") else None
        info = L.improve(self.policy, self.critic, self.opt, b, epochs=self.st["epochs"], size=self.st.get("batch", 4096), entropy=self.st["entropy"],
                         target_kl=-1.0 if self.round < self.st.get("warm", 0) else self.st.get("kl", 0.03), vopt=self.vopt,
                         elite=elite, elite_weight=float(self.st.get("elite") or 0.0))
        if elite is not None:
            print(f"elite in round {self.round}: {self.elite_line}, their choices' weighted chance {info.get('elite_logp')}", flush=True)
        del elite
        lap("improve")
        self.curious.learn(b["obs"])
        lap("curious")
        # (The round's figures, its best game and the safety net are his own games': no branch game.)
        mine = [r for r in rows if "id" in r and "branch" not in r]
        scores = sorted(r["score"][0] for r in mine)
        top = max(mine, key=lambda r: r["score"][0])
        # The round's best game is kept as a replay; the best ever also as bot-NAME (what gives
        # the console the settings to play any game of the run).
        self.replay(top, results[top["id"]], f"{self.name}-r{self.round:04d}")
        if self.best is None or top["score"][0] > self.best[0] or not os.path.exists(os.path.join(S.REPLAYS, f"bot-{self.name}.json")):
            self.replay(top, results[top["id"]], f"bot-{self.name}")
        if self.best is None or top["score"][0] > self.best[0]:
            self.best = top["score"] + [top["id"]]
        greedy = [r["score"] for r in rows if r.get("greedy")]
        line = {"round": self.round, "games": self.games, "time": time.time(),
                "mean": round(float(np.mean(scores)), 2), "median": scores[len(scores) // 2], "top": top["score"], "greedy": greedy[0] if greedy else None,
                "best": self.best, "value_fit": round(fit, 3),
                # of all decisions, how many were "nothing"; and what a game that does nothing at all scores
                "nothing": round(float((b["action"] == 0).float().mean()), 3), "idle_score": people_score(4) if self.st.get("goal") == "people" else 0.0 if self.st.get("army") else S.value(2999, 4),
                # a game's moves: made, chosen but impossible (no ground: dropped and chosen again), refused by the game
                "moves": round(float(np.mean([r["did"] for r in mine])), 1),
                "dropped": round(float(np.mean([r["dropped"] for r in mine])), 1),
                "refused": round(float(np.mean([r["refused"] for r in mine])), 2),
                # how much of what he learned from was the curiosity bonus (0: none of it)
                "bonus_share": round(float((b["ret"] - plain["ret"]).abs().mean() / (b["ret"].abs().mean() + 1e-8)), 3),
                # gold a game spent on buildings that cost gold; the spread of what he learned from
                "gold_builds": round(float(np.mean([sum((self.space.types[st[1]].get("cost") or [0])[-1] for _, st in r["genome"]["timed"] if st[0] == "build") for r in mine])), 1),
                "adv_mean": round(float(b["adv"].mean()), 4), "adv_std": round(float(b["adv"].std()), 4),
                **{k: round(v, 4) for k, v in info.items()}}
        if self.st.get("moods") and self.policy.moods():
            # His plain games and the games played in a mood, apart: the plain ones are what he is.
            for key, want in (("mean_plain", False), ("mean_mood", True)):
                v = [r["score"][0] for r in mine if bool(r.get("mood")) == want]
                line[key] = round(float(np.mean(v)), 2) if v else None
        if self.st.get("army"):
            arm = [r["army"] for r in mine]
            line.update(gold=round(float(np.mean([r["score"][1] for r in mine]))), people=round(float(np.mean([r["score"][2] for r in mine])), 1),
                        post=round(float(np.mean([x["post"] for x in arm])), 3), idle=round(float(np.mean([x["idle"] or 0 for x in arm])), 1),
                        short={k: sum(x["short"] == k for x in arm) for k in ("post", "gold", "people")})
        br = [r["branch"] for r in rows if "branch" in r]
        if br:
            # (branch games: how many, how many were forced as asked and learned from, their mean
            # score beside the round's)
            line["branches"] = {"n": len(br), "forced": sum(x["forced"] for x in br), "not_possible": sum(x["not_possible"] for x in br),
                                "mean": round(float(np.mean([r["score"][0] for r in rows if "branch" in r])), 2)}
        lap("figures")
        try:
            now = self.drift()
            line["chance_gold_builds"] = round(sum(v for k, v in now.items() if k in self.gold_kinds()), 5)
        except Exception as err:
            print(f"  drift: {err}", flush=True)
        lap("drift")
        with open(os.path.join(self.dir, "games.jsonl"), "a") as f:
            for r in rows:
                if "id" in r:
                    f.write(json.dumps(r) + "\n")
        lap("games")
        # Each game's full record (the town, stores and popularity at every checkpoint, what each
        # step did), one gzip member a game, as the plan searches keep it.
        import gzip
        with open(os.path.join(self.dir, "frames.jsonl.gz"), "ab") as f:
            for r in rows:
                if "id" in r:
                    res = results[r["id"]]
                    rec = {"id": r["id"], "checks": res.checks, "frames": getattr(res, "frames", {}), "trace": res.trace,
                           "once": getattr(res, "once", {}), "whys": getattr(res, "whys", []), "saws": getattr(res, "saws", []), "prints": getattr(res, "prints", [])}
                    f.write(gzip.compress((json.dumps(rec, separators=(",", ":")) + "\n").encode(), 6))
        lap("frames")
        line["took"] = took
        with open(os.path.join(self.dir, "greedy.jsonl"), "a") as f:
            for r in rows:
                if r.get("greedy"):
                    f.write(json.dumps(r) + "\n")
        with open(os.path.join(self.dir, "rounds.jsonl"), "a") as f:
            f.write(json.dumps(line) + "\n")
        try:        # (his openings this round: a measurement for us, openings.py; never an input of his)
            from . import openings as O
            played = [r for r in rows if "id" in r and not r.get("branch")]
            if played:
                fam = O.families(played, {t: v["name"] for t, v in self.space.types.items()})
                with open(os.path.join(self.dir, "openings.jsonl"), "a") as f:
                    f.write(json.dumps({"round": self.round, "games": self.games, "until": O.OPENING, "top": O.TOP, "openings": fam}) + "\n")
                print(f"openings in round {self.round}: {len(fam)} kinds: {O.in_a_line(fam)}", flush=True)
        except Exception as err:
            print(f"openings: not written ({err})", flush=True)
        if self.progress:
            self.progress.flush()
        if self.st.get("mood_step"):
            if getattr(self, "moodlog", None) is not None:
                self.moodlog += [(self.round, r["seed"], float(r["score"][0]), bool(r.get("mood"))) for r in rows if "id" in r and "branch" not in r]
            try:
                did = self.mood_step()
            except Exception as err:
                did = {"error": str(err)[:200]}
            if did is not None:
                with open(os.path.join(self.dir, "moodsteps.jsonl"), "a") as f:
                    f.write(json.dumps({"round": self.round, **did}) + "\n")
                print(f"mood step in round {self.round}: {did}", flush=True)
        self.round += 1
        self.save()
        if self.round % 5 == 0:                         # every fifth round his whole state is kept
            os.makedirs(os.path.join(self.dir, "checkpoints"), exist_ok=True)
            shutil.copyfile(self.net, os.path.join(self.dir, "checkpoints", f"r{self.round:04d}.pt"))
        return line


def play(a):
    run = Run(a.name, a.pids, {k: getattr(a, k) for k in DEFAULTS if getattr(a, k, None) is not None})
    t0, g0 = time.time(), run.games
    while a.rounds is None or run.round < a.rounds:
        if run.round % run.EXAM_EVERY == 0:
            run.exam()
        played = run.play_round(run.st["games"])
        done = sum(1 for kind, _, _, res in played if kind == "play" and res is not None)
        if done < run.st["games"] / 2:      # (the windows are not playing: nothing to learn from, and nothing is saved)
            print(f"round {run.round}: only {done} of {run.st['games']} games were played. Stopped before learning; the round is not counted.", flush=True)
            run.now(phase="stopped", played=done, of=run.st["games"])
            sys.exit(2)
        run.now(phase="learning", played=0, of=0)
        line = run.learn_round(played)
        went, safe = run.safety(line.get("mean_plain") or line["mean"])
        rate = (run.games - g0) / (time.time() - t0) * 60
        print(f"round {line['round']}: {line['games']} games, {rate:.0f}/min, mean {line['mean']}, top {line['top'][0]}, "
              f"his best play {line['greedy'][0] if line['greedy'] else '-'}, best ever {line['best'][0]}, nothing {line['nothing']:.0%}, moves {line['moves']} (+{line['dropped']} impossible, {line['refused']} refused), "
              f"value fit {line['value_fit']}, bonus share {line['bonus_share']}, kl {line.get('kl')}, steps {line.get('steps')}, entropy {line.get('entropy')}", flush=True)
        if went is not None:
            print(f"he fell: {run.FALL} rounds in a row under {run.SHARE:.0%} of his best stretch ({safe['best']}). Went back to the copy of round {went}; the fallen one is kept.", flush=True)


def teach(a):
    """Old plan games played again with teacher mode on: what each plan did, as records."""
    run = Run(a.name, a.pids, {k: getattr(a, k) for k in DEFAULTS if getattr(a, k, None) is not None})
    jobs = []
    for src in a.sources:
        rows = {}
        for e in S.log_lines(os.path.join(RUNS, src, "games.jsonl")):
            if e.get("genome") and e.get("score"):
                rows[e["id"]] = e
        st = os.path.join(RUNS, src, "settings.json")
        rules = json.load(open(st)) if os.path.exists(st) else {}
        top = sorted(rows.values(), key=lambda e: -e["score"][0])[:a.top]
        jobs += [(src, e, rules) for e in top]
        print(f"{src}: the best {len(top)} of {len(rows)} games (scores {top[-1]['score'][0]} to {top[0]['score'][0]}), rules {rules or 'none'}", flush=True)
    # (The module switches that turn a plan into commands are one set a process: one source's rules at a time.)
    done = []
    for src in a.sources:
        mine = [j for j in jobs if j[0] == src]
        S.apply_settings(mine[0][2] if mine else {})
        todo = list(mine)

        def work(w):
            got = []
            while True:
                try:
                    _, e, _ = todo.pop(0)
                except IndexError:
                    return got
                rec = os.path.join(run.dir, "teach", f"{src}-{e['id']}.rec")
                try:
                    res, stats = PP.watch_plan(w, e["genome"], rec)
                    same = [res.gold, res.people] == list(e["score"][-2:])
                    got.append({"source": src, "id": e["id"], "score": e["score"], "played": [res.gold, res.people], "same": same, "rec": rec, "stats": stats})
                except Exception as ex:
                    w.clean = False
                    got.append({"source": src, "id": e["id"], "error": str(ex)[:200]})

        with cf.ThreadPoolExecutor(len(run.windows)) as ex:
            for got in ex.map(work, run.windows):
                done += got
    json.dump(done, open(os.path.join(run.dir, "teach", "index.json"), "w"))
    ok = [d for d in done if d.get("same")]
    print(f"{len(done)} plan games watched: {len(ok)} ended as logged, {sum(1 for d in done if 'error' in d)} failed, "
          f"{sum(1 for d in done if d.get('same') is False)} ended differently (left out of the imitation data)", flush=True)


def teacher_set(run, exact_within=6):
    """The imitation data: every decision of the watched games that ended as logged. For a build
    the plan's tile is seldom an anchor's: unless it landed within `exact_within` tiles of the
    recorded anchor's, any anchor of that building type counts as the plan's choice."""
    idx = json.load(open(os.path.join(run.dir, "teach", "index.json")))
    obs, mask, act, ok = [], [], [], []
    n_act = run.spec["n_act"]
    for d in idx:
        if not d.get("same"):
            continue
        _, g = game(d["rec"])
        want = np.zeros((g["n"], n_act), dtype=np.float32)
        want[np.arange(g["n"]), g["action"]] = 1
        for i, a in enumerate(g["action"]):
            if 1 <= a <= run.n_builds and (g["flags"][i] & 4):          # not its anchor's exact tile
                t = (a - 1) // BUILD_ANCHORS
                want[i, 1 + t * BUILD_ANCHORS:1 + (t + 1) * BUILD_ANCHORS] = 1
        m = np.maximum(g["mask"], want)        # (what the plan did was possible, whatever the mask said)
        obs.append(g["obs"]), mask.append(m), act.append(g["action"]), ok.append(want)
    f = lambda v: torch.as_tensor(np.concatenate(v)).to(run.device)
    return f(obs), f(mask), f(act).long(), f(ok)


def clone(a):
    run = Run(a.name, [])
    run.n_builds = sum(1 for s in run.spec["actions"] if s.startswith("build "))
    obs, mask, act, ok = teacher_set(run)
    n = len(obs)
    nothing = (act == 0).float().mean().item()
    print(f"{n} decisions to imitate, {nothing:.0%} of them 'nothing'", flush=True)
    perm = torch.randperm(n, device=obs.device, generator=torch.Generator(device=obs.device).manual_seed(1))
    hold, train = perm[: n // 10], perm[n // 10:]
    opt = torch.optim.Adam(run.policy.parameters(), 1e-3)
    for epoch in range(a.passes):
        loss, hit = L.clone_any(run.policy, opt, obs[train], mask[train], ok[train])
        with torch.no_grad():
            d = run.policy.dist(obs[hold], mask[hold])
            held = ok[hold].gather(1, d.logits.argmax(-1, keepdim=True)).mean().item()
            acted = act[hold] > 0
            held_acts = ok[hold][acted].gather(1, d.logits[acted].argmax(-1, keepdim=True)).mean().item()
        if epoch % 5 == 0 or epoch == a.passes - 1:
            print(f"pass {epoch}: loss {loss:.3f}, first choice is the plan's: {hit:.1%} of the learned decisions, "
                  f"{held:.1%} of decisions kept aside ({held_acts:.1%} of those where the plan did something)", flush=True)
    run.save()
    run.write_weights()
    print("saved", run.net, flush=True)


def taxed_file(a):
    """`taxed NAME`: what each tax setting brought in, for the run's games played before their log
    line had it, into RUN/taxed.jsonl ({"id", "taxed"} a line; the console reads it). Reads only;
    safe beside a running run."""
    run = os.path.join(RUNS, a.name)
    spec = json.load(open(os.path.join(run, "spec.json")))
    out, n = os.path.join(run, "taxed.jsonl"), 0
    with open(os.path.join(run, "games.jsonl")) as f, open(out + ".part", "w") as w:
        for line in f:
            r = json.loads(line)
            rec = os.path.join(run, "rec", "g%07d.rec" % r["id"]) if "id" in r else ""
            if "taxed" in r or not os.path.exists(rec):
                continue
            try:
                _, g = game(rec)
                if g["action"].max() >= len(spec["actions"]):
                    continue        # (played on an earlier list of moves)
                rows = taxed(spec, g, r["score"][-1])
            except Exception:
                continue
            if [x[:2] for x in rows[1:]] != [[t, s[1]] for t, s in r["genome"]["timed"] if s[0] == "tax"]:
                continue            # (the record does not match the log's moves: say nothing)
            w.write(json.dumps({"id": r["id"], "taxed": rows}) + "\n")
            n += 1
    os.replace(out + ".part", out)
    print(n, "games ->", out)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("taxed").add_argument("name")
    for name in ("teach", "clone", "play"):
        p = sub.add_parser(name)
        p.add_argument("name")
        p.add_argument("--pids", type=int, nargs="*", default=[])
        for k, v in DEFAULTS.items():
            # (bool("false") is True: an on/off setting is read as a word)
            p.add_argument("--" + k, type=(lambda w: w.lower() in ("1", "true", "yes", "on")) if isinstance(v, bool) else type(v))
    sub.choices["teach"].add_argument("--from", dest="sources", nargs="+", required=True)
    sub.choices["teach"].add_argument("--top", type=int, default=300)
    sub.choices["clone"].add_argument("--passes", type=int, default=40)
    sub.choices["play"].add_argument("--rounds", type=int)
    a = ap.parse_args()
    {"teach": teach, "clone": clone, "play": play, "taxed": taxed_file}[a.cmd](a)


if __name__ == "__main__":
    main()
