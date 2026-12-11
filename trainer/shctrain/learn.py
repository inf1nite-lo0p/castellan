"""The learning side of a bot that looks at the town and picks its next action (run econ5 on).

The game-side agent plays whole games with a small network and records, for every decision, what
it saw (obs), what was possible (mask), what it chose and how likely that was. This module turns
those records into a better network:

  rewards()   the score rule paid out through the game: each decision gets the change in
              value(gold, people) up to the next one; a game's rewards add up to its end score
              minus its start (no other goal is added)
  advantages  how much better a decision turned out than the value network expected (GAE)
  clone()     imitation: make the network likely to choose what a recorded game chose
  improve()   PPO: make decisions that turned out better than expected more likely, in small steps

The policy is obs -> hidden (tanh) -> hidden (tanh) -> one number per action; actions that are not
possible are left out before choosing. The value network is separate and stays on this side.
Needs torch (the .venv-learn environment); the rest of the trainer does not.
"""
import math

import torch
from torch import nn

HUMAN_GOLD, HUMAN_PEOPLE = 13017, 300
SCALE = 10.0            # rewards are score points / SCALE


def value(gold, people):
    """The score rule (search.value), for tensors or numbers: 100 = the human's game."""
    g = torch.as_tensor(gold, dtype=torch.float32).clamp(min=0) / HUMAN_GOLD
    p = torch.as_tensor(people, dtype=torch.float32).clamp(max=HUMAN_PEOPLE) / HUMAN_PEOPLE
    return 100.0 * torch.sqrt(g * p)


def rewards(gold, people, end_gold, end_people):
    """One reward per decision of one game: the score's change until the next decision; the last
    decision's runs to the end of the game. Their sum is end score - score at the first decision."""
    v = torch.cat([value(gold, people), value([end_gold], [end_people])])
    return (v[1:] - v[:-1]) / SCALE


def rewards_of(scores):
    """The same from a game's own scores: one per decision and the end's last ([T + 1] values)."""
    v = torch.as_tensor(scores, dtype=torch.float32)
    return (v[1:] - v[:-1]) / SCALE


def advantages(rew, val, gamma=1.0, lam=0.95):
    """GAE over one whole game (it always ends: nothing is expected after the last decision).
    Returns (advantage, return) per decision."""
    adv, last = torch.zeros_like(rew), 0.0
    for t in range(len(rew) - 1, -1, -1):
        nxt = val[t + 1] if t + 1 < len(rew) else 0.0
        last = rew[t] + gamma * nxt - val[t] + gamma * lam * last
        adv[t] = last
    return adv, adv + val


def groups(actions):
    """The tree over the action list (the spec's names): each action's kind (nothing, build, tax,
    rations, market buy, market sell, sleep) and its middle group (a build's type, a good bought,
    a good sold, a building kind put to sleep; none for nothing, tax and rations).
    -> (kind of each action, middle group of each action (the count of groups: none), kinds, groups)"""
    kinds, mids, kind_of, mid_of = [], [], [], []
    for a in actions:
        p = a.split()
        market = p[0] == "market"
        k = " ".join(p[:2]) if market else p[0]
        m = None if k in ("nothing", "tax", "rations", "gap", "side", "reach") else f"{k} {p[2] if market else p[1]}"
        if k not in kinds:
            kinds.append(k)
        if m is not None and m not in mids:
            mids.append(m)
        kind_of.append(kinds.index(k))
        mid_of.append(mids.index(m) if m is not None else -1)
    return kind_of, [len(mids) if m < 0 else m for m in mid_of], kinds, mids


