"""Round two of the determinism study (atlas/mechanics/determinism.md, "Round two").

    from mech.det2_lib import inject, logged, first_diff
    inject(pid, 'v1')        # copy shc-bridge-det2's target-dev agent to det2_v1.dll and load it, alone
    logged(run, ids)         # {id: {"genome", "gold", "people", "prints", "pid", "win"}} from a run's logs
    first_diff(a, b)         # None, or (tick, [parts]) where two print lists first differ
"""
import gzip
import json
import os
import shutil
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

from shcbot import man                                              # noqa: E402
from mech.det_lib import unload_all                                 # noqa: E402

WT = "/mnt/c/Users/Mohammad/dev/shc-bridge-det2"
REL = f"{WT}/target-dev/i686-pc-windows-msvc/release"
SHC = f"{REL}/shc.exe"
WREL = r"C:\Users\Mohammad\dev\shc-bridge-det2\target-dev\i686-pc-windows-msvc\release"
CACHE = os.path.join(ROOT, "mech", "data", "det2_logged.json")
NAMES = ("goods", "buildings", "units", "raw")


def inject(pid, tag, tries=20):
    """Load this worktree's agent (copied to det2_TAG.dll, so the build is never locked) into
    `pid`, alone: every agent there is unloaded first and the DLL is injected until one answers
    (never again once one does)."""
    dst = f"{REL}/det2_{tag}.dll"
    if not os.path.exists(dst):
        shutil.copy(f"{REL}/shc_agent.dll", dst)
    dll = WREL + rf"\det2_{tag}.dll"
    unload_all(pid)
    last = None
    for _ in range(tries):
        p = subprocess.run([SHC, "--game", str(pid), "inject", "--dll", dll], capture_output=True, text=True, timeout=60)
        last = (p.stdout + p.stderr).strip()
        for _ in range(10):
            if man.call(f"agent {pid} ping", 30).get("ok"):
                return True
            time.sleep(1)
    raise RuntimeError(f"window {pid}: {dll} not loaded: {last[-300:] if last else ''}")


def logged(run, ids):
    """The logged plan, result and fingerprints of games `ids` of a run (cached in mech/data)."""
    ids = set(ids)
    cache = json.load(open(CACHE)) if os.path.exists(CACHE) else {}
    want = {i for i in ids if f"{run}:{i}" not in cache}
    if want:
        from shctrain import search
        for g in search.log_lines(os.path.join(run, "games.jsonl")):
            if g["id"] in want:
                cache[f"{run}:{g['id']}"] = {"genome": g["genome"], "gold": g["summary"]["gold"], "people": g["summary"]["people"],
                                             "pid": g["summary"]["pid"], "win": g.get("win"), "checks": g["summary"]["checks"]}
        with gzip.open(os.path.join(run, "frames.jsonl.gz"), "rt") as f:
            for line in f:
                if not line.startswith('{"id": ') and '"id"' not in line[:20]:
                    continue
                try:
                    d = json.loads(line)
                except ValueError:
                    continue
                if d.get("id") in want and f"{run}:{d['id']}" in cache:
                    cache[f"{run}:{d['id']}"]["prints"] = d.get("prints")
        json.dump(cache, open(CACHE, "w"))
    return {i: cache[f"{run}:{i}"] for i in ids if f"{run}:{i}" in cache}


def first_diff(a, b):
    """Where two fingerprint lists first differ: None, or (tick, [parts]); raw compared only on
    rows where both have it."""
    for ra, rb in zip(a or [], b or []):
        if ra[0] != rb[0]:
            return ra[0], ["tick"]
        parts = [n for n, x, y in zip(NAMES, ra[1:], rb[1:]) if x != y and not (n == "raw" and "0" in (x, y))]
        if parts:
            return ra[0], parts
    if len(a or []) != len(b or []):
        return None, ["length"]
    return None


def first_diff_core(a, b):
    """As first_diff, goods/buildings/units only (raw left out)."""
    for ra, rb in zip(a or [], b or []):
        parts = [n for n, x, y in zip(NAMES[:3], ra[1:4], rb[1:4]) if x != y]
        if parts:
            return ra[0], parts
    return None
