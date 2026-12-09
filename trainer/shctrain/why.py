"""Why is this step in the plan? Its history, from the run's log, and what it is worth today.

The bot does not reason about a step. A step is in a plan because a change put it there in some
ancestor and the result was kept. So "why" has two answers for every step of a game's plan:

  history  the ancestor game that first had this very step (repeated identical steps are told
           apart: each is followed back on its own), how many generations back that is, the kind of
           change that game was made by, and what that game scored against its own parent
           (other steps may have arrived in the same change: they form one arrival group)
  worth    (--worth: needs game windows) the plan played again unchanged, then once with each step
           taken out (and each rule, each action of a rule with several, and each arrival group as
           a whole): the gold, people and score it makes without it. A step whose removal changes
           nothing is dead weight.

    python3 -m shctrain.why RUN [GAME]                      (default: the run's best whole game)
    python3 -m shctrain.why RUN [GAME] --worth --pids P...  (play the plan with each step taken out)

Besides the text, runs/train/RUN/why/GAME.json is written for the console (`report` is its shape).
Nothing here knows what a good plan is: it only reads the log and measures.

How a step is followed back. Between a game and its parent, the plan's parts are matched as
sequences (difflib, per lane, the timed list and each rule's actions), so of five identical
"tax 2" steps each keeps its own place in the line. Lanes and rules are paired by how much they
share (a lane dropped when it went empty shifts the numbers of the others). A step that no longer
matches in its own lane or rule but is found, unmatched, in another (moved between lanes, or
between a lane and a rule) keeps its history. A step whose text changed (a building moved, a tax
level changed) is a new step from the game that changed it. A cross takes steps from a second plan
the log does not name: they show as arriving in the cross.
"""
import argparse
import collections
import difflib
import json
import os
import re
import sys
import time

from . import genome as G
from . import search as S

FORMAT = 1


# ---- the parts of a plan --------------------------------------------------------------------
# A part's uid: ("lane", lane, pos), ("timed", index), ("rule", index), ("act", rule, pos).
# Steps are lane, timed and act parts; a rule part is the rule itself (its when / every / times).

def _t(x):
    return json.dumps(x, separators=(",", ":"))


def header(rule):
    return _t({"when": rule.get("when"), "every": rule.get("every"), "times": rule.get("times")})


def parts(g):
    """[(uid, text)] of every part of a plan, in plan order."""
    out = [(("lane", li, i), _t(s)) for li, l in enumerate(g["lanes"]) for i, s in enumerate(l)]
    out += [(("timed", i), _t(e)) for i, e in enumerate(g.get("timed", []))]
    for ri, r in enumerate(g.get("rules") or []):
        out.append((("rule", ri), header(r)))
        out += [(("act", ri, i), _t(s)) for i, s in enumerate(r["do"])]
    return out


def _pairs(a, b):
    """The (i, j) of a's and b's items that match as sequences."""
    sm = difflib.SequenceMatcher(None, a, b, autojunk=False)
    return [(blk.a + k, blk.b + k) for blk in sm.get_matching_blocks() for k in range(blk.size)]


def _pair_up(n, m, score):
    """Pair n things with m things, most-shared first; pairs that share nothing are not made."""
    cand = sorted(((score(i, j), i, j) for i in range(n) for j in range(m)), key=lambda c: (-c[0], c[1], c[2]))
    used_i, used_j, out = set(), set(), []
    for s, i, j in cand:
        if s > 0 and i not in used_i and j not in used_j:
            used_i.add(i)
            used_j.add(j)
            out.append((i, j))
    return out