class Scaled(nn.Module):
    """A network that reads its inputs levelled: each less its usual value (mu), over its usual
    spread (sd). Both start as "no change" (0 and 1). They are part of the network: fit() sets
    them without changing what the network answers, and for the agent's file they fold into the
    first layer (first), so the agent reads the plain inputs as before."""
    def scaling(self, obs):
        self.register_buffer("mu", torch.zeros(obs))
        self.register_buffer("sd", torch.ones(obs))
        self.register_buffer("fitted", torch.zeros(()))

    def level(self, obs):
        return (obs - self.mu) / self.sd

    def load_state_dict(self, st, strict=True, **kw):      # (a network saved before there was scaling)
        st = dict(st)
        for k in ("mu", "sd", "fitted"):
            st.setdefault(k, getattr(self, k))
        return super().load_state_dict(st, strict, **kw)

    def first(self):
        """The first layer for plain inputs: (weight, bias)."""
        w, b = self.body[0].weight.detach().cpu(), self.body[0].bias.detach().cpu()
        n = len(self.mu)
        mu, sd = self.mu.cpu(), self.sd.cpu()
        w2 = w.clone()
        w2[:, :n] = w[:, :n] / sd
        return w2, b - w2[:, :n] @ mu

    def fit(self, obs, keep=0.8, floor=0.05):
        """Take the usual value and spread from these inputs [n, D] (after the first time: mostly
        the old ones, `keep`), and change the first layer so that the network answers exactly as
        before. floor: the least spread (an input that never moves is not blown up)."""
        with torch.no_grad():
            obs = torch.as_tensor(obs, dtype=torch.float32, device=self.mu.device)
            mu, var = obs.mean(0), obs.var(0, unbiased=False)
            if self.fitted > 0:
                # (An input still at "no change", 0 and 1, was added since (rl.Run.widen): it takes
                # its own figures at once. A fitted input is there only if its figures came out
                # exactly 0 and 1; it then takes this round's in full, which changes no answer either.)
                new = (self.mu == 0) & (self.sd == 1)
                mu = torch.where(new, mu, keep * self.mu + (1 - keep) * mu)
                var = torch.where(new, var, keep * self.sd ** 2 + (1 - keep) * var)
            sd = var.sqrt().clamp_min(floor)
            n, w, b = len(self.mu), self.body[0].weight, self.body[0].bias
            b += (w[:, :n] / self.sd) @ (mu - self.mu)
            w[:, :n] *= sd / self.sd
            self.mu.copy_(mu)
            self.sd.copy_(sd)
            self.fitted.fill_(1)


