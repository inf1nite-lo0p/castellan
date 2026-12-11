"""A score-only forecaster: from what he is shown at one tick of a game, how much score is still to
come by the end. Fitted offline on real endings (never on its own guesses), then frozen.

It is used for games that are cut short on purpose (rl.py, setting "cut"): a cut game's last
reward is this forecast in place of the rest of the game. It is also a measuring instrument: for
full games the forecast is logged beside the real ending (forecasts.jsonl), so that a forecaster
going stale, or a player learning to please it, shows.

It is not the value network: that one also expects curiosity bonuses and is trained on its own
estimates; this one sees only final score - score at the tick."""
import numpy as np
import torch
import torch.nn as nn


def _net(d):
    return nn.Sequential(nn.Linear(d, 256), nn.Tanh(), nn.Dropout(0.2), nn.Linear(256, 64), nn.Tanh(), nn.Linear(64, 1))


class Forecast:
    def __init__(self, tick, mu, sd, base, states, spec_hash=None, extra=0):
        self.extra = int(extra)       # how many of its inputs are the mood's (the last ones)
        self.tick, self.mu, self.sd, self.base, self.hash = int(tick), np.asarray(mu, np.float32), np.asarray(sd, np.float32), float(base), spec_hash
        self.nets = []
        for s in states:
            n = _net(len(self.mu))
            n.load_state_dict(s)
            self.nets.append(n.eval())

    def level(self, obs):
        return np.clip((np.asarray(obs, np.float32) - self.mu) / self.sd, -8, 8)

    def gain(self, obs, mood=None):
        """Score points still to come, for one town [D] (a float) or many [n, D] (an array). mood:
        the game's mood ([G], or [n, G]; nothing given: none), for a forecaster fitted with moods
        (extra inputs after the town's, as the value network has them)."""
        x = np.atleast_2d(np.asarray(obs, np.float32))
        if self.extra:
            m = np.zeros((len(x), self.extra), np.float32) if mood is None else np.broadcast_to(np.asarray(mood, np.float32), (len(x), self.extra))
            x = np.concatenate([x, m], 1)
        x = torch.as_tensor(self.level(x))
        with torch.no_grad():
            g = np.mean([(n(x).squeeze(-1) * 10 + self.base).numpy() for n in self.nets], 0)
        return float(g[0]) if np.ndim(obs) == 1 else g

    def save(self, path):
        torch.save({"tick": self.tick, "mu": self.mu, "sd": self.sd, "base": self.base, "hash": self.hash, "extra": self.extra,
                    "nets": [n.state_dict() for n in self.nets]}, path)

    @staticmethod
    def load(path):
        s = torch.load(path, map_location="cpu", weights_only=False)
        return Forecast(s["tick"], s["mu"], s["sd"], s["base"], s["nets"], s.get("hash"), s.get("extra", 0))


def fit(X, Y, rows_fit, rows_tune, tick, also=None, seeds=5, spec_hash=None, log=print, extra=0):
    """X [n, D] what was shown (its last `extra` columns the game's mood, zeros without one), Y [n] the score that was still to come. rows_fit, rows_tune: boolean
    [n], rows AT the tick of the games to fit on and of the games to stop by. also: more rows of the
    fit games (other ticks) to learn from as well. Returns a Forecast (the average of `seeds` nets)."""
    X, Y = np.asarray(X, np.float32), np.asarray(Y, np.float32)
    learn = rows_fit | also if also is not None else rows_fit
    mu, sd = X[learn].mean(0), X[learn].std(0) + 1e-6
    base = float(Y[learn].mean())
    if extra:                 # (the mood is given as it is: not levelled)
        mu[-extra:], sd[-extra:] = 0.0, 1.0
    f = Forecast(tick, mu, sd, base, [], extra=extra)
    Xt, yt = torch.as_tensor(f.level(X)), torch.as_tensor((Y - base) / 10.0)
    itr, iva = torch.as_tensor(np.flatnonzero(learn)), torch.as_tensor(np.flatnonzero(rows_tune))
    for seed in range(seeds):
        torch.manual_seed(seed)
        net = _net(X.shape[1])
        opt = torch.optim.AdamW(net.parameters(), 3e-4, weight_decay=1e-2)
        best, keep, bad = 1e9, None, 0
        for ep in range(200):
            net.train()
            for b in itr[torch.randperm(len(itr))].split(256):
                opt.zero_grad()
                nn.functional.smooth_l1_loss(net(Xt[b]).squeeze(-1), yt[b]).backward()
                opt.step()
            net.eval()
            with torch.no_grad():
                e = float((net(Xt[iva]).squeeze(-1) * 10 + base - torch.as_tensor(Y[rows_tune])).abs().mean())
            if e < best - 1e-3:
                best, keep, bad = e, {k: v.clone() for k, v in net.state_dict().items()}, 0
            else:
                bad += 1
                if bad >= 12:
                    break
        net.load_state_dict(keep)
        f.nets.append(net.eval())
        log(f"forecaster net {seed}: typical miss on the tuning games {best:.2f}")
    f.hash = spec_hash
    return f
