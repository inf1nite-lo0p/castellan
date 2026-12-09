"""units_record: record the unit table (and the building records) of a running game, live, as often as
the manager allows (about one sample per 100 ms; at game speed 20 that is one sample every 1-3 ticks).

    python3 -m mech.units_record PID SECONDS OUT.pkl [--until TICK] [--units N] [--buildings N]

Each sample is one batch of agent commands: `state`, then `read` of unit records 0..N (64 KB at a time),
then `read` of building records 0..B. The batch runs between two game frames only if the game is slow
enough; `state` is read first and once more at the end, and a sample whose two ticks differ is marked
(`torn`). Samples are stored as zlib-compressed XOR against the previous one to keep files small.

Output: pickle {"pid", "units_n", "bldg_n", "samples": [(tick, tick_after, stock, pending, zunits, zbldg)]}.
Use `load(path)` to get back [(tick, tick_after, stock, pending, units_bytes, bldg_bytes)].
"""
import os
import pickle
import sys
import time
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from shcbot import man  # noqa: E402

UB, US = 0x177F5A8, 0x490          # unit records: record i at UB + i*US (fields run past US: see units.md)
BB, BS = 0x1A49AD8, 0x32C          # building records
CH = 0xFFF0


def reads(base, total):
    return [f"read {hex(base + o)} {min(CH, total - o)}" for o in range(0, total, CH)]


def xor(a, b):
    return (int.from_bytes(a, "little") ^ int.from_bytes(b, "little")).to_bytes(len(a), "little")


def record(pid, secs, out, until=None, units_n=200, bldg_n=160):
    ucmds = reads(UB, (units_n + 2) * US)
    bcmds = reads(BB, (bldg_n + 1) * BS)
    cmds = ["state"] + ucmds + bcmds + ["state"]
    cmds = [f"agent {pid} {c}" for c in cmds]
    nu = len(ucmds)
    samples, prev_u, prev_b = [], None, None
    end = time.time() + secs
    while time.time() < end:
        rs = man.send(cmds)
        if not all(r.get("ok") for r in rs):
            print("error", [r for r in rs if not r.get("ok")][:1])
            time.sleep(0.5)
            continue
        st, st2 = rs[0], rs[-1]
        u = b"".join(bytes.fromhex(r["hex"]) for r in rs[1:1 + nu])
        b = b"".join(bytes.fromhex(r["hex"]) for r in rs[1 + nu:-1])
        zu = zlib.compress(u if prev_u is None else xor(u, prev_u), 1)
        zb = zlib.compress(b if prev_b is None else xor(b, prev_b), 1)
        prev_u, prev_b = u, b
        samples.append((st["tick"], st2["tick"], st["stock"], st["pending"], zu, zb))
        if until and st["tick"] >= until:
            break
    pickle.dump({"pid": pid, "units_n": units_n, "bldg_n": bldg_n, "samples": samples}, open(out, "wb"))
    return samples


def load(path):
    d = pickle.load(open(path, "rb"))
    out, pu, pb = [], None, None
    for t, t2, stock, pend, zu, zb in d["samples"]:
        u, b = zlib.decompress(zu), zlib.decompress(zb)
        if pu is not None:
            u = xor(u, pu)
            b = xor(b, pb)
        pu, pb = u, b
        out.append((t, t2, stock, pend, u, b))
    return out


if __name__ == "__main__":
    a = sys.argv
    kw = {}
    if "--until" in a:
        kw["until"] = int(a[a.index("--until") + 1])
    if "--units" in a:
        kw["units_n"] = int(a[a.index("--units") + 1])
    if "--buildings" in a:
        kw["bldg_n"] = int(a[a.index("--buildings") + 1])
    s = record(int(a[1]), float(a[2]), a[3], **kw)
    ts = [x[0] for x in s]
    gaps = [q - p for p, q in zip(ts, ts[1:])]
    print(len(s), "samples, ticks", ts[0], "..", ts[-1], "max gap", max(gaps) if gaps else None,
          "torn", sum(1 for x in s if x[0] != x[1]))
