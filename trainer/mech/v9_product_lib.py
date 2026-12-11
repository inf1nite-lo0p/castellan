"""Shared helpers for the econ9 workshop-product and ale readings (mech/v9_product_*.py).

A slow game is started with wait=False; `hold` / `run_to` move it to an exact tick so memory can
be read with `read` / `peek` (not plannable) at that tick.
"""
import sys
import time

sys.path.insert(0, __import__("os").path.dirname(__import__("os").path.dirname(__import__("os").path.abspath(__file__))))
from mech.lab import Lab  # noqa

PID = 9716
SPEED = 0x00D19F08
BUILDINGS = 0x01A49AD8
STRIDE = 0x32C
lab = Lab(PID)


def tick():
    return lab.a("state")["tick"]


def hold():
    lab.a(f"poke i32 {SPEED:#x} 1")


def go(speed=90):
    lab.a(f"poke i32 {SPEED:#x} {speed}")


def run_to(t, speed=90):
    """Run until tick >= t, then hold (speed 1). Returns the tick reached."""
    go(speed)
    while True:
        now = tick()
        if now >= t - 3:
            hold()
            while tick() < t:
                time.sleep(0.2)
            return tick()
        time.sleep(0.05)


def rec(id_):
    """The building record's bytes."""
    r = lab.a(f"read {BUILDINGS + id_ * STRIDE:#x} {STRIDE}")
    h = r.get("hex") or r.get("bytes") or r.get("data")
    if isinstance(h, list):
        return bytes(h)
    return bytes.fromhex(h.replace(" ", ""))


def own(player=1):
    out = []
    for b in lab.a(f"buildings {player}")["buildings"]:
        if isinstance(b, dict):
            out.append(b)
        else:
            out.append(dict(id=b[0], owner=b[1], kind=b[2], x=b[3], y=b[4]))
    return out


def diff(a, b, width=1):
    return [(i, a[i], b[i]) for i in range(len(a)) if a[i] != b[i]]
