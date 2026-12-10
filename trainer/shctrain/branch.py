"""Replaying a game with one decision changed (runs/research/counterfactual-rollouts.md).

Our games repeat exactly: the same network and seed give the same record. So "what if he had done
A at decision K" is played, not estimated: the game is played again from tick 0 with `policy
force K A` (the agent takes A at decision K instead of drawing; policy_play.play_policy force=).

    python -m shctrain.branch RUN --net FILE --pids P P --seeds S S .. --out NAME  WHAT [--stream shared|fresh|both]

RUN is a run folder (runs/train/RUN; only read: its settings.json and spec.json); FILE a network
file of it (net.pt, net-paused-champion.pt, ...). Each seed's game is first played with nothing
forced (the original: what was possible at each decision is read from its record), then its
branches. WHAT is one of
    --at K:A ..             these decisions and actions (A: an action's index, or its name in the spec)
    --same N                N decisions (K uniform over the game's) forced to what the original drew there
    --action A --ks N       action A at N different decisions (K uniform)
    --neutral M --ks N      M different moves by the neutral rule (`neutral`) at each of N decisions
    --neutral M --ticks T ..  the same at the first decision on or after each of these ticks
--stream: after K the random stream goes on as in the original (shared: "common random numbers"),
or starts from a new seed (fresh), or both (each branch is played twice).
Writes runs/train/branches/NAME/: games.jsonl (one line a game: the original's score and the
branch's, K, the action, the stream, whether it was forced or not possible), rec/, weights.bin.
Scores are the run's own (rl.Run.score). A game a window loses (a reload, a crash) is played again.
"""
import argparse
import concurrent.futures as cf
import json
import os
import sys
import threading
import time
import types

import numpy as np

from . import learn as L
from . import policy_play as PP
from . import rl
from . import space as SPACE
from .paths import RUNS

OUT = os.path.join(RUNS, "branches")


# --- what is forced: the neutral rule (the design's "use B"; also rl.py's branch games) ---

def neutral(actions, allowed, rng):
    """One move by the neutral rule, which names no building: a kind uniformly among the kinds
    with a possible move (nothing, build, tax, rations, market buy, market sell, sleep, gap), then
    within it a type or good uniformly among those possible (learn.groups' middle groups), then the
    rest (the anchor, the amount, on or off) uniformly. allowed: the decision's mask [N] (the
    record's: what was possible there). None when nothing is possible."""
    kind_of, mid_of, _, _ = L.groups(actions)
    can = [a for a in range(len(actions)) if allowed[a] > 0.5]
    if not can:
        return None
    kinds = sorted({kind_of[a] for a in can})
    k = kinds[rng.integers(len(kinds))]
    mids = sorted({mid_of[a] for a in can if kind_of[a] == k})
    m = mids[rng.integers(len(mids))]
    pool = [a for a in can if kind_of[a] == k and mid_of[a] == m]
    return pool[rng.integers(len(pool))]


def pick(g, actions, rng):
    """A branch of the game g (its record, rl.game): K uniform over its decisions, the move by the
    neutral rule from what was possible at K. (K, A); A None when nothing was possible."""
    k = int(rng.integers(g["n"]))
    return k, neutral(actions, g["mask"][k], rng)


forced_at = rl.forced_at


def same_record(a, b):
    """Two records of one seed are the same game (the forced flag aside)."""
    if a["n"] != b["n"]:
        return False
    for k in ("tick", "gold", "people", "action", "accepted", "code", "x", "y", "dropped", "obs", "mask", "logp"):
        if not np.array_equal(a[k], b[k]):
            return False
    return np.array_equal(a["flags"] & ~(rl.FLAG_FORCED | rl.FLAG_FORCE_NOT_POSSIBLE), b["flags"] & ~(rl.FLAG_FORCED | rl.FLAG_FORCE_NOT_POSSIBLE))


def reseed_of(seed, k, a):
    """The fresh stream's seed of a branch: drawn from the game's seed, K and A (so a branch played
    again is the same game)."""
    return int(np.random.default_rng([seed, k, a, 7]).integers(1, 2 ** 31))


# --- a run's network on the windows ---