class Policy(Scaled):
    def __init__(self, obs, actions, hidden=256, quiet=None, usual=190, tree=None, beta=1.0):
        """quiet: the chance a new network gives "nothing" (action 0) at a decision with `usual`
        possible actions; None: the same as any other action. It says how OFTEN he acts at
        first, not what he does: with 239 decisions a game and every one an action, no single
        action's effect can be told from the other 238's, and nothing is learned."""
        super().__init__()
        self.body = nn.Sequential(nn.Linear(obs, hidden), nn.Tanh(), nn.Linear(hidden, hidden), nn.Tanh(), nn.Linear(hidden, actions))
        nn.init.zeros_(self.body[-1].bias)
        with torch.no_grad():
            self.body[-1].weight.mul_(0.01)      # (start close to "every possible action is as likely")
            if quiet:
                self.body[-1].bias[0] = math.log(quiet / (1 - quiet) * (usual - 1))
        # tree (groups(actions)): an action's logit is its own plus its kind's plus its middle
        # group's, each read from the same body. What is learned about one buy then holds for
        # every buy. The groups start with no say (0), so the choice is at first exactly the one
        # without them; and since the last layer is a sum of straight lines, the three fold into
        # one for the agent's file (layers), which needs no change.
        # beta (the count weight, with a tree; tree.py): how much the number of moves under a
        # group counts for the group: 1 as without a tree, 0 every kind of move (and under it
        # every type or good) alike however many moves it has. Other than 1 the choice is made
        # down the tree (dist), and the agent's file is a tree file (tree_layers).
        self.beta = float(beta) if tree else 1.0
        self.kind = self.mid = None
        if tree:
            kind_of, mid_of, kinds, mids = tree
            self.kind, self.mid = nn.Linear(hidden, len(kinds)), nn.Linear(hidden, len(mids))
            for m in (self.kind, self.mid):
                nn.init.zeros_(m.weight)
                nn.init.zeros_(m.bias)
            self.register_buffer("kind_of", torch.as_tensor(kind_of), persistent=False)
            self.register_buffer("mid_of", torch.as_tensor(mid_of), persistent=False)
            if self.beta != 1.0 and quiet:
                # "Nothing" is one kind among the others, and its own move's number no longer
                # sets how often it is chosen: its kind's does. A kind of n moves counts n^beta,
                # with `usual` moves possible spread over the kinds as in the whole list.
                with torch.no_grad():
                    self.body[-1].bias[0] = 0.0
                    sizes = torch.bincount(torch.as_tensor(kind_of)).float()
                    share = sizes / sizes.sum() * usual
                    rest = sum(float(max(share[k], 1.0)) ** self.beta for k in range(len(kinds)) if k != kind_of[0])
                    self.kind.bias[kind_of[0]] = math.log(quiet / (1 - quiet) * rest)
        self.scaling(obs)

    def moods(self):
        """How many groups a game's mood has a number for (the kinds, then the middle groups)."""
        return 0 if self.kind is None else self.kind.out_features + self.mid.out_features

    def parts(self, obs, mood=None):
        """(each move's own number, each kind's, each middle group's): the last two None without a tree."""
        h = self.body[:-1](self.level(obs))
        l = self.body[-1](h)
        if self.kind is None:
            return l, None, None
        k, m = self.kind(h), self.mid(h)
        if mood is not None:
            k, m = k + mood[..., :k.shape[-1]], m + mood[..., k.shape[-1]:]
        return l, k, m

    def logits(self, obs, mood=None):
        """mood [.., moods()]: a game's lean for or against each group, added to the group's say
        (the same all game: he is keener on some kinds of move in that game). (With a count weight
        other than 1 these are not the choice: dist is.)"""
        l, k, m = self.parts(obs, mood)
        if k is not None:
            mid = torch.cat([m, l.new_zeros(l.shape[:-1] + (1,))], -1)       # (the last: "no middle group")
            l = l + k[..., self.kind_of] + mid[..., self.mid_of]
        return l

    def dist(self, obs, mask, mood=None):
        """The choice among the possible actions (mask: 1 possible)."""
        if self.kind is None or self.beta == 1.0:
            return torch.distributions.Categorical(logits=self.logits(obs, mood).masked_fill(mask < 0.5, -1e9))
        from . import tree as T
        l, k, m = self.parts(obs, mood)
        one = l.dim() == 1
        if one:
            l, k, m, mask = l[None], k[None], m[None], mask[None]
        logp = T.joint_t(l, k, m, mask, self.kind_of, self.mid_of, self.beta)
        return torch.distributions.Categorical(logits=logp[0] if one else logp)

    def tree_layers(self, mood=None):
        """For the agent's tree file (policy_io.write_tree_weights): the three layers with each
        move's own numbers last, and the groups' layer (kinds, then middle groups; a game's mood
        in its bias)."""
        out = [(m.weight.detach().cpu(), m.bias.detach().cpu()) for m in self.body if isinstance(m, nn.Linear)]
        out[0] = self.first()
        wg = torch.cat([self.kind.weight, self.mid.weight]).detach().cpu()
        bg = torch.cat([self.kind.bias, self.mid.bias]).detach().cpu()
        if mood is not None:
            bg = bg + torch.as_tensor(mood, dtype=torch.float32)
        return out, (wg, bg)

    def layers(self, mood=None):
        """[(weight rows x cols, bias)] in order, for the agent's file (policy_io): with a tree,
        the last is the three folded into one (and a game's mood [moods()] into its bias)."""
        out = [(m.weight.detach().cpu(), m.bias.detach().cpu()) for m in self.body if isinstance(m, nn.Linear)]
        out[0] = self.first()
        if self.kind is not None:
            w, b = out[-1]
            kw, kb, mw, mb = (x.detach().cpu() for x in (self.kind.weight, self.kind.bias, self.mid.weight, self.mid.bias))
            if mood is not None:
                mood = torch.as_tensor(mood, dtype=torch.float32)
                kb, mb = kb + mood[:len(kb)], mb + mood[len(kb):]
            mw, mb = torch.cat([mw, torch.zeros(1, mw.shape[1])]), torch.cat([mb, torch.zeros(1)])
            k, m = self.kind_of.cpu(), self.mid_of.cpu()
            out[-1] = (w + kw[k] + mw[m], b + kb[k] + mb[m])
        return out


