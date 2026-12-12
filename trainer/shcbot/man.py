"""Client for shcman, the Windows-side game manager (tools/shcman.py).

It talks through request/result files, so it needs no network and no way to start Windows
programs (it keeps working when WSL's interop is down).

    python3 -m shcbot.man games
    python3 -m shcbot.man 'launch 2' games
    python3 -m shcbot.man 'agent 1234 state'
"""
import json
import os
import sys
import time
import uuid
from pathlib import Path

from shcbot.local import setting

# (The manager's request folder: SHCMAN_QUEUE in local.env. Unset, the manager counts as down.)
QUEUE = Path(setting("SHCMAN_QUEUE", "shcman-queue-not-set"))


class ManagerDown(RuntimeError):
    pass


def up(max_age=5.0, patience=4.0):
    """Is the manager running (its heartbeat is fresh)? Asked again for a few seconds before
    the answer is no: the file is replaced every second, and a read can land on the swap or on
    a moment when the manager is busy (econ9's first night: 8 games in 19,000 failed on that)."""
    end = time.time() + patience
    while True:
        try:
            if time.time() - json.loads((QUEUE / "alive.json").read_text())["time"] < max_age:
                return True
        except (OSError, ValueError, KeyError):
            pass
        if time.time() >= end:
            return False
        time.sleep(0.25)


def send(cmds, timeout=600):
    """Send a list of commands; return the list of replies."""
    if not up():
        raise ManagerDown(f"shcman is not running, or its queue is not at {QUEUE} (start tools/shcman-loop.cmd on Windows; "
                          f"SHCMAN_QUEUE in local.env names the folder: tools/setup.sh)")
    rid = f"{time.time():.6f}-{uuid.uuid4().hex[:6]}"
    tmp = QUEUE / f"tmp-{rid}"
    tmp.write_text(json.dumps(cmds))
    tmp.rename(QUEUE / f"req-{rid}.json")
    res = QUEUE / f"res-{rid}.json"
    end = time.time() + timeout
    while time.time() < end:
        if res.exists():
            try:
                out = json.loads(res.read_text())
            except ValueError:
                time.sleep(0.002)
                continue
            res.unlink()
            return out["results"]
        time.sleep(0.002)
    raise ManagerDown(f"no answer from shcman in {timeout} s")


def call(cmd, timeout=600):
    return send([cmd], timeout)[0]


if __name__ == "__main__":
    for c, r in zip(sys.argv[1:], send(sys.argv[1:])):
        print(f"{c} -> {json.dumps(r)}")


def set_role(pids, role):
    """Tell watchers (the console) what these game windows are used for; role None clears it.
    A plain file next to the manager's queue: {pid: role}. Roles: "training NAME", "research NAME"."""
    path = QUEUE / "roles.json"
    try:
        roles = json.loads(path.read_text())
    except (OSError, ValueError):
        roles = {}
    for pid in pids:
        if role:
            roles[str(pid)] = role
        else:
            roles.pop(str(pid), None)
    tmp = QUEUE / f"roles-{os.getpid()}.tmp"     # (its own name: two searches may start at once)
    tmp.write_text(json.dumps(roles))
    tmp.replace(path)
