"""Shared helpers for the determinism study (atlas/mechanics/determinism.md).

    from mech.det_lib import inject, W
    inject(pid, 'v1')      # copy the determinism worktree's agent to det_v1.dll and load it
"""
import os
import shutil
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from shcbot import man                                              # noqa: E402

WT = "/mnt/c/Users/Mohammad/dev/shc-bridge-det"
REL = f"{WT}/target/i686-pc-windows-msvc/release"
SHC = f"{REL}/shc.exe"
WREL = r"C:\Users\Mohammad\dev\shc-bridge-det\target\i686-pc-windows-msvc\release"
DUMPS = "/mnt/c/Users/Mohammad/AppData/Local/Temp/shcdet"
STAMP = 0xD19F04


def unload_all(pid, tries=8):
    """Unload every agent in the window (the manager's link is closed after each `unload`, or the
    agent keeps serving it; two agents can end up loaded side by side otherwise)."""
    for _ in range(tries):
        man.call(f"agent {pid} unload", 30)
        man.call(f"release {pid}", 30)
        time.sleep(2)
        up = man.call(f"agent {pid} ping", 30).get("ok")
        man.call(f"release {pid}", 30)
        if not up:
            return True
    raise RuntimeError(f"window {pid}: the agent does not unload")


def inject(pid, tag, tries=20):
    """Load this worktree's agent (copied to det_TAG.dll, so the build is never locked) into `pid`,
    alone. tag "main": the main checkout's agent (shc-bridge/target/.../shc_agent.dll)."""
    if tag == "main":
        dll = r"C:\Users\Mohammad\dev\shc-bridge\target\i686-pc-windows-msvc\release\shc_agent.dll"
    else:
        dst = f"{REL}/det_{tag}.dll"
        if not os.path.exists(dst):
            shutil.copy(f"{REL}/shc_agent.dll", dst)
        dll = WREL + rf"\det_{tag}.dll"
    unload_all(pid)
    last = None
    for _ in range(tries):
        p = subprocess.run([SHC, "--game", str(pid), "inject", "--dll", dll], capture_output=True, text=True, timeout=60)
        last = (p.stdout + p.stderr).strip()
        # (inject can fail after the DLL is in: never inject again while one answers)
        for _ in range(10):
            if man.call(f"agent {pid} ping", 30).get("ok"):
                return True
            time.sleep(1)
    raise RuntimeError(f"window {pid}: {dll} not loaded: {last[-300:] if last else ''}")


if __name__ == "__main__":
    print(inject(int(sys.argv[1]), sys.argv[2]))
    print(man.call(f"agent {sys.argv[1]} info", 30))
