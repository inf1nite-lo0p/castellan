"""Record a local multiplayer game from every window on this PC, for an exact replay.

    python3 mp_record.py runs/mp-1 PID_A PID_B          # until Ctrl+C or runs/mp-1.stop exists

Each window's agent notes the commands its own player issues (with the frame each will run on)
and every command as it runs; this also saves each window's seed and settings, its own town
about 4 times a second (state includes the tick), its popularity factors every second, and
its buildings and units (type and tile) every 5 s, for checking the replay. Screenshots come
from shots.py (Windows side), started separately.
Output: runs/mp-1-<pid>.jsonl, one JSON object per line.
"""
import json
import os
import sys
import time

from shcbot.agent import Agent


def main():
    out, pids = sys.argv[1], [int(p) for p in sys.argv[2:]]
    agents = {p: Agent(p) for p in pids}
    files = {p: open(f"{out}-{p}.jsonl", "a") for p in pids}
    stop = out + ".stop"
    t0 = time.time()

    def w(p, obj):
        obj["t"] = round(time.time() - t0, 3)
        files[p].write(json.dumps(obj) + "\n")

    for p, a in agents.items():
        a("watch on")
        a("watch")                      # start with an empty log
        w(p, {"t0": t0, "info": a("info"), "setup": a.raw("setup"), "seed": a("seed")["seed"]})
    last_seed = {p: None for p in pids}
    last_slow = last_pop = 0.0
    print("recording", pids, "-> stop with Ctrl+C or:", "touch " + stop, flush=True)
    try:
        while not os.path.exists(stop):
            for p, a in agents.items():
                cmds = a("watch")["commands"]
                if cmds:
                    w(p, {"commands": cmds})
                w(p, {"state": a.raw("state")})
                seed = a("seed")["seed"]
                if seed != last_seed[p]:
                    w(p, {"seed": seed})
                    last_seed[p] = seed
            if time.time() - last_pop > 1:
                last_pop = time.time()
                for p, a in agents.items():
                    w(p, {"popularity": a.raw("popularity")})
            if time.time() - last_slow > 5:
                last_slow = time.time()
                for p, a in agents.items():
                    w(p, {"setup": a.raw("setup"), "buildings": a.raw("buildings").get("buildings"),
                          "units": a.raw("units").get("units")})
            for f in files.values():
                f.flush()
            time.sleep(0.25)
    except KeyboardInterrupt:
        pass
    finally:
        for p, a in agents.items():
            try:
                w(p, {"commands": a("watch")["commands"]})
                a("watch off")
            except Exception as e:
                print("closing", p, e)
            a.close()
            files[p].close()
        print("stopped")


if __name__ == "__main__":
    main()
