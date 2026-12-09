"""Time evaluator games (shctrain.evaluator.Window.play) of one fixed random plan with whichever
agent build is loaded: compare builds by running this with each (map_data.md, Cost).

    python3 -m mech.map_timing2 PID N
"""
import os, random, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from shctrain import evaluator as E, mutate, space  # noqa: E402

if __name__ == "__main__":
    pid, n = int(sys.argv[1]), int(sys.argv[2])
    g = mutate.random_genome(random.Random(5), space.Space(), steps=25)
    w = E.Window(pid)
    for i in range(n):
        t0 = time.time()
        r = w.play(g)
        print(f"{time.time() - t0:.2f} s (result secs {r.secs})", flush=True)