def network(run, net):
    """(settings, spec, policy) of a run folder and one of its network files (read only)."""
    import torch
    d = os.path.join(RUNS, run)
    st = {**rl.DEFAULTS, **json.load(open(os.path.join(d, "settings.json")))}
    spec = json.load(open(os.path.join(d, "spec.json")))
    s = torch.load(net if os.path.isabs(net) else os.path.join(d, net), map_location="cpu", weights_only=False)
    if s["hash"] != spec["hash"]:
        sys.exit(f"{net} was made for lists with hash {s['hash']}, the run's spec.json has {spec['hash']}")
    if st.get("moods"):
        sys.exit("a run with moods: its games are played with a mood folded into the weights, which this tool does not do")
    policy = L.Policy(spec["n_obs"], spec["n_act"], st["hidden"], quiet=st.get("quiet"), tree=L.groups(spec["actions"]) if st.get("tree") else None)
    policy.load_state_dict(s["policy"])
    return st, spec, policy


class Windows:
    """The game windows set up as the run's own (its settings; every newer switch off), checked
    against the run's lists. A window that lost a game (a reload of the agent) is set up again
    before the game's next try; if its lists are then not the run's, everything stops."""

    def __init__(self, pids, st, spec):
        from shctrain import evaluator as E
        self.st, self.spec = st, spec
        self.space = rl.the_space(st.get("army"))
        self.high = [int(t) for t in str(st.get("high") or "").split(",") if t]
        SPACE.HOME = None
        self.windows = [E.Window(p) for p in pids]
        for w in self.windows:
            self.ready(w)

    def ready(self, w):
        got = PP.setup(w, self.space, every=self.st["every"], home=self.st["home"], army=bool(self.st.get("army")), high=self.high,
                       layout=bool(self.st.get("layout")), wealth=self.st.get("goal") == "wealth")
        # (The agent's own defaults, said: a window keeps what an earlier user set.)
        w.a("policy prefilter on")
        w.a("policy gap 0")
        if got["hash"] != self.spec["hash"]:
            raise SystemExit(f"window {w.pid}: the loaded agent's lists have hash {got['hash']} "
                             f"({got['n_obs']} inputs, {got['n_act']} actions), the run's {self.spec['hash']} "
                             f"({self.spec['n_obs']}, {self.spec['n_act']}): not played")

    def play(self, jobs, weights, done=None, tries=6):
        """jobs: [{"seed", "rec", "force": (K, A, reseed) or None, ...}], over the windows; each
        game tried again (up to `tries` times) when its window loses it. done(job, res) is called
        as each ends (res None: never played). [(job, res)]"""
        from shcbot import man
        todo, out = list(jobs), []

        def work(w):
            got = []
            while True:
                try:
                    job = todo.pop(0)
                except IndexError:
                    return got
                res = None
                for attempt in range(tries):
                    try:
                        if attempt:
                            self.ready(w)
                        res, _ = PP.play_policy(w, weights, job["rec"], seed=job["seed"], force=job.get("force"))
                        break
                    except SystemExit:
                        raise
                    except Exception as e:      # (a reload or a lost game: wait for the manager, then again)
                        print(f"  game failed on {w.pid} ({str(e)[:160]}), again", flush=True)
                        w.clean, w.turbo = False, False
                        end = time.time() + 600
                        while time.time() < end and not man.up():
                            time.sleep(2)
                        time.sleep(5)
                got.append((job, res))
                if done:
                    done(job, res)

        with cf.ThreadPoolExecutor(len(self.windows)) as ex:
            for got in ex.map(work, self.windows):
                out += got
        return out


# --- the tool ---

def action_index(spec, a):
    return int(a) if str(a).isdigit() else spec["actions"].index(a)


