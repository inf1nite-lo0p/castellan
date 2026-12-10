"""Play plans in real game windows, several at once.

    pool = Pool([pid, ...])                 # game windows managed by shcman
    result = pool.evaluate(genome)          # one game: the plan from tick 0 to the end
    results = pool.map(genomes)             # many, one window each at a time

A game is the benchmark's (bench.py): Aw-Lub, the 3k deathmatch start, the benchmark seed, a
10-minute no-rush and no families, scored on gold at tick 24,000 with people breaking ties. The
game is deterministic: a plan has one score.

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


def differs(a, b):
    """Where two plays of a plan part: None when they are the same game, else (tick, [what]) for
    the first fingerprint row that differs (what: goods, buildings, units, raw), or (None, [...])
    when only the recorded results differ or a play has no fingerprints."""
    names = ("goods", "buildings", "units", "raw")
    if a.prints and b.prints:
        for ra, rb in zip(a.prints, b.prints):
            if ra != rb:
                return ra[0], [n for n, x, y in zip(names, ra[1:], rb[1:]) if x != y] or ["tick"]
        if len(a.prints) != len(b.prints):
            return None, ["length"]
    if (a.gold, a.people) != (b.gold, b.people):
        return None, ["result"]
    for t in a.checks:
        if t in b.checks and a.checks[t] != b.checks[t]:
            return t, ["checkpoint"]
    return None


MAP_WANTED = True
MAP = None


class WindowError(RuntimeError):
    pass


class NoWindows(WindowError):
    """Every game window is gone (or none came free for a long time): the run cannot go on."""


# roles.json is read, changed and written whole (man.set_role): one writer at a time in this
# process (worker threads replace dead windows while the main thread sets roles).
ROLES = threading.Lock()


def set_role(pids, role):
    with ROLES:
        man.set_role(pids, role)


class Result:
    def __init__(self, genome, results, secs, pid, seed, end=None):
        self.end = end or END       # the tick the game was played to (a stage of the staged search ends early)
        self.genome, self.secs, self.pid, self.seed = genome, secs, pid, seed
        snaps = {r["tick"]: r["reply"] for r in results if r["cmd"].startswith("snapshot") and r["ok"] and r["cmd"] != "snapshot map"}
        # (Asked for once a process, in whichever game comes first, which may be a window's wash:
        # kept here for whoever wants it.)
        global MAP
        MAP = MAP or next((r["reply"].get("map") for r in results if r["cmd"] == "snapshot map" and r["ok"]), None)
        self.map = MAP
        if self.end not in snaps:
            raise WindowError(f"no snapshot at tick {self.end}")
        self.checks = {t: self._town(s) for t, s in sorted(snaps.items())}
        end = self.checks[self.end]
        self.gold, self.people = end["gold"], end["people"]
        # The army figure at the end (the agent's `army`, in every snapshot with `policy army on`;
        # None without): {"post", "post_id", "posts", "idle", "people", "gold", "price", "price_table",
        # "troops", "on_way", "cap", "archers", "last"}.
        self.army = snaps[self.end].get("army")
        # The wealth figure at the end (the agent's `wealth`, in every snapshot with `policy wealth
        # on`; None without): {"goods": his goods at the game's selling prices, in gold, "gold"}.
        self.wealth = snaps[self.end].get("wealth")
        self.stock = end["stock"]
        self.buildings = snaps[self.end].get("buildings", [])
        # Each building's workers over the game (the agent's `works`): [kind, x, y, good, delivered,
        # trips, first tick, last tick, input, taken, looks, walking, waiting, tiles].
        self.works = snaps[self.end].get("works", [])
        self.ledger = end.get("ledger", {})
        # Every building's state at the end (the agent's `detail`): [kind, x, y, workers, missing, working,
        # progress, asleep, waiting, drink, crop, phase, delivered, trips, {good: held}].
        self.detail = snaps[self.end].get("detail", [])
        # Fingerprints of the game's state every 200 ticks (the agent's `prints`): [tick, goods,
        # buildings, units, raw]. Two plays are the same game when all rows match (`differs`).
        self.prints = snaps[self.end].get("prints", [])
        # The same two tables at every checkpoint, for whoever learns from the whole game.
        # (workers: every unit of ours then: place, where it walks to, what it carries, its workplace;
        # legs: per building, how the looks at its workers split: walking, loaded, waiting, at a store.)
        self.frames = {t: {k: s[k] for k in ("works", "detail", "workers", "legs", "economy", "campfire", "things", "nature") if k in s}
                       for t, s in sorted(snaps.items())}
        # Once a game: when each building was ordered, placed, staffed and first delivered; the
        # map's events that ran; the market's prices and the tax table (atlas/mechanics/economy_data.md).
        self.once = {k: snaps[self.end][k] for k in ("timeline", "events", "prices", "taxes", "traffic") if k in snaps[self.end]}
        # Why each refused step was refused (which goods were short and by how much, or the game's
        # placement reason), and what each wait and rule saw: by position in the results.
        self.whys = [[r["tick"], r["cmd"], r.get("why")] for r in results if not r["ok"] and r.get("why")]
        self.saws = [[r["tick"], r["cmd"], r.get("lane"), r.get("rule")] + [(r.get("reply") or {}).get(k) for k in ("saw", "first", "min", "max")]
                     for r in results if r["ok"] and isinstance(r.get("reply"), dict) and "saw" in r["reply"]]
        self.legs = snaps[self.end].get("legs", [])
        rules = set(RULES)
        steps = [r for r in results if not r["cmd"].startswith(("snapshot", "speed")) and r["cmd"] not in rules
                 and not ("rule" in r and r["tick"] > self.end)]     # (a plan's rules go on firing after the end)
        # What ran, with its tick: [tick, cmd, ok, lane or None, error or None].
        self.trace = [[r["tick"], r["cmd"], bool(r["ok"]), r.get("lane"), None if r["ok"] else r.get("error")]
                      for r in steps]
        self.failed = sum(1 for s in self.trace if not s[2])
        # What the plan's repeating rules did: [tick, rule, firing, cmd, ok] (also in the trace, with no
        # lane; a firing's condition is its "wait ..." line, which `timed_plan` leaves out like a lane's).
        self.rule_steps = [[r["tick"], r["rule"], r.get("fire"), r["cmd"], bool(r["ok"])] for r in steps if "rule" in r]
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
        # "ledger": each good by cause so far (start, made, bought, sold, built, used): the agent's account.
        return {"gold": st["gold"], "people": st["people"], "housing": st["housing"], "stock": st["stock"], "idle": idle,
                "ledger": snap.get("ledger") or {}, "work_speed": pop.get("work_speed"), "army": snap.get("army"),
                "wealth": snap.get("wealth"),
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
                "end": {"tick": self.end, "gold": self.gold, "people": self.people, "stock": self.stock},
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


class Window:
    """One game window: plays one plan at a time."""

    def __init__(self, pid, seed=SEED, raw=None):
        self.pid, self.seed, self.raw = pid, seed, raw or PRESET["raw"]
        self.clean = False      # not known to have finished its last game
        self.turbo = False      # the ticks-per-frame cap is not raised yet
        self.dead = False       # the game closed
        # For finding where the rare non-repeating results come from (review: recommendation 3):
        # games this window played for us, whether this game came right after a wash, and the
        # plan (key) it played before this one.
        self.played, self.washed, self.last = 0, False, None

    def a(self, cmd, timeout=180):
        r = man.call(f"agent {self.pid} {cmd}", timeout)
        if not r.get("ok") and ("closed" in str(r.get("error")) or "not one this manager launched" in str(r.get("error"))):
            self.dead = True        # the game is gone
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
        """To the lobby with the benchmark's settings. Before every game: a game restarted from
        inside another starts with slightly different hidden state (building stamps differ), so
        every game goes the one way, the referee's (bench.prepare) and the replay player's."""
        self.a("quit")
        self.a("lobby")
        if self.a(f"setup raw {self.raw}")["raw"] != self.raw:
            raise WindowError("the preset did not load")

    def wash(self):
        """Run an empty game to its end before the first real one.

        Measured: the game that follows one abandoned mid-way (a stopped search, a failed plan)
        comes out different from the same plan anywhere else, and differently each time; so does
        the first game after the agent is loaded into a window (a new window, or `manager build`):
        9 of 11 windows gave a slightly different result for a known plan right after a reload,
        and the same window gave the logged result three times in a row from its second game on.
        The game after one that ran to its end is right. Going through the lobby, clearing the
        plan or slowing down first does not help. Why is not known."""
        self.play({"lanes": [], "timed": []})

    def play(self, genome, dense=False, speed=100_000, end=None):
        """Play one plan from tick 0; the Result. `dense`: record the town every 200 ticks."""
        end = end or END        # (a stage of the staged search plays to an earlier tick)
        washed = not self.clean
        if washed:
            self.clean = True
            self.wash()
        self.clean = False      # until this game has run to its end
        t0 = time.time()
        self.prepare()
        if not self.turbo:
            now = self.a(f"peek i32 {FRAME_TICKS_AT}")["values"][0]
            if now not in (FRAME_TICKS_GAME, FRAME_TICKS):      # only ever swap the two known values
                raise WindowError(f"window {self.pid}: unexpected ticks-per-frame value {now}: not version 1.1?")
            self.a(f"poke i32 {FRAME_TICKS_AT} {FRAME_TICKS}")
            self.turbo = True
        self.a(f"seed {self.seed}")
        self.a("plan clear")
        every = 200 if dense else CHECK_EVERY
        cmds = [f"at 1 speed {speed}"] + [f"at 1 {r}" for r in RULES] + G.commands(genome)
        cmds += [f"at {t} snapshot buildings works detail workers economy campfire things nature" for t in range(every, end, every)]
        global MAP_WANTED
        if MAP_WANTED:          # the map's layers (atlas/mechanics/map_data.md): the same every game, so once a process
            MAP_WANTED = False
            cmds.append("at 2 snapshot map")
        cmds += [f"at {end} snapshot buildings works detail workers economy campfire things nature traffic timeline events prices taxes prints",
                 f"at {end + 1} speed 20"]
        self.many(cmds)
        self.a("restart nowait")
        deadline = time.time() + 600
        # (A timed building that cannot be paid for waits for its cost, so some may still be
        # pending when the game is over: the game is done when nothing is due up to its end.)
        while (lambda st: st["pending"] and (not st.get("next") or st["next"][0][0] <= end + 1))(self.a("plan", timeout=30)):
            if time.time() > deadline:
                raise WindowError(f"window {self.pid}: the game did not reach tick {end} in 10 minutes")
            time.sleep(0.15)
        results = self.a("results 0 10000000")["results"]
        self.clean = True
        res = Result(genome, results, round(time.time() - t0, 1), self.pid, self.seed, end)
        self.played += 1
        res.win = {"nth": self.played, "wash": washed, "prev": self.last}
        self.last = G.key(genome)
        return res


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
        self.replacing = 0      # dead windows being replaced right now

    def take(self, patience=1800):
        """A free window. Raises NoWindows when none is left (all died and none is being replaced)
        or none came free for `patience` seconds, instead of waiting for ever."""
        end = time.time() + patience
        while True:
            try:
                return self.free.get(timeout=5)
            except queue.Empty:
                with self.lock:
                    gone = not self.windows and not self.replacing
                if gone:
                    raise NoWindows("every game window is gone")
                if time.time() > end:
                    raise NoWindows(f"no game window came free in {patience} s")

    def evaluate(self, genome, dense=False, end=None):
        last = None
        for _ in range(self.retries + 1):
            w = self.take()
            try:
                r = w.play(genome, dense=dense, end=end)
                with self.lock:
                    self.games += 1
                return r
            except (WindowError, man.ManagerDown) as e:
                last = e
                time.sleep(1)
            finally:
                if w.dead:
                    try:
                        self.replace(w)
                    except Exception as e:      # (never hide the game's own error behind this one)
                        print(f"  replacing window {w.pid} failed: {str(e)[:160]}", flush=True)
                else:
                    self.free.put(w)
        raise WindowError(f"could not play the plan: {last}")

    def replace(self, w):
        """A game window closed (a crash): open another in its place, so a long run keeps its size.
        The dead one leaves the pool's list either way (the run counts live windows from it)."""
        with self.lock:
            if w in self.windows:
                self.windows.remove(w)
            self.replacing += 1
        try:
            with ROLES:
                try:
                    role = json.loads((man.QUEUE / "roles.json").read_text()).get(str(w.pid))
                except (OSError, ValueError):
                    role = None
                man.set_role([w.pid], None)
            try:
                r = man.call("launch 1", timeout=300)
                pid = r["launched"][0]["pid"]
            except Exception as e:
                print(f"  window {w.pid} is gone and could not be replaced ({str(e)[:100]}): {self.alive()} left", flush=True)
                return
            set_role([pid], role or "training")
            new = Window(pid, w.seed, w.raw)
            with self.lock:
                self.windows.append(new)
            self.free.put(new)
            print(f"  window {w.pid} is gone: opened {pid} in its place", flush=True)
        finally:
            with self.lock:
                self.replacing -= 1

    def alive(self):
        """Game windows still open."""
        with self.lock:
            return sum(not w.dead for w in self.windows)

    def submit(self, genome, dense=False, end=None):
        """A future of the Result (`end`: play to this tick only)."""
        return self.exec.submit(self.evaluate, genome, dense, end)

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