class Critic(Scaled):
    def __init__(self, obs, hidden=256, extra=0):
        """extra: more inputs after the town's (a game's mood; nothing given: zeros)."""
        super().__init__()
        self.extra = extra
        self.body = nn.Sequential(nn.Linear(obs + extra, hidden), nn.Tanh(), nn.Linear(hidden, hidden), nn.Tanh(), nn.Linear(hidden, 1))
        self.scaling(obs)

    def forward(self, obs, mood=None):
        obs = self.level(obs)
        if self.extra:
            obs = torch.cat([obs, mood if mood is not None else obs.new_zeros(obs.shape[:-1] + (self.extra,))], -1)
        return self.body(obs).squeeze(-1)


class Curiosity(nn.Module):
    """A small extra reward for reaching a town he has rarely seen (random network distillation,
    Burda et al. 2018). A fixed random network turns what is seen into a few numbers; a second
    network learns to predict those numbers for the towns he has been in. Where it predicts
    badly he has seldom been: that error is the bonus. It says nothing about what is good, only
    what is new, and it fades for a kind of town as he keeps visiting it. It is added to the
    reward for learning only: a game's score is never changed by it."""

    def __init__(self, obs, hidden=128, out=32, lr=1e-4):
        super().__init__()
        net = lambda: nn.Sequential(nn.Linear(obs, hidden), nn.ReLU(), nn.Linear(hidden, hidden), nn.ReLU(), nn.Linear(hidden, out))
        self.target, self.guess = net(), net()
        for q in self.target.parameters():
            q.requires_grad_(False)
        self.opt = torch.optim.Adam(self.guess.parameters(), lr)
        self.register_buffer("mean", torch.zeros(obs))          # what is seen, levelled (running)
        self.register_buffer("var", torch.ones(obs))
        self.register_buffer("scale", torch.ones(()))           # the usual size of the error (running)
        self.register_buffer("seen", torch.zeros(()))

    def _level(self, obs):
        return ((obs - self.mean) / (self.var.sqrt() + 1e-4)).clamp(-5, 5)

    def error(self, obs):
        x = self._level(obs)
        return ((self.guess(x) - self.target(x)) ** 2).mean(-1)

    def bonus(self, obs):
        """One number per decision: about 1 for an ordinary town, more for a rare one."""
        with torch.no_grad():
            return self.error(obs) / (self.scale + 1e-8)

    def learn(self, obs, epochs=1, size=4096, share=0.25):
        """After a batch was used: these towns have now been seen. (Only a share of them is
        learned from each time, so that a new kind of town stays interesting for a few rounds.)"""
        with torch.no_grad():
            n, m = len(obs), 0.99 if self.seen > 0 else 0.0
            self.mean.mul_(m).add_((1 - m) * obs.mean(0))
            self.var.mul_(m).add_((1 - m) * obs.var(0).clamp(min=1e-6))
        for _ in range(epochs):
            for idx in torch.randperm(n, device=obs.device).split(size):
                idx = idx[: max(1, int(len(idx) * share))]
                loss = self.error(obs[idx]).mean()
                self.opt.zero_grad()
                loss.backward()
                self.opt.step()
        with torch.no_grad():
            e = self.error(obs).mean()
            self.scale.copy_(e if self.seen == 0 else 0.95 * self.scale + 0.05 * e)
            self.seen += 1