def branches(g, seed, spec, a, rng):
    """The branches of one original game (its record g) that the command line asks for: [(K, A)]."""
    n = g["n"]
    if a.at:
        return [(int(k), action_index(spec, x)) for k, x in (p.split(":", 1) for p in a.at)]
    if a.ticks:
        ks = sorted({int(np.searchsorted(g["tick"], t)) for t in a.ticks if np.searchsorted(g["tick"], t) < n})
    else:
        ks = sorted(int(k) for k in rng.choice(n, size=min(a.ks or a.same or 1, n), replace=False))
    if a.same:
        return [(k, int(g["action"][k])) for k in ks]
    if a.action is not None:
        return [(k, action_index(spec, a.action)) for k in ks]
    out = []
    for k in ks:
        moves = []
        for _ in range(20 * a.neutral):           # (M different moves where there are M)
            m = neutral(spec["actions"], g["mask"][k], rng)
            if m is not None and m not in moves:
                moves.append(m)
            if len(moves) == a.neutral:
                break
        out += [(k, m) for m in moves]
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("run")
    ap.add_argument("--net", default="net.pt")
    ap.add_argument("--pids", type=int, nargs="+", required=True)
    ap.add_argument("--seeds", type=int, nargs="+", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--at", nargs="+")
    ap.add_argument("--same", type=int)
    ap.add_argument("--action")
    ap.add_argument("--neutral", type=int)
    ap.add_argument("--ks", type=int)
    ap.add_argument("--ticks", type=int, nargs="+")
    ap.add_argument("--stream", choices=("shared", "fresh", "both"), default="shared")
    ap.add_argument("--pick-seed", type=int, default=1, help="the seed of the draws of K and of the neutral rule")
    a = ap.parse_args(argv)
    if sum(x is not None for x in (a.at, a.same, a.action, a.neutral)) != 1:
        ap.error("say what is forced: one of --at, --same, --action, --neutral")

    st, spec, policy = network(a.run, a.net)
    out = os.path.join(OUT, a.out)
    os.makedirs(os.path.join(out, "rec"), exist_ok=True)
    log = os.path.join(out, "games.jsonl")
    if os.path.exists(log):
        sys.exit(f"{log} exists: give another --out")
    weights = os.path.join(out, "weights.bin")
    from shctrain import policy_io as P
    P.write_weights(weights, [(w.tolist(), b.tolist()) for w, b in policy.layers()], spec_hash=spec["hash"])
    json.dump({"argv": sys.argv[1:] if argv is None else argv, "run": a.run, "net": a.net, "settings": st, "hash": spec["hash"], "time": time.time()},
              open(os.path.join(out, "args.json"), "w"))
    from shcbot import man
    man.set_role(a.pids, f"research branches {a.out}")
    wins = Windows(a.pids, st, spec)
    score = lambda res: rl.Run.score(types.SimpleNamespace(st=st), res)
    t0 = time.time()

    # The originals: each seed with nothing forced.
    first = wins.play([{"seed": s, "rec": os.path.join(out, "rec", f"s{s}.rec"), "force": None} for s in a.seeds], weights)
    orig = {}
    with open(log, "a") as f:
        for job, res in first:
            if res is None:
                print(f"seed {job['seed']}: the original was not played: left out", flush=True)
                continue
            _, g = rl.game(job["rec"])
            orig[job["seed"]] = (g, score(res), res)
            f.write(json.dumps({"seed": job["seed"], "original": True, "score": score(res), "gold": res.gold, "people": res.people, "decisions": int(g["n"])}) + "\n")
    print(f"{len(orig)} originals in {time.time() - t0:.0f} s: mean {np.mean([v[1] for v in orig.values()]):.2f}", flush=True)

    rng = np.random.default_rng(a.pick_seed)
    jobs = []
    for s in a.seeds:
        if s not in orig:
            continue
        g = orig[s][0]
        for k, x in branches(g, s, spec, a, rng):
            for stream in (("shared", "fresh") if a.stream == "both" else (a.stream,)):
                reseed = reseed_of(s, k, x) if stream == "fresh" else None
                jobs.append({"seed": s, "k": k, "a": x, "stream": stream, "force": (k, x, reseed),
                             "rec": os.path.join(out, "rec", f"s{s}-k{k}-a{x}-{stream}.rec")})
    print(f"{len(jobs)} branches to play", flush=True)

    lock = threading.Lock()

    def done(job, res):
        g, base, _ = orig[job["seed"]]
        k, x = job["k"], job["a"]
        line = {"seed": job["seed"], "k": k, "tick": int(g["tick"][k]), "a": x, "action": spec["actions"][x],
                "drawn": int(g["action"][k]), "drawn_action": spec["actions"][int(g["action"][k])], "stream": job["stream"],
                "reseed": job["force"][2], "original": base}
        if res is None:
            line.update(lost=True)
        else:
            _, b = rl.game(job["rec"])
            at, impossible = forced_at(b)
            line.update(branch=score(res), diff=round(score(res) - base, 2), gold=res.gold, people=res.people,
                        forced=at == k, not_possible=impossible, same_as_original=same_record(g, b))
        with lock, open(log, "a") as f:
            f.write(json.dumps(line) + "\n")

    wins.play(jobs, weights, done=done)
    print(f"done in {time.time() - t0:.0f} s: {log}", flush=True)


if __name__ == "__main__":
    main()
