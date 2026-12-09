"""Shared helpers for the trade-area experiments (mech/trade_*.py). Window PID 15136 only."""
import json, os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab, save, TYPE_OF  # noqa

PID = 15136
lab = Lab(PID)
GOODS = ["wood", "hops", "stone", "iron", "pitch", "wheat", "bread", "cheese", "meat", "apples", "ale",
         "gold", "flour", "bows", "crossbows", "spears", "pikes", "maces", "swords", "leather_armor", "metal_armor"]
OUT = "/tmp/claude-1000/s/882669978045/scratchpad"


def acts(run):
    return [r for r in run.results if not r["cmd"].startswith("snapshot") and r["tick"] > 1]


def show(run, goods, t0=0, t1=10**9):
    for r in acts(run):
        print(" ", r["tick"], r["cmd"], "OK" if r["ok"] else "ERR", r.get("reply") if r["ok"] else r.get("error"))
    for g in goods:
        print(" ", g, [c for c in run.changes(g) if t0 <= c[0] <= t1])


def total(s, g):
    return s["state"]["stock"][g] + s["state"]["pending"][g]


def blds(s, owner=1):
    out = []
    for b in s.get("buildings", []):
        if isinstance(b, dict):
            b = [b["id"], b["owner"], b["kind"], b["x"], b["y"], b.get("stamp")]
        if b[1] == owner:
            out.append(b)
    return out