def match(child, parent):
    """{child part uid: parent part uid} for the parts the child kept from its parent."""
    m = {}
    cl = [[_t(s) for s in l] for l in child["lanes"]]
    pl = [[_t(s) for s in l] for l in parent["lanes"]]
    for ci, pj in _pair_up(len(cl), len(pl), lambda i, j: len(_pairs(cl[i], pl[j])) + (0.5 if i == j else 0)):
        for i, j in _pairs(cl[ci], pl[pj]):
            m[("lane", ci, i)] = ("lane", pj, j)
    ct = [_t(e) for e in child.get("timed", [])]
    pt = [_t(e) for e in parent.get("timed", [])]
    for i, j in _pairs(ct, pt):
        m[("timed", i)] = ("timed", j)
    cr, pr = child.get("rules") or [], parent.get("rules") or []
    ca = [[_t(s) for s in r["do"]] for r in cr]
    pa = [[_t(s) for s in r["do"]] for r in pr]

    def rscore(i, j):
        same = header(cr[i]) == header(pr[j])
        return (1000 if same and ca[i] == pa[j] else 0) + (2 if same else 0) + len(_pairs(ca[i], pa[j]))
    for ci, pj in _pair_up(len(cr), len(pr), rscore):
        m[("rule", ci)] = ("rule", pj)
        for i, j in _pairs(ca[ci], pa[pj]):
            m[("act", ci, i)] = ("act", pj, j)
    # Moved steps: an unmatched step found, unmatched, elsewhere in the parent (lanes and rule actions).
    taken = set(m.values())
    free = collections.defaultdict(collections.deque)
    for uid, text in parts(parent):
        if uid[0] in ("lane", "act") and uid not in taken:
            free[text].append(uid)
    for uid, text in parts(child):
        if uid[0] in ("lane", "act") and uid not in m and free.get(text):
            m[uid] = free[text].popleft()
    return m


def chain_of(log, game):
    """The game and its ancestors, newest first."""
    chain = [log[game]]
    seen = {game}
    while chain[-1].get("parent") in log and chain[-1]["parent"] not in seen:
        seen.add(chain[-1]["parent"])
        chain.append(log[chain[-1]["parent"]])
    return chain


def history(chain):
    """Each part of chain[0]'s plan followed back.

    {uid: (k, settings_k)}: k, how many generations back the part first appears (chain[k] has it,
    chain[k + 1] does not, or chain[k] is the oldest known game); for a rule, settings_k: since
    when its when / every / times are as they are now. Plus the per-generation change counts:
    [(added, removed, changed rules)] for chain[i] against chain[i + 1] (None for the oldest)."""
    maps = [match(chain[i]["genome"], chain[i + 1]["genome"]) for i in range(len(chain) - 1)]
    texts = [dict(parts(c["genome"])) for c in chain]
    out = {}
    for uid, text in parts(chain[0]["genome"]):
        k, cur, sk, same = 0, uid, 0, True
        while k < len(maps) and cur in maps[k]:
            cur = maps[k][cur]
            k += 1
            if same and texts[k][cur] == text:
                sk = k
            else:
                same = False
        out[uid] = (k, sk)
    counts = []
    for i, mp in enumerate(maps):
        kept = set(mp.values())
        cp, pp = texts[i], texts[i + 1]
        added = sum(1 for u in cp if u not in mp)
        removed = sum(1 for u in pp if u not in kept)
        changed = sum(1 for u, v in mp.items() if u[0] == "rule" and cp[u] != pp[v])
        counts.append((added, removed, changed))
    counts.append(None)
    return out, counts


# ---- a plan with parts taken out ------------------------------------------------------------

def without(g, uids):
    """A copy of plan g with these parts taken out (a rule uid takes the whole rule). Empty lanes
    stay (they give no commands), so the other lanes keep their numbers."""
    uids = set(uids)
    out = G.copy(g)
    out["lanes"] = [[s for i, s in enumerate(l) if ("lane", li, i) not in uids] for li, l in enumerate(g["lanes"])]
    out["timed"] = [e for i, e in enumerate(g.get("timed", [])) if ("timed", i) not in uids]
    if "rules" in g:
        rules = []
        for ri, r in enumerate(g.get("rules") or []):
            if ("rule", ri) in uids:
                continue
            r = json.loads(json.dumps(r))
            r["do"] = [s for i, s in enumerate(r["do"]) if ("act", ri, i) not in uids]
            if r["do"]:
                rules.append(r)
        out["rules"] = rules
    return out


