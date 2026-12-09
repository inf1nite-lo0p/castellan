"""Start an offline game for a human to play, with multiplayer rules, and record it.

    python3 play.py PID [--seed N] [--speed 50] [--norush 24000] [--name runs/play-1]

The 3k deathmatch preset (Aw-Lub, you vs the Sultan), a 10-minute no-rush with the game's own
No Rush bar (24,000 ticks; no troops meanwhile, the AI builds no army), and no families out of
hovels, as in a multiplayer game. The seed is saved, so the game can be replayed exactly.
Recording (mp_record.py: commands with the frame each runs on, the town 4 times a second,
popularity, buildings and units) runs until Ctrl+C or NAME.stop exists.
"""
import argparse
import os
import random
import subprocess
import sys
import time

from bench import prepare
from shcbot.agent import Agent


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("pid", type=int)
    ap.add_argument("--seed", type=int, default=None)
    ap.add_argument("--speed", type=int, default=50)
    ap.add_argument("--norush", type=int, default=24000)
    ap.add_argument("--name", default="runs/play-1")
    a_ = ap.parse_args()
    seed = a_.seed if a_.seed is not None else random.randrange(1, 2**31)
    with Agent(a_.pid) as a:
        setup, seed = prepare(a, seed=seed)
        a("plan clear")
        a(f"at 1 speed {a_.speed}")
        a(f"at 1 norush {a_.norush}")
        a("at 1 families off")
        print("setup", setup["map"], setup["options"], [(p["player"], p["name"]) for p in setup["players"]], "seed", seed)
        # The recorder must be watching before the game starts, or the first commands are lost
        # (play-2 lost two granaries placed before tick 205): wait for its first lines.
        path = f"{a_.name}-{a_.pid}.jsonl"
        if os.path.exists(a_.name + ".stop"):
            os.remove(a_.name + ".stop")
        size = os.path.getsize(path) if os.path.exists(path) else 0
        rec = subprocess.Popen([sys.executable, "-u", "mp_record.py", a_.name, str(a_.pid)])
        t0 = time.time()
        while not (os.path.exists(path) and os.path.getsize(path) > size):
            if rec.poll() is not None or time.time() - t0 > 60:
                sys.exit("the recorder did not start")
            time.sleep(0.1)
        a("restart nowait")
    print("game started; recording to", f"{a_.name}-{a_.pid}.jsonl", "- stop with: touch", a_.name + ".stop")
    rec.wait()


if __name__ == "__main__":
    main()
