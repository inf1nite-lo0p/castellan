"""Play plans in real game windows, several at once.

    pool = Pool([pid, ...])                 # game windows managed by shcman
    result = pool.evaluate(genome)          # one game: the plan from tick 0 to the end
    results = pool.map(genomes)             # many, one window each at a time

A game is the benchmark's (bench.py): Aw-Lub, the 3k deathmatch start, the benchmark seed, a
10-minute no-rush and no families, to tick 24,000. Every game starts from the same saved state of
the game (the end of tick 1, rules applied: Window.start), so a plan has one result.

A Result has the score, the town at checkpoints through the game, and the trace: every step the
plan ran with the tick it ran on. The trace as a timed plan replays the identical game
(`timed_plan`, `replay_file`), so any game the search finds can be watched in the replay player.
"""
import json
import queue
import threading
import time
from concurrent.futures import ThreadPoolExecutor

from bench import PRESET, RULES, SEED
from shcbot import man
from shctrain import genome as G

END = 24_000
CHECK_EVERY = 2_400         # the town is recorded every 3 game months
BATCH = 200


class WindowError(RuntimeError):
    pass


class Result:
    def __init__(self, genome, results, secs, pid, seed):
        self.genome, self.secs, self.pid, self.seed = genome, secs, pid, seed
        snaps = {r["tick"]: r["reply"] for r in results if r["cmd"].startswith("snapshot") and r["ok"]}
        if END not in snaps:
            raise WindowError(f"no snapshot at tick {END}")
        self.checks = {t: self._town(s) for t, s in sorted(snaps.items())}
        end = self.checks[END]
        self.gold, self.people = end["gold"], end["people"]
        self.stock = end["stock"]
        self.buildings = snaps[END].get("buildings", [])
        rules = set(RULES)
        steps = [r for r in results if not r["cmd"].startswith(("snapshot", "speed")) and r["cmd"] not in rules]
        # What ran, with its tick: [tick, cmd, ok, lane or None, error or None].
        self.trace = [[r["tick"], r["cmd"], bool(r["ok"]), r.get("lane"), None if r["ok"] else r.get("error")]
                      for r in steps]
        self.failed = sum(1 for s in self.trace if not s[2])
        # Lane steps in the order they ran: the tick of each, and how long each waited to be allowed.
        self.lane_ticks, self.waits = {}, []
        for r in steps:
            if r.get("lane") is not None:
                at = self.lane_ticks.setdefault(r["lane"], [])
                self.waits.append([r["lane"], len(at), r.get("waited", 0) or 0, r["cmd"]])
                at.append(r["tick"])

    @staticmethod
    def _town(snap):
        st, pop = snap["state"], snap["popularity"]
        # Buildings of ours with a job and not all its workers: [kind, x, y] (the agent lists
        # workers needed and present after the stamp).
        idle = [[b[2], b[3], b[4]] for b in snap.get("buildings", []) if b[1] == 1 and len(b) >= 8 and b[7] < b[6]]
        return {"gold": st["gold"], "people": st["people"], "housing": st["housing"], "stock": st["stock"], "idle": idle,
                "popularity": {k: pop.get(k) for k in ("food", "tax", "crowding", "fear", "religion", "ale")}}

    @property
    def score(self):
        return (self.gold, self.people)

    def timed_plan(self):
        """The game as it ran, as timed steps: [{"tick", "cmd"}] (replays the identical game)."""
        steps = [{"tick": 1, "cmd": r} for r in RULES]
        steps += [{"tick": t, "cmd": cmd} for t, cmd, ok, lane, _ in self.trace
                  if ok and not cmd.startswith("wait")]
        return steps

    def replay_file(self, title):
        """A replay for the replay player (shc-bridge/tools/replay_gui.py)."""
        return {"format": 1, "title": title, "map": "aw lub watchers", "players": ["bot", "Sultan"],
                "raw": PRESET["raw"], "seed": self.seed,
                "end": {"tick": END, "gold": self.gold, "people": self.people, "stock": self.stock},
                "steps": self.timed_plan(),
                "town": [[t, c["gold"], c["people"]] for t, c in self.checks.items()]}

    def summary(self):
        return {"gold": self.gold, "people": self.people, "failed": self.failed, "steps": len(self.trace),
                "secs": self.secs, "pid": self.pid,
                "checks": {t: [c["gold"], c["people"], c["housing"]] for t, c in self.checks.items()},
                "stock": {k: v for k, v in self.stock.items() if v}}


