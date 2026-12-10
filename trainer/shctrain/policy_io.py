"""The agent's policy mode files: read a game's record file, write the network's weights.

Formats (the agent's crates/shc-agent/src/policy/core.rs has the same notes; all little-endian):

Weights (`policy load PATH`):
    "SHCW", u32 version 1, u32 spec hash (0: not checked), u32 n_obs, u32 h1, u32 h2, u32 n_act,
    then f32: W1 [h1][n_obs], b1 [h1], W2 [h2][h1], b2 [h2], W3 [n_act][h2], b3 [n_act]
    (row-major: W1[j][i] is input i to hidden unit j). logits = W3 tanh(W2 tanh(W1 x + b1) + b2) + b3.
  Version 2, a tree file (`write_tree_weights`; the choice by kind, group, move: tree.py):
    "SHCW", u32 version 2, u32 spec hash, u32 n_obs, u32 h1, u32 h2, u32 n_act, u32 n_groups,
    f32 beta, then f32: the six arrays above, then Wg [n_groups][h2], bg [n_groups]. The group
    outputs Wg tanh(W2 ...) + bg are the kinds then the middle groups of `tree.groups(actions)`,
    each in order of first appearance (n_groups = len(kinds) + len(mids)).

Records (`policy record PATH`, `policy watch PATH`): a 64-byte header
    "SHCR", u32 version 2 (1 is read too), u32 header size 64, u32 record size, u32 spec hash, u32 n_obs, u32 n_act,
    u32 mask bytes, u32 every (K), u32 mode (0 policy, 1 teacher), u64 seed, u32 home, u32 greedy, 8 zero bytes
then fixed-size records:
    u32 tick, i32 gold, i32 people, u32 action, f32 logp, u8 source (0 policy, 1 teacher, 2 teacher
    "nothing"), u8 accepted, u16 refusal code (REFUSALS), i16 x, i16 y (a build's tile, else -1),
    u8 dropped (builds drawn and dropped for want of a tile), u8 flags (1 greedy, 2 outside home,
    4 not its anchor's exact tile, 8 forced by `policy force`: not a draw, 16 `policy force` named
    this decision but its action was not possible: drawn as usual), u16 anchor_off (a build's tiles from its anchor's resolved tile
    to where it went: a teacher build's distance from the recorded action's tile, 0 for a policy
    build; 0xFFFF not a build; always 0 in version 1 files, read as None), f32 obs[n_obs], mask bytes (action i allowed = bit
    i % 8 of byte i // 8), zero padding to a multiple of 4.

numpy is not needed (struct and array only); `columns` gives flat arrays a trainer can wrap.
"""
import array
import random
import struct
import sys

REFUSALS = ["none", "cannot_afford", "placement", "no_marketplace", "not_placed", "no_trade",
            "tax_kept", "rations_kept", "no_change", "other"]
SOURCES = ["policy", "teacher", "nothing"]
HEADER = struct.Struct("<4sIIIIIIIIIQII8s")
FIXED = struct.Struct("<IiiIfBBHhhBBH")
WEIGHTS_HEAD = struct.Struct("<4sIIIIII")
TREE_HEAD = struct.Struct("<4sIIIIIIIf")
NO_OFF = 0xFFFF


def _le(a):
    if sys.byteorder != "little":
        a.byteswap()
    return a