def valid(g, space=None):
    """(plan, what else changed): the plan as fix() leaves it, only when fix() changes what it does
    (e.g. a wait on a building that is no longer built would hold its lane for the whole game).
    `what else changed`: the commands fix() took out or added, [] when it was not needed."""
    from . import mutate as M
    from .space import Space
    fixed = M.fix(G.copy(g), space or Space())
    a, b = G.commands(g), G.commands(fixed)
    if a == b:
        return g, []
    ca, cb = collections.Counter(a), collections.Counter(b)
    return fixed, ["- " + c for c in (ca - cb).elements()] + ["+ " + c for c in (cb - ca).elements()]


def removals(g, groups):
    """What to play: [(name, [uids])]. Every step, every rule, every action of a rule with more
    than one, and every arrival group of more than one part (as one removal)."""
    out = []
    for uid, _ in parts(g):
        if uid[0] == "act" and len(g["rules"][uid[1]]["do"]) < 2:
            continue
        out.append((uid, [uid]))
    for gid, uids in sorted(groups.items()):
        if len(uids) > 1:
            out.append((("group", gid), list(uids)))
    return out


def verdict(base, got):
    """needed / helps / no effect / hurts, from the score with the step taken out."""
    if (got["gold"], got["people"]) == (base["gold"], base["people"]):
        return "no effect"
    d = got["score"] - base["score"]
    if abs(d) < 0.005:
        return "no effect"
    if d > 0:
        return "hurts"
    return "needed" if -d >= max(1.0, 0.1 * base["score"]) else "helps"


def _worth(base, gold, people, extra):
    score = S.value(gold, people)
    got = {"gold": gold, "people": people, "score": score}
    return dict(got, d_gold=gold - base["gold"], d_people=people - base["people"], d_score=round(score - base["score"], 2),
                verdict=verdict(base, got), dead=(gold, people) == (base["gold"], base["people"]), also=extra)


# ---- the report -----------------------------------------------------------------------------

def where_of(uid, g):
    if uid[0] == "lane":
        return {"kind": "lane", "lane": uid[1], "pos": uid[2]}
    if uid[0] == "timed":
        return {"kind": "timed", "index": uid[1], "tick": g["timed"][uid[1]][0]}
    if uid[0] == "rule":
        return {"kind": "rule", "rule": uid[1]}
    return {"kind": "action", "rule": uid[1], "pos": uid[2]}


def text_of(uid, g):
    if uid[0] == "lane":
        return G.command(g["lanes"][uid[1]][uid[2]])
    if uid[0] == "timed":
        t, s = g["timed"][uid[1]]
        return f"at {int(t)} {G.command(s)}"
    if uid[0] == "rule":
        return G.rule_command(uid[1], g["rules"][uid[1]])
    return G.command(g["rules"][uid[1]]["do"][uid[2]])


def label(uid):
    return {"lane": lambda: f"lane {uid[1]} #{uid[2]}", "timed": lambda: f"timed #{uid[1]}",
            "rule": lambda: f"rule {uid[1]}", "act": lambda: f"rule {uid[1]} do #{uid[2]}",
            "group": lambda: f"all from game {uid[1]}"}[uid[0]]()