# The game runs at most 11 ticks between two drawn frames (the `mov eax, 11` at 0x479D57 in 1.1, in
# the function that turns elapsed time into ticks), and a frame costs about 8 ms of drawing: at
# full speed 83% of the time went to frames. Raising that number draws less often and changes
# nothing else: measured, a 24,000-tick game takes 1.4 s instead of 28 s and ends the same, tick
# for tick (atlas/mechanics/speed.md).
FRAME_TICKS_AT, FRAME_TICKS, FRAME_TICKS_GAME = 0x479D58, 1000, 11
SLOT = 0                    # the agent's save slot that holds the start of the game


class Window:
    """One game window: plays one plan at a time."""

    def __init__(self, pid, seed=SEED, raw=None):
        self.pid, self.seed, self.raw = pid, seed, raw or PRESET["raw"]
        self.ready = False      # its start of the game is not saved yet (start)
        self.dead = False       # the game closed

    def a(self, cmd, timeout=180):
        r = man.call(f"agent {self.pid} {cmd}", timeout)
        if not r.get("ok"):
            raise WindowError(f"window {self.pid}: {cmd.split()[0]}: {r.get('error', r)}")
        return r

    def many(self, cmds):
        for i in range(0, len(cmds), BATCH):
            part = cmds[i:i + BATCH]
            for c, r in zip(part, man.send([f"agent {self.pid} {c}" for c in part], timeout=180)):
                if not r.get("ok"):
                    raise WindowError(f"window {self.pid}: cannot plan {c!r}: {r.get('error', r)}")

    def prepare(self):
        """To the lobby with the benchmark's settings."""
        self.a("quit")
        self.a("lobby")
        if self.a(f"setup raw {self.raw}")["raw"] != self.raw:
            raise WindowError("the preset did not load")

    def start(self):
        """Keep the game as it stands at the end of tick 1, rules applied: every game starts there.

        A game started the usual way (lobby, restart) is not quite repeatable: the same plan in the
        same window sometimes comes out a few gold or a person different, whatever the speed, and
        the game after one cut short more so. Something is carried over from game to game that the
        seed does not set. Putting the game's whole data section back (the agent's save and load)
        leaves nothing to carry over: measured, six plans played 90 times in random order gave one
        result each, and the same in five fresh windows (atlas/mechanics/speed.md)."""
        # A start saved earlier in this window (by a search before this one) is the same start.
        # And it must be used: going back to the lobby in a window that has loaded a save can
        # crash the game (it frees memory the load brought back: two test games died in the heap).
        if [SLOT, 1] in [x[:2] for x in self.a("saved")["saved"]]:
            return
        self.prepare()
        # In the lobby, not in a running game: the number is part of the code the game's main loop
        # is running (a test game hung when it was written during a game).
        now = self.a(f"peek i32 {FRAME_TICKS_AT}")["values"][0]
        if now not in (FRAME_TICKS_GAME, FRAME_TICKS):      # only ever swap the two known values
            raise WindowError(f"window {self.pid}: unexpected ticks-per-frame value {now}: not version 1.1?")
        if now != FRAME_TICKS:
            self.a(f"poke i32 {FRAME_TICKS_AT} {FRAME_TICKS}")
        self.a(f"seed {self.seed}")
        self.a("plan clear")
        # The game then runs on a little: a first load right after the save crashed two test games.
        self.many(["at 1 speed 100000"] + [f"at 1 {r}" for r in RULES]
                  + ["at 1 tax 3", f"at 1 save {SLOT}", "at 3000 snapshot", "at 3001 speed 20"])
        self.a("restart nowait")
        self.wait(60)
        if [SLOT, 1] not in [x[:2] for x in self.a("saved")["saved"]]:
            raise WindowError(f"window {self.pid}: the game was not saved at tick 1")

    def wait(self, secs):
        end = time.time() + secs
        while self.a("plan", timeout=30)["pending"]:
            if time.time() > end:
                raise WindowError(f"window {self.pid}: the game did not get through its plan in {secs} s")
            time.sleep(0.1)

    def play(self, genome, dense=False, speed=100_000):
        """Play one plan from the start of the game (tick 1); the Result. `dense`: record the town
        every 200 ticks."""
        t0 = time.time()
        try:
            if not self.ready:
                self.start()
                self.ready = True
            self.a("plan clear")
            every = 200 if dense else CHECK_EVERY
            cmds = [f"at 2 speed {speed}"] + G.commands(genome)
            cmds += [f"at {t} snapshot buildings" for t in range(every, END, every)]
            cmds += [f"at {END} snapshot buildings", f"at {END + 1} speed 20"]
            self.many(cmds)
            self.a(f"load {SLOT}")
            self.wait(600)
            results = self.a("results 0 10000000")["results"]
        except WindowError as e:
            if "closed" in str(e) or "not one this manager launched" in str(e):
                self.dead = True        # the game is gone
            raise
        return Result(genome, results, round(time.time() - t0, 1), self.pid, self.seed)