def batch(games, critic, device="cpu", curiosity=None, weight=0.0, lam=0.95):
    """Decisions of many games as one set of tensors. games: [{obs [T, D], mask [T, N], action [T],
    logp [T], gold [T], people [T], end: (gold, people)}] (arrays or tensors); or, in place of
    gold, people and end, scores [T + 1]. A game may have a mood [G] (Policy.logits): the set then
    has "mood" [n, G] (zeros for a game without).
    curiosity, weight: each decision's reward also gets weight x the bonus of the town it led to
    (the next decision's; the last decision gets none).
    A game cut short on purpose (rl.py, "cut") ends its scores with score at the cut + the forecast
    of what was still to come, and says tail: the curiosity reward still to come (weight included),
    added to its last decision's reward when curiosity is counted. Its returns are then those of
    the full game, with the forecast and the tail standing in for the part not played.
    A game may say learn_from (a branch game, rl.py: one decision was forced): its decisions
    before that one are not learned from. The set then has "use" [n] (1 learned from, 0 not), which
    improve() and explained() read; without any such game it has no "use" and nothing changes.
    A game may have drops (rl.game: draws that were dropped before a decision's last draw, each
    {at, mask, action, logp}). Each is one more row: its decision's town, mood, advantage and
    return, with its own mask, action and log-probability. A decision's draws are then learned
    from as the path they were (the sum of the rows' log-probabilities is the path's)."""
    f = lambda a: torch.as_tensor(a, dtype=torch.float32)
    out = {k: [] for k in ("obs", "mask", "action", "logp", "adv", "ret")}
    width = max([len(g["mood"]) for g in games if g.get("mood") is not None], default=0)
    if width:
        out["mood"] = []
    if any(g.get("learn_from") is not None for g in games):
        out["use"] = []
    for g in games:
        obs = f(g["obs"])
        mood = None
        if width:
            mood = (f(g["mood"]) if g.get("mood") is not None else torch.zeros(width)).expand(len(obs), width)
            out["mood"].append(mood)
        with torch.no_grad():
            val = critic(obs.to(device), mood.to(device) if width and getattr(critic, "extra", 0) else None).cpu()
        # (A game that brings its own scores, one per decision and the end's, is rewarded by
        # those: another goal than gold and people.)
        rew = rewards_of(g["scores"]) if "scores" in g else rewards(g["gold"], g["people"], *g["end"])
        if curiosity is not None and weight and len(obs) > 1:
            rew[:-1] += weight * curiosity.bonus(obs[1:].to(device)).cpu()
            # (A game cut short on purpose: the curiosity it would still have met, already times
            # the weight, goes on its last decision. Its score to come is in its last score.)
            if g.get("tail") is not None:
                rew[-1] += float(g["tail"])
        # (The advantages are those of the whole game, the forced decision and the ones before it
        # included: each looks only forward, so those after it are their ordinary values.)
        adv, ret = advantages(rew, val, lam=lam)
        if "use" in out:
            use = torch.ones(len(obs))
            use[:g.get("learn_from") or 0] = 0.0
            out["use"].append(use)
        for k, v in (("obs", obs), ("mask", f(g["mask"])), ("action", torch.as_tensor(g["action"], dtype=torch.long)),
                     ("logp", f(g["logp"])), ("adv", adv), ("ret", ret)):
            out[k].append(v)
        d = g.get("drops")
        if d is not None and len(d["at"]):
            at = torch.as_tensor(d["at"], dtype=torch.long)
            for k, v in (("obs", obs[at]), ("mask", f(d["mask"])), ("action", torch.as_tensor(d["action"], dtype=torch.long)),
                         ("logp", f(d["logp"])), ("adv", adv[at]), ("ret", ret[at])):
                out[k].append(v)
            if width:
                out["mood"].append(mood[at])
            if "use" in out:
                out["use"].append(out["use"][-1][at])
    return {k: torch.cat(v).to(device) for k, v in out.items()}


def clone(policy, opt, obs, mask, action, epochs=1, size=2048):
    """Imitation: one or more passes making the recorded choices more likely. Returns the mean
    loss of the last pass and the share of decisions where the network's first choice is the
    recorded one."""
    n, loss_sum, hit = len(obs), 0.0, 0
    for _ in range(epochs):
        loss_sum, hit = 0.0, 0
        for idx in torch.randperm(n, device=obs.device).split(size):
            d = policy.dist(obs[idx], mask[idx])
            loss = -d.log_prob(action[idx]).mean()
            opt.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(policy.parameters(), 1.0)
            opt.step()
            loss_sum += loss.item() * len(idx)
            hit += (d.logits.argmax(-1) == action[idx]).sum().item()
    return loss_sum / n, hit / n