def report(run, chain):
    """The why file without measurements: the game, its line and every part of its plan."""
    e, g = chain[0], chain[0]["genome"]
    hist, counts = history(chain)
    lineage = []
    for k in range(len(chain) - 1, -1, -1):
        c = chain[k]
        n = counts[k]
        lineage.append({"id": c["id"], "parent": c.get("parent"), "back": k, "score": c["score"][0], "gold": c["score"][1],
                        "people": c["score"][2], "ops": c.get("ops") or [], "end": c.get("end", S_END),
                        "added": n[0] if n else None, "removed": n[1] if n else None, "changed": n[2] if n else None})
    steps, groups = [], collections.defaultdict(list)
    for n, (uid, _) in enumerate(parts(g)):
        k, sk = hist[uid]
        o = chain[k]
        before = chain[k + 1]["score"][0] if k + 1 < len(chain) else None
        st = dict(where_of(uid, g), n=n, text=text_of(uid, g), origin=o["id"], back=k, origin_ops=o.get("ops") or [],
                  before=before, after=o["score"][0], group=o["id"], worth=None)
        if uid[0] == "rule":
            st["settings_since"] = chain[sk]["id"]
        steps.append(st)
        groups[o["id"]].append(n)
    return {"format": FORMAT, "run": run, "made": time.strftime("%Y-%m-%d %H:%M:%S"),
            "game": {"id": e["id"], "score": e["score"][0], "gold": e["score"][1], "people": e["score"][2],
                     "end": e.get("end", S_END), "key": G.key(g), "size": G.size(g), "parent": e.get("parent")},
            "lineage": lineage, "steps": steps,
            "groups": [{"id": gid, "steps": ns, "back": steps[ns[0]]["back"], "worth": None} for gid, ns in sorted(groups.items())],
            "baseline": None, "progress": None}


S_END = 24_000


def uid_of(st):
    k = st["kind"]
    return {"lane": lambda: ("lane", st["lane"], st["pos"]), "timed": lambda: ("timed", st["index"]),
            "rule": lambda: ("rule", st["rule"]), "action": lambda: ("act", st["rule"], st["pos"])}[k]()


def path_of(run, game):
    return os.path.normpath(os.path.join(S.RUNS, run, "why", f"{game}.json"))


def save(rep):
    p = path_of(rep["run"], rep["game"]["id"])
    os.makedirs(os.path.dirname(p), exist_ok=True)
    tmp = p + ".tmp"
    with open(tmp, "w") as f:
        json.dump(rep, f, separators=(",", ":"))
    os.replace(tmp, p)      # (the console may be reading it: never half a file)
    return p


def keep_old_worth(rep):
    """A history-only run keeps the measurements of an earlier --worth run of the same plan."""
    try:
        old = json.load(open(path_of(rep["run"], rep["game"]["id"])))
    except (OSError, ValueError):
        return
    if old.get("game", {}).get("key") != rep["game"]["key"] or not old.get("baseline"):
        return
    rep["baseline"], rep["progress"] = old["baseline"], old.get("progress")
    for a, b in zip(rep["steps"], old.get("steps", [])):
        a["worth"] = b.get("worth")
    by = {gr["id"]: gr.get("worth") for gr in old.get("groups", [])}
    for gr in rep["groups"]:
        gr["worth"] = by.get(gr["id"])


# ---- measuring ------------------------------------------------------------------------------