class Pool:
    """Game windows playing plans in parallel: one plan per window at a time."""

    def __init__(self, pids, seed=SEED, retries=2):
        self.windows = [Window(p, seed) for p in pids]
        self.free = queue.Queue()
        for w in self.windows:
            self.free.put(w)
        self.exec = ThreadPoolExecutor(max_workers=len(self.windows))
        self.retries = retries
        self.lock = threading.Lock()
        self.games = 0

    def evaluate(self, genome, dense=False):
        last = None
        for _ in range(self.retries + 1):
            w = self.free.get()
            try:
                r = w.play(genome, dense=dense)
                with self.lock:
                    self.games += 1
                return r
            except (WindowError, man.ManagerDown) as e:
                last = e
                time.sleep(1)
            finally:
                if w.dead:
                    self.replace(w)
                else:
                    self.free.put(w)
        raise WindowError(f"could not play the plan: {last}")

    def replace(self, w):
        """A game window closed (a crash): open another in its place, so a long run keeps its size."""
        try:
            role = json.loads((man.QUEUE / "roles.json").read_text()).get(str(w.pid))
        except (OSError, ValueError):
            role = None
        man.set_role([w.pid], None)
        try:
            r = man.call("launch 1", timeout=300)
            pid = r["launched"][0]["pid"]
        except Exception as e:
            alive = len(self.windows) - sum(x.dead for x in self.windows)
            print(f"  window {w.pid} is gone and could not be replaced ({str(e)[:100]}): {alive} left", flush=True)
            return
        man.set_role([pid], role or "training")
        new = Window(pid, w.seed, w.raw)
        with self.lock:
            self.windows.append(new)
        self.free.put(new)
        print(f"  window {w.pid} is gone: opened {pid} in its place", flush=True)

    def each(self, genome):
        """The plan played once in every window, all at once: [(pid, gold, people) or (pid, error)].
        Windows that are playing now are waited for."""
        def one(w):
            try:
                r = w.play(genome)
                return (w.pid, r.gold, r.people)
            except (WindowError, man.ManagerDown) as e:
                return (w.pid, str(e)[:120])
        ws = [self.free.get() for _ in range(sum(not w.dead for w in self.windows))]
        out = list(ThreadPoolExecutor(max_workers=len(ws)).map(one, ws))
        for w in ws:
            if not w.dead:
                self.free.put(w)
        return out

    def submit(self, genome, dense=False):
        """A future of the Result."""
        return self.exec.submit(self.evaluate, genome, dense)

    def map(self, genomes):
        return [f.result() for f in [self.submit(g) for g in genomes]]

    def close(self):
        self.exec.shutdown(wait=False)


def open_windows(n):
    """Pids of n game windows: the manager's idle ones first, new ones as needed."""
    games = man.call("games", timeout=60)["games"]
    pids = [g["pid"] for g in games if g.get("running") and g.get("at_menu")]
    while len(pids) < n:
        r = man.call("launch 1", timeout=300)
        if not r.get("ok"):
            raise WindowError(r.get("error", "cannot open a game window"))
        pids.append(r["launched"][0]["pid"])
    return pids[:n]
