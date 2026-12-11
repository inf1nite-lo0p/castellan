"""Helpers for step 3 (taxes): play a game slowly and read memory at exact ticks."""
import time
from shcbot import man
from mech.lab import Lab

BLOCK = 0xD60000
STRIDE = 0x39F4
SPEED = 0x00D19F08


def call(pid, cmd, t=20):
    r = man.call(f"agent {pid} {cmd}", t)
    if not r.get("ok"):
        raise RuntimeError(f"{cmd}: {r}")
    return r


def tick(pid):
    return int(call(pid, "peek i32 0x00D81614")["values"][0]) if False else call(pid, "state")["tick"]


def readblock(pid, player=1, off=0, n=STRIDE):
    a = BLOCK + STRIDE * player + off
    h = call(pid, f"read {a:#x} {n}")
    return bytes.fromhex(h.get("hex") or h.get("bytes") or h.get("data"))


def held_reads(pid, steps, ticks, reader, slow_from=None, until=None, **kw):
    """Play `steps`; at each tick in `ticks` call reader(tick) with the game held at that tick."""
    ticks = sorted(ticks)
    lab = Lab(pid)
    until = until or ticks[-1] + 5
    fast = kw.pop("fast_until", None)
    extra = [(fast, "speed 20")] if fast else []
    lab.game(steps + extra, until=until, every=None, wait=False, speed=(100_000 if fast else 20), **kw)
    import time as _t; _t.sleep(1.0)
    out = {}
    for t in ticks:
        while True:
            now = tick(pid)
            if now >= t - 40:
                call(pid, f"poke i32 {SPEED:#x} 1")
            if now == t:
                out[t] = reader(t)
                break
            if now > t:
                out[t] = None
                print("missed", t, "now", now, flush=True)
                break
            time.sleep(0.05)
        call(pid, "poke i32 {:#x} 20".format(SPEED))
    return out