def measure(rep, g, pool, end=None, log=print, space=None, on_change=None, old=None):
    """Play the plan unchanged (twice, to see that it repeats), then once with each removal; fills
    rep["baseline"], each step's and group's "worth" and rep["progress"] (on_change(rep) after
    every game)."""
    from concurrent.futures import FIRST_COMPLETED, wait
    logged = {"gold": rep["game"]["gold"], "people": rep["game"]["people"], "score": rep["game"]["score"]}
    plays = [f.result() for f in [pool.submit(g, end=end) for _ in range(2)]]
    got = [[r.gold, r.people] for r in plays]
    base = {"gold": plays[0].gold, "people": plays[0].people, "score": S.value(plays[0].gold, plays[0].people)}
    same = (base["gold"], base["people"]) == (logged["gold"], logged["people"])
    rep["baseline"] = dict(base, logged=logged, same_as_log=same, plays=got, repeats=got[0] == got[1])
    if not same:
        log(f"the plan played again does not give the logged result: {base['gold']:,} gold, {base['people']} people "
            f"(logged {logged['gold']:,}, {logged['people']}); the replayed result is the baseline")
    if got[0] != got[1]:
        log(f"two plays of the unchanged plan differ: {got[0]} and {got[1]}; small differences below may be noise")
    groups = {gr["id"]: [uid_of(rep["steps"][n]) for n in gr["steps"]] for gr in rep["groups"]}
    todo = removals(g, groups)
    rep["progress"] = {"done": 0, "total": len(todo), "started": time.strftime("%Y-%m-%d %H:%M:%S"), "finished": None}
    by_uid = {uid_of(st): st for st in rep["steps"]}
    by_group = {gr["id"]: gr for gr in rep["groups"]}
    # An earlier run on the same plan cut off part-way (`old`, its why file): what it measured is
    # kept when the plan plays the same as then, and only the rest is played.
    ob = (old or {}).get("baseline") or {}
    if old and old.get("game", {}).get("key") == rep["game"]["key"] and [ob.get("gold"), ob.get("people")] == [base["gold"], base["people"]]:
        kept = 0
        for a, b in zip(rep["steps"], old.get("steps", [])):
            if b.get("worth") and "error" not in b["worth"] and uid_of(a) == uid_of(b):
                a["worth"] = b["worth"]
        for gr in old.get("groups", []):
            if gr.get("worth") and "error" not in gr["worth"] and gr["id"] in by_group:
                by_group[gr["id"]]["worth"] = gr["worth"]
        left = []
        for name, uids in todo:
            if (by_group[name[1]] if name[0] == "group" else by_uid[name]).get("worth"):
                kept += 1
            else:
                left.append((name, uids))
        todo = left
        rep["progress"]["done"] = kept
        if kept:
            log(f"{kept} plays kept from the earlier, unfinished run (the plan plays the same as then); {len(todo)} to play")
    futs = {}
    for name, uids in todo:
        plan, extra = valid(without(g, uids), space)
        futs[pool.submit(plan, end=end)] = (name, extra)
    if on_change:
        on_change(rep)
    pending = set(futs)
    while pending:
        done, pending = wait(pending, return_when=FIRST_COMPLETED)
        for f in done:
            name, extra = futs[f]
            try:
                r = f.result()
                w = _worth(base, r.gold, r.people, extra)
            except Exception as err:        # (a game that could not be played: said, not hidden)
                w = {"error": str(err)[:200]}
            (by_group[name[1]] if name[0] == "group" else by_uid[name])["worth"] = w
            rep["progress"]["done"] += 1
            if "error" in w:
                log(f"  {label(name)}: could not be played: {w['error']}")
            if on_change:
                on_change(rep)
    # The unchanged plan once more at the end: the windows still play it as at the start (a
    # changed window, e.g. an agent reloaded mid-way, would make the figures above mixed).
    again = [[r.gold, r.people] for r in [f.result() for f in [pool.submit(g, end=end) for _ in range(2)]]]
    rep["baseline"]["end_plays"] = again
    rep["baseline"]["steady"] = all(x == got[0] for x in again)
    if not rep["baseline"]["steady"]:
        log(f"the unchanged plan played at the end gives {again}, at the start {got}: the windows changed during the measurement")
    rep["progress"]["finished"] = time.strftime("%Y-%m-%d %H:%M:%S")
    if on_change:
        on_change(rep)
    return rep


class _Pool:
    """evaluator.Pool, but a window that closes is not replaced (why only uses the windows it is given)."""

    def __new__(cls, pids):
        from .evaluator import Pool

        class Keep(Pool):
            def replace(self, w):
                with self.lock:
                    if w in self.windows:
                        self.windows.remove(w)
                print(f"  window {w.pid} is gone (not replaced)", flush=True)
        return Keep(pids)


# ---- text -----------------------------------------------------------------------------------

def _ops(ops, n=60):
    s = ", ".join(ops) or "-"
    return s if len(s) <= n else s[:n - 3] + "..."


