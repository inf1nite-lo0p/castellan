"""The choice down the tree over the action list (kind, then middle group, then move), with the
count weight beta: the trainer's copy of the agent's `core::joint` (bridge/shc-agent/src/policy/core.rs).

The tree is `groups(actions)` (the same as `learn.groups`): kinds nothing, build, tax, rations,
market buy, market sell, sleep, gap (and with `policy hands on` delete, make, side, reach), each numbered in the order it first appears in the list; middle
groups one per build type (all its anchors, `high` included), per good bought, per good sold, per
sleep kind, per type deleted, per workshop type, also in order of first appearance; nothing, tax,
rations, gap, side and reach hang straight under
their kind (middle group: none, given as -1 or as any number >= the group count, so `learn.groups`'s
"len(mids)" works too).

Scores, over what the mask allows:
    S(move)  = l_a
    S(group) = h_g + beta * logsumexp(S(child) for allowed children); no allowed child: not allowed
    P        = the softmax of the allowed children's S at each node, multiplied down the path.
The result is one vector of joint log-probabilities per row; NEG (-1e9) where the mask says no
(as `learn.Policy.dist` fills them). With every h 0 and beta 1 it is the flat masked softmax;
with beta 1 it is the flat softmax of l_a + h_mid(a) + h_kind(a).

    joint(leaf, kind_h, mid_h, mask, kind_of, mid_of, beta)    numpy, [A] or [B, A]: the reference
    joint_t(leaf, kind_h, mid_h, mask, kind_of, mid_of, beta)  torch, [B, A]: vectorised, differentiable
(numpy and torch are imported only by the functions that use them.)
"""
NEG = -1e9


def groups(actions):
    """(kind of each action, middle group of each action (the count of groups: none), kinds, groups),
    exactly as `learn.groups` (kept here so this file needs no torch)."""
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


def _lse(v):
    """logsumexp of the finite values of a 1-d array; -inf when there are none."""
    import numpy as np
    v = v[np.isfinite(v)]
    if v.size == 0:
        return -np.inf
    m = v.max()
    return m + np.log(np.exp(v - m).sum())


def _joint_row(leaf, kind_h, mid_h, mask, kind_of, mid_of, beta):
    import numpy as np
    K, M = len(kind_h), len(mid_h)
    l = np.where(mask, leaf.astype(np.float64), -np.inf)
    has_mid = (mid_of >= 0) & (mid_of < M)
    lse_mid = np.array([_lse(l[has_mid & (mid_of == g)]) for g in range(M)])
    s_mid = np.where(np.isfinite(lse_mid), mid_h + beta * np.where(np.isfinite(lse_mid), lse_mid, 0.0), -np.inf)
    kind_of_mid = np.full(M, -1)
    for a in range(len(leaf)):
        if has_mid[a]:
            kind_of_mid[mid_of[a]] = kind_of[a]
    lse_kind = np.array([_lse(np.concatenate([s_mid[kind_of_mid == k], l[(~has_mid) & (kind_of == k)]])) for k in range(K)])
    s_kind = np.where(np.isfinite(lse_kind), kind_h + beta * np.where(np.isfinite(lse_kind), lse_kind, 0.0), -np.inf)
    root = _lse(s_kind)
    out = np.full(len(leaf), NEG)
    if not np.isfinite(root):
        return out
    for a in range(len(leaf)):
        if not mask[a]:
            continue
        k = kind_of[a]
        if has_mid[a]:
            g = mid_of[a]
            out[a] = (s_kind[k] - root) + (s_mid[g] - lse_kind[k]) + (l[a] - lse_mid[g])
        else:
            out[a] = (s_kind[k] - root) + (l[a] - lse_kind[k])
    return out


def joint(leaf, kind_h, mid_h, mask, kind_of, mid_of, beta):
    """The joint log-probabilities (numpy, float64): leaf [A] or [B, A], kind_h [K] / [B, K],
    mid_h [M] / [B, M], mask (bool or 0/1) like leaf. A plain loop: the reference."""
    import numpy as np
    leaf, kind_h, mid_h = np.asarray(leaf, np.float64), np.asarray(kind_h, np.float64), np.asarray(mid_h, np.float64)
    mask = np.asarray(mask) > 0.5
    kind_of, mid_of = np.asarray(kind_of), np.asarray(mid_of)
    if leaf.ndim == 1:
        return _joint_row(leaf, kind_h, mid_h, mask, kind_of, mid_of, beta)
    return np.stack([_joint_row(leaf[i], kind_h[i], mid_h[i], mask[i], kind_of, mid_of, beta) for i in range(len(leaf))])


