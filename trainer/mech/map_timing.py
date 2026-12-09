"""Time whole benchmark games (24,000 ticks) with the agent loaded, to see what the per-tick
map/nature reads cost (map_data.md): run with each build loaded and compare.

    python3 -m mech.map_timing PID N [extra snapshot options]
Plays N games of one fixed random plan (shctrain.mutate.random_genome, seed 5) the way the
evaluator does (preset, seed, speed 100000, a snapshot every 2,400 ticks) and prints the seconds
from `restart` to the end of the plan, and the agent's own tick time (`profile`, if present).
"""
import os, random, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from bench import PRESET, SEED  # noqa: E402
from shcbot import man  # noqa: E402
from shctrain import genome as G, mutate, space  # noqa: E402

END = 24_000


def game(pid, g, extra=""):
    a = lambda c: man.call(f"agent {pid} {c}", 180)  # noqa: E731
    for c in ("quit", "lobby", f"setup raw {PRESET['raw']}", f"seed {SEED}", "plan clear", "poke i32 0x479D58 1000"):
        a(c)
    cmds = ["at 1 speed 100000"] + G.commands(g)
    cmds += [f"at {t} snapshot buildings works detail workers {extra}" for t in range(2400, END, 2400)]
    cmds += [f"at {END} snapshot buildings works detail workers {extra}", f"at {END + 1} speed 20"]
    bad = [r for r in man.send([f"agent {pid} {c}" for c in cmds], timeout=180) if not r.get("ok")]
    t0 = time.time()
    a("restart nowait")
    while (lambda st: st["pending"] and (not st.get("next") or st["next"][0][0] <= END + 1))(a("plan")):
        time.sleep(0.05)
    return time.time() - t0, len(bad)


if __name__ == "__main__":
    pid, n, extra = int(sys.argv[1]), int(sys.argv[2]), " ".join(sys.argv[3:])
    sp = space.Space() if hasattr(space, "Space") else None
    g = mutate.random_genome(random.Random(5), sp, steps=25)
    for i in range(n):
        print(f"{game(pid, g, extra)[0]:.2f} s", flush=True)
