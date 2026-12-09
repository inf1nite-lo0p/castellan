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


def advantages(rew, val, gamma=1.0, lam=0.95):
    """GAE over one whole game (it always ends: nothing is expected after the last decision).
    Returns (advantage, return) per decision."""
    adv, last = torch.zeros_like(rew), 0.0
    for t in range(len(rew) - 1, -1, -1):
        nxt = val[t + 1] if t + 1 < len(rew) else 0.0
        last = rew[t] + gamma * nxt - val[t] + gamma * lam * last
        adv[t] = last
    return adv, adv + val


class Policy(nn.Module):
    def __init__(self, obs, actions, hidden=256):
        super().__init__()
        self.body = nn.Sequential(nn.Linear(obs, hidden), nn.Tanh(), nn.Linear(hidden, hidden), nn.Tanh(), nn.Linear(hidden, actions))
        nn.init.zeros_(self.body[-1].bias)
        with torch.no_grad():
            self.body[-1].weight.mul_(0.01)      # (start close to "every possible action is as likely")

    def dist(self, obs, mask):
        """The choice among the possible actions (mask: 1 possible)."""
        logits = self.body(obs).masked_fill(mask < 0.5, -1e9)
        return torch.distributions.Categorical(logits=logits)

    def layers(self):
        """[(weight rows x cols, bias)] in order, for the agent's file (policy_io)."""
        return [(m.weight.detach().cpu(), m.bias.detach().cpu()) for m in self.body if isinstance(m, nn.Linear)]


class Critic(nn.Module):
    def __init__(self, obs, hidden=256):
        super().__init__()
        self.body = nn.Sequential(nn.Linear(obs, hidden), nn.Tanh(), nn.Linear(hidden, hidden), nn.Tanh(), nn.Linear(hidden, 1))

    def forward(self, obs):
        return self.body(obs).squeeze(-1)


def batch(games, critic, device="cpu"):
    """Decisions of many games as one set of tensors. games: [{obs [T, D], mask [T, N], action [T],
    logp [T], gold [T], people [T], end: (gold, people)}] (arrays or tensors)."""
    f = lambda a: torch.as_tensor(a, dtype=torch.float32)
    out = {k: [] for k in ("obs", "mask", "action", "logp", "adv", "ret")}
    for g in games:
        obs = f(g["obs"])
        with torch.no_grad():
            val = critic(obs.to(device)).cpu()
        adv, ret = advantages(rewards(g["gold"], g["people"], *g["end"]), val)
        for k, v in (("obs", obs), ("mask", f(g["mask"])), ("action", torch.as_tensor(g["action"], dtype=torch.long)),
                     ("logp", f(g["logp"])), ("adv", adv), ("ret", ret)):
            out[k].append(v)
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


def improve(policy, critic, opt, b, epochs=4, size=4096, clip=0.2, entropy=0.01, target_kl=0.03):
    """PPO on one batch of fresh games. Stops early when the policy has moved further from the
    one that played than target_kl. Returns what happened, for the log."""
    n = len(b["obs"])
    adv = (b["adv"] - b["adv"].mean()) / (b["adv"].std() + 1e-8)
    info = {}
    for epoch in range(epochs):
        kls = []
        for idx in torch.randperm(n, device=b["obs"].device).split(size):
            d = policy.dist(b["obs"][idx], b["mask"][idx])
            logp = d.log_prob(b["action"][idx])
            ratio = torch.exp(logp - b["logp"][idx])
            gain = torch.min(ratio * adv[idx], ratio.clamp(1 - clip, 1 + clip) * adv[idx]).mean()
            ent = d.entropy().mean()
            vloss = ((critic(b["obs"][idx]) - b["ret"][idx]) ** 2).mean()
            loss = -gain - entropy * ent + 0.5 * vloss
            opt.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(list(policy.parameters()) + list(critic.parameters()), 0.5)
            opt.step()
            kls.append((b["logp"][idx] - logp).mean().item())
            info = {"gain": gain.item(), "entropy": ent.item(), "value_loss": vloss.item()}
        info["kl"], info["epochs"] = sum(kls) / len(kls), epoch + 1
        if info["kl"] > target_kl:
            break
    return info


def explained(b, critic):
    """How much of the spread of the games' returns the value network explains (1: all, 0: none)."""
    with torch.no_grad():
        v = critic(b["obs"])
    var = b["ret"].var()
    return float("nan") if var == 0 else 1 - ((b["ret"] - v).var() / var).item()
