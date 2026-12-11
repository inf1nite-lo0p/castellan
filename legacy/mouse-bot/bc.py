#!/usr/bin/env python3
"""Bridge client (runs in WSL, standard library only): send commands to bridge.py, print results.

    python3 bc.py 'book'
    python3 bc.py 'click 830 655' 'wait 1' 'grab live'
"""
import json
import os
import sys
import time
import uuid
from pathlib import Path

QUEUE = Path(os.environ.get("SHC_BRIDGE_QUEUE", "/mnt/c/Users/Mohammad/AppData/Local/Temp/shcbridge"))


def send(cmds, timeout=60):
    rid = f"{time.time():.6f}-{uuid.uuid4().hex[:6]}"
    tmp = QUEUE / f"tmp-{rid}"
    tmp.write_text(json.dumps(cmds))
    tmp.rename(QUEUE / f"req-{rid}.json")
    res = QUEUE / f"res-{rid}.json"
    end = time.time() + timeout
    while time.time() < end:
        if res.exists():
            out = json.loads(res.read_text())
            res.unlink()
            return out
        time.sleep(0.005)
    raise SystemExit("no answer from bridge.py: is it running?")


if __name__ == "__main__":
    t0 = time.time()
    out = send(sys.argv[1:])
    for c, r in zip(sys.argv[1:], out["results"]):
        print(f"{c} -> {json.dumps(r)}")
    print(f"(bridge {out['ms']} ms, round trip {round((time.time() - t0) * 1000)} ms)")