def _seg_lse(torch, x, ok, idx, n):
    """Per row, logsumexp of x over the entries with ok, grouped by idx (into n groups):
    (lse [B, n], any [B, n]). Finite everywhere (0 for an empty group), so no gradient is NaN."""
    B = x.shape[0]
    idx_b = idx.unsqueeze(0).expand(B, -1)
    with torch.no_grad():
        mx = torch.full((B, n), float("-inf"), dtype=x.dtype, device=x.device)
        mx = mx.scatter_reduce(1, idx_b, x.masked_fill(~ok, float("-inf")), "amax", include_self=True)
        mx = torch.where(torch.isfinite(mx), mx, torch.zeros_like(mx))
    shift = mx.gather(1, idx_b)
    e = torch.exp(torch.where(ok, x, shift) - shift) * ok.to(x.dtype)
    s = torch.zeros((B, n), dtype=x.dtype, device=x.device).index_add(1, idx, e)
    any_ = s > 0
    lse = torch.where(any_, torch.log(torch.where(any_, s, torch.ones_like(s))) + mx, torch.zeros_like(s))
    return lse, any_


def joint_t(leaf, kind_h, mid_h, mask, kind_of, mid_of, beta):
    """The joint log-probabilities, torch: leaf [B, A], kind_h [B, K], mid_h [B, M], mask [B, A]
    (bool or 0/1), kind_of [A], mid_of [A] (none: -1 or >= M), beta a number or a 0-d tensor.
    -> [B, A], NEG where not allowed. No loop over the batch; differentiable and finite."""
    import torch
    B, A = leaf.shape
    K, M = kind_h.shape[-1], mid_h.shape[-1]
    dev = leaf.device
    kind_of = torch.as_tensor(kind_of, device=dev).long()
    mid_of = torch.as_tensor(mid_of, device=dev).long()
    ok = mask > 0.5 if mask.dtype != torch.bool else mask
    has_mid = (mid_of >= 0) & (mid_of < M)
    mid_ix = torch.where(has_mid, mid_of, torch.full_like(mid_of, M))      # (M: "none")
    # Middle groups: S = h + beta * lse(allowed moves).
    lse_mid, any_mid = _seg_lse(torch, leaf, ok, mid_ix, M + 1)
    lse_mid, any_mid = lse_mid[:, :M], any_mid[:, :M]
    s_mid = mid_h + beta * lse_mid
    # Each group's kind (from its first move; the list's tree has one kind per group).
    kind_of_mid = torch.zeros(M, dtype=torch.long, device=dev)
    kind_of_mid[mid_ix[has_mid]] = kind_of[has_mid]
    # Kinds: over their allowed groups and their own allowed moves.
    items = torch.cat([s_mid, leaf], 1)
    items_ok = torch.cat([any_mid, ok & ~has_mid], 1)
    items_kind = torch.cat([kind_of_mid, kind_of])
    lse_kind, any_kind = _seg_lse(torch, items, items_ok, items_kind, K)
    s_kind = kind_h + beta * lse_kind
    root, any_root = _seg_lse(torch, s_kind, any_kind, torch.zeros(K, dtype=torch.long, device=dev), 1)
    # Down the path of each move.
    sk, lk = s_kind[:, kind_of], lse_kind[:, kind_of]
    mid_g = mid_ix.clamp(max=M - 1) if M > 0 else mid_ix
    sm = s_mid[:, mid_g] if M > 0 else torch.zeros_like(leaf)
    lm = lse_mid[:, mid_g] if M > 0 else torch.zeros_like(leaf)
    under = torch.where(has_mid, (sm - lk) + (leaf - lm), leaf - lk)
    out = (sk - root) + under
    return out.masked_fill(~(ok & any_root), NEG)
