"""Soak test of snapshot starts (mech/snap_lib.py): many windows side by side, each playing
GAMES games loaded from its tick-1 save, plans drawn at random from a pool, until done or dead.

    python3 mech/snap_soak.py LOG GAMES AT PID...      (AT: 0 or 1, the tick of the save)

Checks: crashes (a window that closes is replaced and counted), one result per plan (in a window
and across windows), seconds per game. Every LOBBY-th game of a window goes back through the
lobby and saves a new start (the path that crashed before). A line per 100 games of a window
and a summary at the end go to LOG (JSON lines) and stdout.
"""
import json
import random
import sys
import threading
import time

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import SnapWindow, SnapWindow0, inject       # noqa: E402
from shcbot import man                                          # noqa: E402
from shctrain import evaluator as E                             # noqa: E402
from shctrain.mutate import random_genome                       # noqa: E402
from shctrain.space import Space                                # noqa: E402

LOBBY = 500


KNOWN = set()
CLAIM = threading.Lock()


def replacement():
    """A new window for one that crashed: the manager's health check usually relaunches one by
    itself (it keeps its count), which then has no role yet; else launch one."""
    with CLAIM:
        end = time.time() + 90
        while True:
            roles = json.loads((man.QUEUE / "roles.json").read_text())
            free = [g["pid"] for g in man.call("games", 60)["games"]
                    if g["pid"] not in KNOWN and str(g["pid"]) not in roles]
            if free:            # still without a role 10 s on: nobody else claimed it
                time.sleep(10)
                roles = json.loads((man.QUEUE / "roles.json").read_text())
                free = [p for p in free if str(p) not in roles]
            if free:
                new = free[0]
                break
            if time.time() > end:
                new = man.call("launch 1", 300)["launched"][0]["pid"]
                break
            time.sleep(3)
        KNOWN.add(new)
        man.set_role([new], "research snap-start")
        return new


def plans():
    """100 random plans and 100 plans the search played (longer, real towns)."""
    sp = Space()
    out = [random_genome(random.Random(i), sp) for i in range(1, 101)]
    try:
        lines = open(__import__("shcbot.local", fromlist=["x"]).data() / "runs/train/econ2/games.jsonl").readlines()[-5000:]
        out += [json.loads(line)['genome'] for line in random.Random(7).sample(lines, 100)]
    except OSError:
        pass
    return out


def main():
    KNOWN.update(g["pid"] for g in man.call("games", 60)["games"])
    log, games, at, pids = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), [int(p) for p in sys.argv[4:]]
    W = SnapWindow0 if at == 0 else SnapWindow
    pool = plans()
    lock = threading.Lock()
    seen = {}                       # plan index -> (gold, people)
    stats = {"games": 0, "crashes": [], "different": [], "across": set(), "errors": [], "secs": 0.0, "pids": {}}
    f = open(log, 'a')

    def note(rec):
        with lock:
            f.write(json.dumps(rec) + "\n")
            f.flush()
            print(json.dumps(rec), flush=True)

    def worker(slot, pid):
        rng = random.Random(1000 + slot)
        w = W(pid)
        n, t_block, errs = 0, time.time(), 0
        while n < games:
            k = rng.randrange(len(pool))
            if n and n % LOBBY == 0:
                w.ready = False     # back through the lobby, a new save
            try:
                t = time.time()
                r = w.play(pool[k])
                dt = time.time() - t
            except Exception as e:      # noqa: BLE001
                alive = any(g["pid"] == w.pid for g in man.call("games", 60)["games"])
                if alive and not w.dead:
                    errs += 1
                    with lock:
                        stats["errors"].append([w.pid, n, str(e)[-200:]])
                    note({"error": str(e)[-300:], "pid": w.pid, "n": n})
                    w.ready = False
                    if errs > 20:
                        return
                    continue
                with lock:
                    stats["crashes"].append([w.pid, n, time.time(), str(e)[-200:]])
                note({"crash": w.pid, "after": n, "error": str(e)[-300:]})
                man.set_role([w.pid], None)
                new = replacement()
                inject(new)
                note({"replaced": w.pid, "by": new})
                w = W(new)
                continue
            n += 1
            with lock:
                stats["games"] += 1
                stats["secs"] += dt
                stats["pids"][str(slot)] = [w.pid, n]
                mine = seen.setdefault((w.pid, (n - 1) // LOBBY, k), r.score)   # per window and start save
                if mine != r.score:
                    stats["different"].append([k, mine, r.score, w.pid, n])
                    print("DIFFERENT in window", k, mine, r.score, w.pid, n, flush=True)
                first = seen.setdefault(k, r.score)
                if first != r.score:
                    stats["across"].add(k)
            if n % 100 == 0:
                note({"pid": w.pid, "n": n, "s_per_game": round((time.time() - t_block) / 100, 2), "t": round(time.time())})
                t_block = time.time()

    t0 = time.time()
    th = [threading.Thread(target=worker, args=(i, p), daemon=True) for i, p in enumerate(pids)]
    for t in th:
        t.start()
    for t in th:
        t.join()
    summary = {"summary": True, "games": stats["games"], "windows": len(pids), "crashes": len(stats["crashes"]),
               "crash_list": stats["crashes"], "different": stats["different"], "plans_differing_across_windows": sorted(stats["across"]), "errors": stats["errors"][:20],
               "n_errors": len(stats["errors"]), "plans_seen": len([x for x in seen if isinstance(x, int)]), "hours": round((time.time() - t0) / 3600, 2),
               "mean_game_s": round(stats["secs"] / max(1, stats["games"]), 2), "per_window": stats["pids"]}
    note(summary)


if __name__ == "__main__":
    main()