def clone_any(policy, opt, obs, mask, ok, size=2048):
    """One pass of imitation where several actions may count as the recorded choice (ok [n, N],
    1 for each): the chance of choosing any of them is raised. Returns the mean loss and the
    share of decisions where the network's first choice is one of them."""
    n, loss_sum, hit = len(obs), 0.0, 0.0
    for idx in torch.randperm(n, device=obs.device).split(size):
        d = policy.dist(obs[idx], mask[idx])
        logp = torch.log_softmax(d.logits, -1)
        loss = -torch.logsumexp(logp.masked_fill(ok[idx] < 0.5, -1e9), -1).mean()
        opt.zero_grad()
        loss.backward()
        nn.utils.clip_grad_norm_(policy.parameters(), 1.0)
        opt.step()
        loss_sum += loss.item() * len(idx)
        hit += ok[idx].gather(1, d.logits.argmax(-1, keepdim=True)).sum().item()
    return loss_sum / n, hit / n


HALVINGS = 4            # how often a round may halve its pace after a step that went past the limit


PIECE, KL_ROWS = 8192, 16384


def improve(policy, critic, opt, b, epochs=10, size=512, clip=0.2, entropy=0.01, target_kl=0.03, vopt=None, elite=None, elite_weight=0.0):
    """PPO on one batch of fresh games: many small steps over it (epochs passes in pieces of
    `size` decisions). The distance from the policy that played (measured over the whole
    batch) is checked after every step: the step that takes it past target_kl is undone, so a
    round never ends further away than target_kl. An undone step is tried again at half the
    pace (up to HALVINGS times in a round: a step too long for the limit must not end the
    round's learning at its first step); after that the policy stops learning there.
    vopt: the value network's own optimiser. With it the value network learns apart from the
    policy (opt then holds the policy alone): it is not undone with the policy's step and goes
    on for all the passes after the policy has stopped. Without it one optimiser holds both
    and both stop together. Returns what happened, for the log.
    elite, elite_weight: his own best recent games ({"obs", "mask", "action", "w"}: plain games,
    w each decision's weight). Every policy step also makes their choices more likely, by
    elite_weight x w (self-imitation; the same distance limit holds the whole step).
    A set with "use" (batch: branch games) is learned from only where use is 1: the decisions
    before a forced one, and the forced one, are left out of everything here (the policy's and
    the value network's steps, the advantages' scale, the distance measure)."""
    import copy
    if "use" in b:
        keep = b["use"] > 0.5
        b = {k: v[keep] for k, v in b.items() if k != "use"}
    n = len(b["obs"])
    adv = (b["adv"] - b["adv"].mean()) / (b["adv"].std() + 1e-8)
    info, steps, moved, over, halved = {}, 0, 0.0, False, 0
    pace = [g["lr"] for g in opt.param_groups]
    nets = (policy, opt) if vopt else (policy, critic, opt)
    mood = b.get("mood")
    at = lambda idx: None if mood is None else mood[idx]
    seen = lambda idx: at(idx) if getattr(critic, "extra", 0) else None      # (the value network's view of the mood)
    everything = slice(None)

    # Both ways round, over every action and not only the one he chose: the old policy's
    # surprise at the new one (which catches an action he made less likely) and the new one's
    # at the old (which catches a rare action, never chosen in these games, becoming likely:
    # a chance that goes from 0.001% to 0.4% is nothing by the first measure and a great deal
    # by the second). The larger of the two is the distance.
    # Measured over the round's decisions a piece at a time (PIECE rows: the whole round at once
    # does not fit a graphics card's memory once a round has 100,000 decisions of 1,000 moves),
    # and over at most KL_ROWS of them, drawn once (the measure is a mean: 16,384 decisions give it closely).
    if n > KL_ROWS:
        ref = torch.randperm(n, generator=torch.Generator().manual_seed(n))[:KL_ROWS].sort().values.to(b["obs"].device)
    else:
        ref = torch.arange(n, device=b["obs"].device)
    # (Each piece's rows are taken out once: the measure is made after every step.)
    pieces = [(b["obs"][idx], b["mask"][idx], at(idx), b["mask"][idx] < 0.5) for idx in ref.split(PIECE)]

    def logs(piece):
        return torch.log_softmax(policy.dist(piece[0], piece[1], piece[2]).logits, -1)

    with torch.no_grad():
        old = [logs(piece) for piece in pieces]
        old_p = [o.exp() for o in old]

    def kl():
        fwd = rev = 0.0
        with torch.no_grad():
            for piece, o, op in zip(pieces, old, old_p):
                new = logs(piece)
                diff = (o - new).masked_fill(piece[3], 0.0)
                fwd = fwd + (op * diff).sum()
                rev = rev + (new.exp() * -diff).sum()
        return max(float(fwd), float(rev)) / len(ref)

    def value_step(idx):
        vloss = ((critic(b["obs"][idx], seen(idx)) - b["ret"][idx]) ** 2).mean()
        vopt.zero_grad()
        vloss.backward()
        nn.utils.clip_grad_norm_(critic.parameters(), 0.5)
        vopt.step()
        return vloss.item()

    passes = 0
    for epoch in range(epochs):
        for i, idx in enumerate(torch.randperm(n, device=b["obs"].device).split(size)):
            if vopt:
                info["value_loss"] = value_step(idx)
            if over:
                continue
            d = policy.dist(b["obs"][idx], b["mask"][idx], at(idx))
            logp = d.log_prob(b["action"][idx])
            ratio = torch.exp(logp - b["logp"][idx])
            gain = torch.min(ratio * adv[idx], ratio.clamp(1 - clip, 1 + clip) * adv[idx]).mean()
            ent = d.entropy().mean()
            loss = -gain - entropy * ent
            if elite is not None and elite_weight:
                j = torch.randint(len(elite["obs"]), (len(idx),), device=elite["obs"].device)
                own = (elite["w"][j] * policy.dist(elite["obs"][j], elite["mask"][j]).log_prob(elite["action"][j])).mean()
                loss = loss - elite_weight * own
                info["elite_logp"] = own.item()
            if not vopt:
                vloss = ((critic(b["obs"][idx], seen(idx)) - b["ret"][idx]) ** 2).mean()
                loss = loss + 0.5 * vloss
            before = [copy.deepcopy(x.state_dict()) for x in nets]
            opt.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(list(policy.parameters()) + ([] if vopt else list(critic.parameters())), 0.5)
            opt.step()
            now = kl()
            if now > target_kl:
                for x, st in zip(nets, before):
                    x.load_state_dict(st)
                if halved < HALVINGS:
                    halved += 1
                    for g, lr in zip(opt.param_groups, pace):
                        g["lr"] = lr * 0.5 ** halved
                    continue
                over = True
                if not vopt:
                    break
                continue
            moved = now
            steps += 1
            info.update(gain=gain.item(), entropy=ent.item())
            if not vopt:
                info["value_loss"] = vloss.item()
        if not over:
            passes = epoch + 1
        if over and not vopt:
            break
    with torch.no_grad():       # how many decisions ended outside the clip, and the last step's gradient size
        r = torch.cat([torch.exp(policy.dist(b["obs"][idx], b["mask"][idx], at(idx)).log_prob(b["action"][idx]) - b["logp"][idx])
                       for idx in torch.arange(n, device=b["obs"].device).split(PIECE)])
        info["clipped"] = ((r - 1).abs() > clip).float().mean().item()
    info["grad"] = float(sum((p.grad ** 2).sum() for p in policy.parameters() if p.grad is not None) ** 0.5)
    for g, lr in zip(opt.param_groups, pace):       # (the pace is the round's own again)
        g["lr"] = lr
    info.update(kl=moved, epochs=passes or epoch + 1, steps=steps, halved=halved)
    return info


def explained(b, critic):
    """How much of the spread of the games' returns the value network explains (1: all, 0: none)."""
    if "use" in b:      # (as improve: only the decisions learned from)
        keep = b["use"] > 0.5
        b = {k: v[keep] for k, v in b.items() if k != "use"}
    with torch.no_grad():
        v = critic(b["obs"], b.get("mood") if getattr(critic, "extra", 0) else None)
    var = b["ret"].var()
    return float("nan") if var == 0 else 1 - ((b["ret"] - v).var() / var).item()
