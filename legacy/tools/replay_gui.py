"""Replay player: watch a recorded game play again in a game window.

    pythonw tools\\replay_gui.py          (or double-click tools\\replay-gui.cmd)

Pick a replay (a .json in the replays folder, written by `play_replay.py --export`), choose a
speed and press Play. With no game window open it opens one itself (and starts the manager if it
is not running); with several, it plays in the one picked in the list. The game is set up with the replay's
settings and seed, the recorded commands run on their own ticks, and at the end the town is
compared with the recorded one.

It talks to shcman (tools\\shcman.py), which must be running: the same request files every other
client uses. Only the standard library is needed.
"""
import ctypes
import json
import os
import queue
import subprocess
import threading
import time
import tkinter as tk
import uuid
from ctypes import wintypes
from pathlib import Path
from tkinter import filedialog, ttk

REPO = Path(__file__).resolve().parent.parent
REPLAYS = REPO / "replays"
QUEUE = Path(os.environ.get("TEMP", ".")) / "shcman"
SPEEDS = [20, 30, 40, 50, 60, 70, 80, 90]
MAX_SPEED = 100_000
BATCH = 200            # commands per request file
SETTINGS = Path(os.environ.get("APPDATA", str(Path.home()))) / "shc-replay-player.json"


def load_settings():
    try:
        return json.loads(SETTINGS.read_text())
    except (OSError, ValueError):
        return {}


class ManagerDown(RuntimeError):
    pass


def manager_up(max_age=5.0):
    try:
        return time.time() - json.loads((QUEUE / "alive.json").read_text())["time"] < max_age
    except (OSError, ValueError, KeyError):
        return False


def send(cmds, timeout=120):
    """Send commands to shcman in one request; return their replies."""
    if not manager_up():
        raise ManagerDown("the game manager (shcman) is not running")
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
        time.sleep(0.005)
    raise ManagerDown(f"no answer from the game manager in {timeout} s")


def call(cmd, timeout=120):
    return send([cmd], timeout)[0]


def window_of(pid):
    """The visible top-level window of a process, or None."""
    user32 = ctypes.windll.user32
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd) and user32.GetWindowTextLengthW(hwnd):
            found.append(hwnd)
        return True

    user32.EnumWindows(each, 0)
    return found[0] if found else None


def show_window(pid):
    """A minimised game does not run: restore it and bring it to the front."""
    hwnd = window_of(pid)
    if hwnd:
        user32 = ctypes.windll.user32
        if user32.IsIconic(hwnd):
            user32.ShowWindow(hwnd, 9)      # SW_RESTORE
        user32.SetForegroundWindow(hwnd)
    return bool(hwnd)


def num(n):
    return f"{n:,}" if isinstance(n, int) else "–"