def record_size(n_obs, n_act):
    return (32 + 4 * n_obs + (n_act + 7) // 8 + 3) // 4 * 4


def read_header(b):
    (magic, version, head, size, spec_hash, n_obs, n_act, mask_bytes, every, mode, seed, home, greedy,
     _) = HEADER.unpack_from(b, 0)
    if magic != b"SHCR" or version not in (1, 2) or head != HEADER.size:
        raise ValueError("not a version 1 or 2 record file")
    if size != record_size(n_obs, n_act) or mask_bytes != (n_act + 7) // 8:
        raise ValueError("record size does not match n_obs and n_act")
    return {"version": version, "hash": spec_hash, "n_obs": n_obs, "n_act": n_act, "record_size": size, "every": every,
            "teacher": bool(mode), "seed": seed, "home": home, "greedy": bool(greedy)}


def read_records(path):
    """(header, records): each record a dict with tick, gold, people, action, logp, source
    ("policy" / "teacher" / "nothing"), accepted, refusal (name), x, y, dropped, flags, anchor_off
    (None: not a build, or a version 1 file), obs (list of float), mask (list of bool). A partial record at the end (a game cut off) is left out."""
    with open(path, "rb") as f:
        b = f.read()
    h = read_header(b)
    n_obs, n_act, size = h["n_obs"], h["n_act"], h["record_size"]
    out = []
    for at in range(HEADER.size, len(b) - size + 1, size):
        tick, gold, people, action, logp, source, accepted, code, x, y, dropped, flags, off = FIXED.unpack_from(b, at)
        obs = _le(array.array("f", b[at + 32:at + 32 + 4 * n_obs])).tolist()
        m = b[at + 32 + 4 * n_obs:at + 32 + 4 * n_obs + (n_act + 7) // 8]
        out.append({"tick": tick, "gold": gold, "people": people, "action": action, "logp": logp,
                    "source": SOURCES[source] if source < len(SOURCES) else source, "accepted": bool(accepted),
                    "refusal": REFUSALS[code] if code < len(REFUSALS) else code, "x": x, "y": y,
                    "dropped": dropped, "flags": flags,
                    "anchor_off": None if h["version"] < 2 or off == NO_OFF else off, "obs": obs,
                    "mask": [bool(m[i >> 3] >> (i & 7) & 1) for i in range(n_act)]})
    return h, out


def columns(path):
    """(header, cols): the records as flat columns, fast: "obs" an array('f') of n * n_obs,
    "mask" bytes of n * mask_bytes (packed as in the file), and one array per fixed field
    ("anchor_off" as in the file: 0xFFFF not a build; 0 throughout in a version 1 file)."""
    with open(path, "rb") as f:
        b = f.read()
    h = read_header(b)
    n_obs, size = h["n_obs"], h["record_size"]
    mb = (h["n_act"] + 7) // 8
    n = (len(b) - HEADER.size) // size
    names = ["tick", "gold", "people", "action", "logp", "source", "accepted", "code", "x", "y", "dropped", "flags",
             "anchor_off"]
    cols = {k: [] for k in names}
    obs, mask = array.array("f"), bytearray()
    for i in range(n):
        at = HEADER.size + i * size
        for k, v in zip(names, FIXED.unpack_from(b, at)):
            cols[k].append(v)
        obs.frombytes(b[at + 32:at + 32 + 4 * n_obs])
        mask += b[at + 32 + 4 * n_obs:at + 32 + 4 * n_obs + mb]
    cols = {k: array.array("f" if k == "logp" else "l", v) for k, v in cols.items()}
    cols["obs"], cols["mask"], cols["n"] = _le(obs), bytes(mask), n
    return h, cols


def write_weights(path, layers, spec_hash=0):
    """Write weights: `layers` = [(W1, b1), (W2, b2), (W3, b3)], each W a list of rows (one per
    output unit) and b a list. Sizes are taken from them and checked."""
    (w1, b1), (w2, b2), (w3, b3) = layers
    h1, n_obs = len(w1), len(w1[0])
    h2, n_act = len(w2), len(w3)
    shapes = [(w1, b1, h1, n_obs), (w2, b2, h2, h1), (w3, b3, n_act, h2)]
    flat = array.array("f")
    for w, bias, rows, cols in shapes:
        if len(w) != rows or any(len(r) != cols for r in w) or len(bias) != rows:
            raise ValueError("layer sizes do not chain")
        for r in w:
            flat.extend(float(v) for v in r)
        flat.extend(float(v) for v in bias)
    with open(path, "wb") as f:
        f.write(WEIGHTS_HEAD.pack(b"SHCW", 1, spec_hash, n_obs, h1, h2, n_act))
        f.write(_le(flat).tobytes())


def write_tree_weights(path, layers, group_layer, beta, spec_hash=0):
    """Write a tree file (version 2): `layers` as `write_weights`, `group_layer` = (Wg, bg) with
    one row per group (kinds, then middle groups, as `tree.groups`) over the last hidden layer,
    `beta` the count weight."""
    (w1, b1), (w2, b2), (w3, b3) = layers
    wg, bg = group_layer
    h1, n_obs = len(w1), len(w1[0])
    h2, n_act, n_g = len(w2), len(w3), len(wg)
    shapes = [(w1, b1, h1, n_obs), (w2, b2, h2, h1), (w3, b3, n_act, h2), (wg, bg, n_g, h2)]
    flat = array.array("f")
    for w, bias, rows, cols in shapes:
        if len(w) != rows or any(len(r) != cols for r in w) or len(bias) != rows:
            raise ValueError("layer sizes do not chain")
        for r in w:
            flat.extend(float(v) for v in r)
        flat.extend(float(v) for v in bias)
    with open(path, "wb") as f:
        f.write(TREE_HEAD.pack(b"SHCW", 2, spec_hash, n_obs, h1, h2, n_act, n_g, float(beta)))
        f.write(_le(flat).tobytes())


def read_tree_weights(path):
    """(spec hash, [(W1, b1), (W2, b2), (W3, b3)], (Wg, bg) or None, beta) of a flat or tree file."""
    with open(path, "rb") as f:
        b = f.read()
    if struct.unpack_from("<I", b, 4)[0] == 1:
        h, layers = read_weights(path)
        return h, layers, None, 1.0
    magic, version, spec_hash, n_obs, h1, h2, n_act, n_g, beta = TREE_HEAD.unpack_from(b, 0)
    if magic != b"SHCW" or version != 2:
        raise ValueError("not a version 1 or 2 weights file")
    p = _le(array.array("f", b[TREE_HEAD.size:])).tolist()
    out, at = [], 0
    for rows, cols in [(h1, n_obs), (h2, h1), (n_act, h2), (n_g, h2)]:
        w = [p[at + r * cols:at + (r + 1) * cols] for r in range(rows)]
        at += rows * cols
        out.append((w, p[at:at + rows]))
        at += rows
    if at != len(p):
        raise ValueError("the file's length does not match its sizes")
    return spec_hash, out[:3], out[3], beta


def read_weights(path):
    """(spec hash, [(W1, b1), (W2, b2), (W3, b3)]) as lists."""
    with open(path, "rb") as f:
        b = f.read()
    magic, version, spec_hash, n_obs, h1, h2, n_act = WEIGHTS_HEAD.unpack_from(b, 0)
    if magic != b"SHCW" or version != 1:
        raise ValueError("not a version 1 weights file")
    p = _le(array.array("f", b[WEIGHTS_HEAD.size:])).tolist()
    layers, at = [], 0
    for rows, cols in [(h1, n_obs), (h2, h1), (n_act, h2)]:
        w = [p[at + r * cols:at + (r + 1) * cols] for r in range(rows)]
        at += rows * cols
        layers.append((w, p[at:at + rows]))
        at += rows
    if at != len(p):
        raise ValueError("the file's length does not match its sizes")
    return spec_hash, layers


def random_weights(path, n_obs, n_act, h1=64, h2=64, seed=0, scale=1.0, spec_hash=0):
    """A random network (uniform, ~1/sqrt(fan-in) times `scale`; zero biases)."""
    rng = random.Random(seed)
    layers = []
    for rows, cols in [(h1, n_obs), (h2, h1), (n_act, h2)]:
        r = scale / cols ** 0.5
        layers.append(([[rng.uniform(-r, r) for _ in range(cols)] for _ in range(rows)], [0.0] * rows))
    write_weights(path, layers, spec_hash)


def forward(layers, obs):
    """The logits, as the agent computes them (for checking a trainer against the agent)."""
    import math
    x = obs
    for i, (w, b) in enumerate(layers):
        y = [bi + sum(wi * xi for wi, xi in zip(row, x)) for row, bi in zip(w, b)]
        x = [math.tanh(v) for v in y] if i < 2 else y
    return x


def space_command(space):
    """The agent's `policy space ...` line for a trainer Space (shctrain.space): its buildable
    types with their kinds, its goods, and its sleep kinds."""
    types = ",".join(f"{t}:{space.types[t]['kind']}" for t in sorted(space.buildable))
    goods = ",".join(space.goods)
    sleep = ",".join(str(k) for k in space.sleep_kinds)
    return f"policy space types {types} goods {goods} sleep {sleep}"