def text(rep, out=None):
    p = lambda *a: print(*a, file=out or sys.stdout)
    gm, lin = rep["game"], rep["lineage"]
    p(f"{rep['run']} game {gm['id']}: score {gm['score']} ({gm['gold']:,} gold, {gm['people']} people); "
      f"{len(lin) - 1} generations back to game {lin[0]['id']}\n")
    p("the line of games that led to it (oldest first; +added -removed parts against the game before):")
    for c in lin:
        ch = "" if c["added"] is None else f"+{c['added']:<3} -{c['removed']:<3}"
        p(f"  game {c['id']:>6}  score {c['score']:>6}  {ch:<10} made by: {_ops(c['ops'], 80)}")
    b = rep.get("baseline")
    if b:
        rep_ok = "the same" if b["same_as_log"] else f"NOT the logged {b['logged']['gold']:,} gold / {b['logged']['people']} people"
        p(f"\nthe plan played again: {b['gold']:,} gold, {b['people']} people, score {b['score']} ({rep_ok}); "
          f"two plays {'agree' if b['repeats'] else 'differ: ' + str(b['plays'])}"
          + ("" if b.get("steady", True) else f"; at the end it gave {b['end_plays']}: the windows changed during the measurement"))
    p("\neach part of the plan, the game that first had it, and (when measured) the plan without it:")
    p(f"  {'where':<16} {'command':<52} {'since':>6} {'back':>4}  {'score then':<15} {'without it':<28} verdict")
    for st in rep["steps"]:
        loc = {"lane": f"lane {st.get('lane')} #{st.get('pos')}", "timed": f"tick {st.get('tick')}",
               "rule": f"rule {st.get('rule')}", "action": f"  rule {st.get('rule')} do #{st.get('pos')}"}[st["kind"]]
        then = "" if st["before"] is None else f"{st['before']} -> {st['after']}"
        w = st.get("worth")
        wtxt = vtxt = ""
        if w and "error" not in w:
            wtxt = f"{w['gold']:>6,} g {w['people']:>3} p {w['d_score']:+7.2f}"
            vtxt = w["verdict"] + (" (dead weight)" if w["dead"] else "") + (" (+fix)" if w["also"] else "")
        p(f"  {loc:<16} {st['text'][:52]:<52} {st['origin']:>6} {st['back']:>4}  {then:<15} {wtxt:<28} {vtxt}")
    if b:
        p("\narrival groups (all parts that first appeared in the same game), taken out together:")
        for gr in rep["groups"]:
            w = gr.get("worth")
            ws = "(one part: as above)" if len(gr["steps"]) < 2 else (
                f"{w['gold']:>6,} gold {w['people']:>3} people {w['d_score']:+7.2f}  {w['verdict']}" if w and "error" not in w else "-")
            p(f"  game {gr['id']:>6}  {len(gr['steps']):>3} parts  {ws}")
        sm = summary(rep)
        if sm:
            p("")
            for line in sm:
                p(line)


def summary(rep):
    """A few plain lines on the measurements."""
    steps = [s for s in rep["steps"] if s.get("worth") and "error" not in s["worth"]]
    if not steps:
        return []
    c = collections.Counter(s["worth"]["verdict"] for s in steps)
    dead = [s for s in steps if s["worth"]["dead"]]
    out = [f"{len(steps)} parts measured: " + ", ".join(f"{c[v]} {v}" for v in ("needed", "helps", "no effect", "hurts") if c[v])
           + f"; {len(dead)} change nothing at all (dead weight)"]
    top = sorted(steps, key=lambda s: s["worth"]["d_score"])[:5]
    out.append("most needed: " + "; ".join(f"{s['text'][:40]} ({s['worth']['d_score']:+.2f})" for s in top))
    worst = [s for s in sorted(steps, key=lambda s: -s["worth"]["d_score"]) if s["worth"]["d_score"] > 0][:5]
    if worst:
        out.append("better without: " + "; ".join(f"{s['text'][:40]} ({s['worth']['d_score']:+.2f})" for s in worst))
    return out


# ---- the command ----------------------------------------------------------------------------