class Player:
    def __init__(self, root):
        self.root = root
        root.title("Stronghold Crusader replay player")
        root.minsize(720, 560)
        self.jobs = queue.Queue()
        self.replay = None          # the loaded replay file
        self.replays = []           # paths shown in the list
        self.games = []             # shcman's game windows
        self.playing = None         # pid of the window a replay runs in
        self.live = []              # (tick, gold) seen while playing
        self.busy = False
        speed = load_settings().get("speed", 90)
        self.speed = tk.IntVar(value=speed if isinstance(speed, int) and 20 <= speed <= MAX_SPEED else 90)
        self.speed_text = tk.StringVar(value=str(self.speed.get()))
        self.status = tk.StringVar(value="")
        self.build()
        threading.Thread(target=self.worker, daemon=True).start()
        self.load_replays()
        self.tick()

    # ---- layout ----
    def build(self):
        pad = {"padx": 10, "pady": 6}
        top = ttk.Frame(self.root)
        top.pack(fill="x", **pad)
        top.columnconfigure(0, weight=3)
        top.columnconfigure(1, weight=2)

        left = ttk.LabelFrame(top, text="Replay")
        left.grid(row=0, column=0, sticky="nsew", padx=(0, 6))
        self.replay_list = tk.Listbox(left, height=5, exportselection=False, activestyle="none")
        self.replay_list.pack(fill="both", expand=True, padx=8, pady=(6, 2))
        self.replay_list.bind("<<ListboxSelect>>", lambda e: self.pick_replay())
        row = ttk.Frame(left)
        row.pack(fill="x", padx=8, pady=(2, 6))
        ttk.Button(row, text="Open file…", command=self.open_file).pack(side="left")
        ttk.Button(row, text="Refresh", command=self.load_replays).pack(side="left", padx=6)
        self.replay_info = ttk.Label(left, text="", foreground="#555", justify="left")
        self.replay_info.pack(fill="x", padx=8, pady=(0, 6))

        right = ttk.LabelFrame(top, text="Game window")
        right.grid(row=0, column=1, sticky="nsew")
        self.game_list = tk.Listbox(right, height=5, exportselection=False, activestyle="none")
        self.game_list.pack(fill="both", expand=True, padx=8, pady=(6, 2))
        row = ttk.Frame(right)
        row.pack(fill="x", padx=8, pady=(2, 6))
        self.new_btn = ttk.Button(row, text="New window", command=self.new_window)
        self.new_btn.pack(side="left")
        self.close_btn = ttk.Button(row, text="Close window", command=self.close_window)
        self.close_btn.pack(side="left", padx=6)
        self.manager_btn = ttk.Button(row, text="Start manager", command=self.start_manager)
        self.manager_info = ttk.Label(right, text="", foreground="#555")
        self.manager_info.pack(fill="x", padx=8, pady=(0, 6))

        controls = ttk.Frame(self.root)
        controls.pack(fill="x", **pad)
        ttk.Label(controls, text="Speed").pack(side="left")
        # Any speed from 20 to 100,000 (the game's own keys stop at 90): type it and press Enter,
        # or use a preset. It is remembered for next time.
        box = ttk.Spinbox(controls, from_=20, to=MAX_SPEED, increment=10, width=8, textvariable=self.speed_text,
                          command=self.speed_typed)
        box.pack(side="left", padx=(6, 10))
        box.bind("<Return>", lambda e: self.speed_typed())
        box.bind("<FocusOut>", lambda e: self.speed_typed())
        for s in SPEEDS + [MAX_SPEED]:
            ttk.Radiobutton(controls, text="Max" if s == MAX_SPEED else str(s), value=s, variable=self.speed,
                            command=self.set_speed).pack(side="left", padx=3)
        self.stop_btn = ttk.Button(controls, text="Stop", command=self.stop, state="disabled")
        self.stop_btn.pack(side="right")
        self.play_btn = ttk.Button(controls, text="▶  Play", command=self.play)
        self.play_btn.pack(side="right", padx=6)

        self.bar = ttk.Progressbar(self.root, maximum=1000)
        self.bar.pack(fill="x", padx=10)

        nums = ttk.Frame(self.root)
        nums.pack(fill="x", **pad)
        self.cells = {}
        for i, (key, title) in enumerate([("tick", "Tick"), ("gold", "Gold"), ("people", "People")]):
            f = ttk.Frame(nums)
            f.grid(row=0, column=i, sticky="w", padx=(0, 40))
            ttk.Label(f, text=title, foreground="#555").pack(anchor="w")
            v = ttk.Label(f, text="–", font=("Segoe UI", 16, "bold"))
            v.pack(anchor="w")
            r = ttk.Label(f, text="", foreground="#555")
            r.pack(anchor="w")
            self.cells[key] = (v, r)

        self.chart = tk.Canvas(self.root, height=170, background="white", highlightthickness=1,
                               highlightbackground="#ccc")
        self.chart.pack(fill="both", expand=True, padx=10, pady=(0, 6))
        self.chart.bind("<Configure>", lambda e: self.draw())

        ttk.Label(self.root, textvariable=self.status, anchor="w").pack(fill="x", padx=10, pady=(0, 8))

    # ---- background work: one thread talks to the manager, in order ----
    def worker(self):
        while True:
            fn, done = self.jobs.get()
            try:
                out, err = fn(), None
            except Exception as e:          # shown to the user, never fatal
                out, err = None, str(e)
            if done:
                self.root.after(0, done, out, err)

    def run(self, fn, done=None):
        self.jobs.put((fn, done))

    # ---- replays ----
    def load_replays(self):
        REPLAYS.mkdir(exist_ok=True)
        keep = self.replay["path"] if self.replay else None
        self.replays = sorted(REPLAYS.glob("*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
        if keep and keep not in self.replays:
            self.replays.insert(0, keep)
        self.replay_list.delete(0, "end")
        for p in self.replays:
            try:
                title = json.loads(p.read_text()).get("title") or p.stem
            except (OSError, ValueError):
                title = p.stem + "  (cannot read)"
            self.replay_list.insert("end", "  " + title)
        if self.replays:
            i = self.replays.index(keep) if keep in self.replays else 0
            self.replay_list.selection_set(i)
            self.pick_replay()
        else:
            self.replay_info.config(text=f"No replays in {REPLAYS}")

    def open_file(self):
        path = filedialog.askopenfilename(initialdir=str(REPLAYS), filetypes=[("Replay", "*.json")])
        if path:
            self.replay = {"path": Path(path)}
            self.load_replays()

    def pick_replay(self):
        sel = self.replay_list.curselection()
        if not sel or self.playing:
            return
        path = self.replays[sel[0]]
        try:
            r = json.loads(path.read_text())
            r["steps"], r["end"], r["raw"], r["seed"]
        except (OSError, ValueError, KeyError) as e:
            self.replay = None
            self.replay_info.config(text=f"Not a replay file: {e}")
            return
        r["path"] = path
        self.replay, self.live = r, []
        end = r["end"]
        self.replay_info.config(text=f"{r.get('map', '')} · {' vs '.join(r.get('players', []))} · seed {r['seed']}\n"
                                     f"{len(r['steps'])} commands · ends at tick {end['tick']:,} with "
                                     f"{end['gold']:,} gold, {end['people']:,} people")
        self.draw()

    # ---- game windows ----
    def tick(self):
        """Every half second: the manager, the windows, and the game being played."""
        if not self.busy:
            self.busy = True
            self.run(self.poll, self.polled)
        self.root.after(500, self.tick)

    def poll(self):
        if not manager_up():
            return None
        games = call("games", timeout=10).get("games", [])
        state = None
        if self.playing and any(g["pid"] == self.playing for g in games):
            state = call(f"agent {self.playing} state", timeout=10)
        return games, state

    def polled(self, out, err):
        self.busy = False
        if out is None:
            self.games = []
            self.game_list.delete(0, "end")
            self.manager_info.config(text=err or "The game manager is not running.")
            self.manager_btn.pack(side="left")
            return
        self.manager_btn.pack_forget()
        games, state = out
        if [g["pid"] for g in games] != [g["pid"] for g in self.games] or \
                [self.describe(g) for g in games] != [self.describe(g) for g in self.games]:
            sel = self.selected_pid()
            self.game_list.delete(0, "end")
            for g in games:
                self.game_list.insert("end", "  " + self.describe(g))
            pids = [g["pid"] for g in games]
            if pids:
                self.game_list.selection_set(pids.index(sel) if sel in pids else 0)
        self.games = games
        self.manager_info.config(text="" if games else "No game window: Play opens one.")
        if self.playing:
            if not any(g["pid"] == self.playing for g in games):
                self.finish("The game window closed.")
            elif state and state.get("ok"):
                self.progress(state)

    @staticmethod
    def describe(g):
        if not g.get("running"):
            return f"window {g['pid']} – not running"
        if g.get("at_menu"):
            return f"window {g['pid']} – at the menu"
        return f"window {g['pid']} – in a game"

    def selected_pid(self):
        sel = self.game_list.curselection()
        return self.games[sel[0]]["pid"] if sel and sel[0] < len(self.games) else None

    def new_window(self):
        self.status.set("Opening a new game window (about 20 seconds)…")
        self.new_btn.config(state="disabled")

        def done(out, err):
            self.new_btn.config(state="normal")
            self.status.set(err or ("New window ready." if out.get("ok") else out.get("error", "could not open a window")))
        self.run(lambda: call("launch 1", timeout=180), done)

    def close_window(self):
        pid = self.selected_pid()
        if pid is None:
            return
        if pid == self.playing:
            self.finish("Stopped: the window was closed.")
        self.run(lambda: call(f"kill {pid}", timeout=60), lambda out, err: self.status.set(err or "Window closed."))

    @staticmethod
    def launch_manager():
        subprocess.Popen(["cmd", "/c", "start", "shcman", "/min", str(REPO / "tools" / "shcman-loop.cmd")],
                         creationflags=0x08000000)

    def start_manager(self):
        self.launch_manager()
        self.manager_info.config(text="Starting the game manager…")

    # ---- playing ----
    def play(self):
        r = self.replay
        if r is None:
            return self.status.set("Pick a replay first.")
        chosen = self.selected_pid()
        self.speed_typed()          # a speed typed but not entered yet
        speed = self.speed.get()
        end = r["end"]["tick"]
        self.play_btn.config(state="disabled")
        self.status.set("Setting up the game…" if chosen else "Opening a game window (about 20 seconds)…")
        self.live = []

        def start():
            pid = chosen
            if pid is None:
                # No window: start the manager if it is down, and open one.
                if not manager_up():
                    self.launch_manager()
                    t0 = time.time()
                    while not manager_up():
                        if time.time() - t0 > 60:
                            raise ManagerDown("the game manager did not start")
                        time.sleep(0.5)
                games = call("games", timeout=10).get("games", [])
                ready = [g["pid"] for g in games if g.get("running")]
                if ready:
                    pid = ready[0]
                else:
                    out = call("launch 1", timeout=180)
                    if not out.get("ok") or not out.get("launched"):
                        raise RuntimeError(out.get("error", "could not open a game window"))
                    pid = out["launched"][0]["pid"]
            self.root.after(0, self.status.set, "Setting up the game…")
            show_window(pid)

            def agent(cmd):
                out = call(f"agent {pid} {cmd}")
                if not out.get("ok"):
                    raise RuntimeError(f"{cmd.split()[0]}: {out.get('error', out)}")
                return out
            agent("quit")
            agent("lobby")
            if agent(f"setup raw {r['raw']}").get("raw") != r["raw"]:
                raise RuntimeError("the replay's game settings did not load")
            agent(f"seed {r['seed']}")
            agent("plan clear")
            plan = [f"at 1 speed {speed}"] + [f"at {s['tick']} {s['cmd']}" for s in r["steps"]]
            plan += [f"at {end + k} snapshot" for k in range(3)]
            for i in range(0, len(plan), BATCH):
                for cmd, out in zip(plan[i:i + BATCH], send([f"agent {pid} {c}" for c in plan[i:i + BATCH]])):
                    if not out.get("ok"):
                        raise RuntimeError(f"cannot plan {cmd!r}: {out.get('error', out)}")
            agent("restart nowait")
            return pid

        def done(out, err):
            if err:
                self.play_btn.config(state="normal")
                self.status.set(f"Could not start: {err}  (if the window is stuck, close it and open a new one)")
                return
            self.playing = out
            self.stop_btn.config(state="normal")
            self.status.set("Playing…")
        self.run(start, done)

    def speed_typed(self):
        try:
            v = max(20, min(MAX_SPEED, int(self.speed_text.get().replace(",", "").strip())))
        except ValueError:
            v = self.speed.get()
        if v != self.speed.get():
            self.speed.set(v)
            self.set_speed()
        self.speed_text.set(str(v))

    def set_speed(self):
        self.speed_text.set(str(self.speed.get()))
        try:
            SETTINGS.write_text(json.dumps({**load_settings(), "speed": self.speed.get()}))
        except OSError:
            pass
        if self.playing:
            pid, s = self.playing, self.speed.get()
            self.run(lambda: call(f"agent {pid} speed {s}", timeout=10))

    def stop(self):
        pid = self.playing
        if pid is None:
            return
        self.finish("Stopped.")
        self.run(lambda: send([f"agent {pid} plan clear", f"agent {pid} quit"], timeout=30))

    def finish(self, text):
        self.playing = None
        self.play_btn.config(state="normal")
        self.stop_btn.config(state="disabled")
        self.status.set(text)

    def recorded(self, tick):
        """The recorded (gold, people) at the last recorded tick up to `tick`."""
        best = None
        for t, gold, people in self.replay.get("town", []):
            if t > tick:
                break
            best = (gold, people)
        return best

    def progress(self, state):
        r, tick = self.replay, state.get("tick") or 0
        end = r["end"]["tick"]
        self.bar["value"] = min(1000, 1000 * tick / max(end, 1))
        rec = self.recorded(tick)
        self.cells["tick"][0].config(text=num(min(tick, end)))
        self.cells["tick"][1].config(text=f"of {end:,}")
        self.cells["gold"][0].config(text=num(state.get("gold")))
        self.cells["gold"][1].config(text=f"recorded {rec[0]:,}" if rec else "")
        self.cells["people"][0].config(text=num(state.get("people")))
        self.cells["people"][1].config(text=f"recorded {rec[1]:,}" if rec else "")
        if tick <= end and isinstance(state.get("gold"), int):
            self.live.append((tick, state["gold"]))
            self.draw()
        if tick >= end + 3:
            pid = self.playing
            self.finish("Checking the result…")
            if self.speed.get() > 90:       # the game goes on: at a speed one can play at
                self.run(lambda: call(f"agent {pid} speed 50", timeout=10))
            self.run(lambda: call(f"agent {pid} results 0 1000000", timeout=30), self.verdict)

    def verdict(self, out, err):
        if err or not out or not out.get("ok"):
            return self.status.set(f"Replay finished; the result could not be read ({err or out}).")
        want = self.replay["end"]
        res = out.get("results", [])
        failed = [x for x in res if not x.get("ok")]
        towns = [x["reply"]["state"] for x in res if x.get("cmd") == "snapshot" and x.get("ok")]
        # The recorder may read a value up to 2 ticks after its tick: any of the three may match.
        same = any(t["gold"] == want["gold"] and t["people"] == want["people"] and
                   all(t["stock"].get(k) == v for k, v in want.get("stock", {}).items()) for t in towns)
        got = towns[0] if towns else {}
        if got:     # show the town at the end tick, not wherever the game has run on to
            self.cells["gold"][0].config(text=num(want["gold"] if same else got.get("gold")))
            self.cells["people"][0].config(text=num(want["people"] if same else got.get("people")))
        if same and not failed:
            text = f"✔ Exact replay: {want['gold']:,} gold and {want['people']:,} people at tick {want['tick']:,}, as recorded."
        elif same:
            text = f"Same result as recorded, but {len(failed)} commands failed."
        else:
            text = (f"✘ Differs from the recording: {num(got.get('gold'))} gold, {num(got.get('people'))} people "
                    f"(recorded {want['gold']:,} and {want['people']:,}); {len(failed)} commands failed.")
        self.status.set(text + "  The game goes on: you can take over.")

    # ---- chart: recorded gold (grey) and this run's gold (blue) ----
    def draw(self):
        c = self.chart
        c.delete("all")
        r = self.replay
        if not r or not r.get("town"):
            return
        w, h, m = c.winfo_width(), c.winfo_height(), 28
        end = r["end"]["tick"]
        top = max(max(g for _, g, _ in r["town"]), max((g for _, g in self.live), default=0), 1)

        def xy(t, g):
            return m + (w - 2 * m) * t / end, h - m + (2 * m - h) * g / top + 8

        c.create_line(m, h - m + 8, w - m, h - m + 8, fill="#ccc")
        c.create_text(m, 12, text=f"Gold (top {top:,})", anchor="w", fill="#555")
        c.create_text(w - m, 12, text="recorded ―   this run ―", anchor="e", fill="#555")
        pts = [v for t, g, _ in r["town"] for v in xy(t, g)]
        if len(pts) >= 4:
            c.create_line(*pts, fill="#b0b0b0", width=4)
        pts = [v for t, g in self.live for v in xy(t, g)]
        if len(pts) >= 4:
            c.create_line(*pts, fill="#1f6feb", width=2)


def main():
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(1)     # sharp text on scaled displays
    except (AttributeError, OSError):
        pass
    root = tk.Tk()
    try:
        ttk.Style().theme_use("vista")
    except tk.TclError:
        pass
    Player(root)
    root.mainloop()


if __name__ == "__main__":
    main()