def best_whole(log):
    whole = [e for e in log.values() if e.get("end", S_END) == S_END and e.get("score")]
    return max(whole, key=lambda e: tuple(e["score"]))


def near_all_of(run):
    """The --near-all radius a run was started with, from its log's first lines (search prints it)."""
    try:
        with open(os.path.join(S.RUNS, run + ".log")) as f:
            for _, line in zip(range(20), f):
                m = re.search(r"nearest allowed tile within (\d+)", line)
                if m:
                    return int(m.group(1))
    except OSError:
        pass
    return None


def settings(run, near_all=None, needs_market=False):
    """Set the switches that decide how a plan becomes game commands to the run's own (its
    settings.json, written by the search; else --near-all from the command line or the run's log,
    and --needs-market), or the baseline will not reproduce. The settings used."""
    path = os.path.join(S.RUNS, run, "settings.json")
    if os.path.exists(path):
        st = json.load(open(path))
    else:
        st = {"near_all": near_all or near_all_of(run), "needs_market": needs_market}
    S.apply_settings(st)
    return {k: v for k, v in st.items() if v}


def main(argv=None):
    ap = argparse.ArgumentParser(prog="python3 -m shctrain.why", description=__doc__.split("\n\n")[0])
    ap.add_argument("run")
    ap.add_argument("game", nargs="?", type=int, help="a game id (default: the run's best whole game)")
    ap.add_argument("--worth", action="store_true", help="play the plan with each step taken out (needs --pids)")
    ap.add_argument("--pids", type=int, nargs="+", help="game windows to play in")
    ap.add_argument("--near-all", type=int, metavar="R", help="the run's --near-all, for a run with no settings.json (else read from its log)")
    ap.add_argument("--needs-market", action="store_true", help="the run's --needs-market, for a run with no settings.json")
    a = ap.parse_args(argv)
    if a.worth and not a.pids:
        ap.error("--worth needs --pids")
    from .space import Space
    used = settings(a.run, a.near_all, a.needs_market)
    print("settings:", used or "none (the defaults)", flush=True)
    log = {e["id"]: e for e in S.log_lines(os.path.join(S.RUNS, a.run, "games.jsonl"))}
    if a.game is not None and a.game not in log:
        sys.exit(f"no game {a.game} in run {a.run}")
    e = log[a.game] if a.game is not None else best_whole(log)
    chain = chain_of(log, e["id"])
    rep = report(a.run, chain)
    rep["settings"] = used
    if not a.worth:
        keep_old_worth(rep)
        text(rep)
        print(f"\nwritten: {save(rep)}")
        return rep
    from .evaluator import set_role
    from shcbot import man
    try:
        old = json.loads((man.QUEUE / "roles.json").read_text())
    except (OSError, ValueError):
        old = {}
    set_role(a.pids, f"research why {a.run} {e['id']}")
    pool = _Pool(a.pids)
    print(f"{a.run} game {e['id']}: playing it unchanged twice, then {len(removals(e['genome'], {gr['id']: [uid_of(rep['steps'][n]) for n in gr['steps']] for gr in rep['groups']}))} "
          f"plans with a part taken out, on windows {a.pids}", flush=True)
    last = [0.0]

    def on_change(rp):
        if time.time() - last[0] > 2 or rp["progress"]["finished"]:
            last[0] = time.time()
            save(rp)
            pr = rp["progress"]
            print(f"  {pr['done']}/{pr['total']} played", flush=True)
    try:
        before = json.load(open(path_of(a.run, e["id"])))
    except (OSError, ValueError):
        before = None
    try:
        measure(rep, e["genome"], pool, end=e.get("end"), log=lambda m: print(m, flush=True), space=Space(), on_change=on_change, old=before)
    finally:
        for pid in a.pids:
            set_role([pid], old.get(str(pid)))
        pool.close()
    text(rep)
    print(f"\nwritten: {save(rep)}")
    return rep


if __name__ == "__main__":
    main()
