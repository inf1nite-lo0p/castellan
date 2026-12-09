"""Console (the older Python one; the Rust app in console\\ replaced it): every Stronghold Crusader window, live, in one window.

    pythonw tools\\console_legacy.py            (or double-click tools\\console.cmd)
    python  tools\\console_legacy.py --check    (print what it finds and exit: a self-test)
    options: --per N (start with N cameras per page), --zoom (start with the first camera large)

Each game window is shown as a live picture drawn by Windows itself (a DWM thumbnail: the same thing
as the taskbar preview), so it costs the games nothing and works when they are behind other windows.
A minimised game shows no live picture: Windows does not draw minimised windows.

Above each picture, two lines: how far the game is (% of 24,000 ticks), gold, people/housing,
popularity (and its change per month), tick, process id, CPU core; then tax, rations, food and the
goods in store. What does not fit above a small picture is cut from the end (from the game manager,
shcman, when it is running; the pictures work without it). The console is watch-only: the pictures are
drawn by Windows, they are not the game windows, so clicks and keys on the console never reach a game
and the console never brings a game to the front. It follows games opening and closing by itself.

Mouse, on the console only: click a camera to see it large with the others in a strip beside it (click
it again to go back, Esc for the full grid); drag a camera onto another to swap their places; the mouse
wheel changes the number of cameras per row in the grid, or the large camera's size; drag the bar
between the large camera and the strip to resize; resize the window and everything scales.

The middle mouse button moves a game's map: drag on a camera to pan it, double-click to go back to
the keep. The game's own minimap works on the camera too: click or drag on it (left or middle
button) and that game's map goes there, as in the game. "No edge scrolling in the games" (on by default) stops the games' maps from sliding away
because the mouse is outside their window; closing the console turns edge scrolling back on. Both act
on the game's view only, which is not part of the game (measured: the same game with the view left
alone and with it moved ends identically). Everything else on the console stays watch-only.

Replays: the second row lists the saved games in the repo's replays folder, newest first (the
trainer keeps its best plan there as bot-NAME.json). Play runs the chosen one in a window that is
not training, at the speed you set, and shows that camera large. This is the one thing on the console
that starts a game.

Layouts (the "Show" buttons): All, or 1, 2, 3, 4 or 6 cameras per page. With pages, the slider and
the left/right arrow keys move through them (1 per page is a gallery), and "Auto-cycle" turns the
page every few seconds by itself (zoomed: it steps the large camera through the games).

"Keep the game windows behind this console" (on by default; --no-hide starts with it off) moves them
right behind the console, so only the console is in view. They are not minimised and not moved off the
screen on purpose: this game draws only the part of its window that is not covered, so a game under
another program's window, minimised or off-screen runs on but its picture here stops. Behind the
console it keeps drawing, because the console is a layered window, which Windows does not count as cover.
Keep the console at least as large as a game window (1024x768) or the games show around its edges.
Untick it or close the console and they come back where they were.
"""
import ctypes
import json
import os
import sys
import threading
import time
import tkinter as tk
import tkinter.font as tkfont
from tkinter import ttk
import uuid
from ctypes import wintypes
from pathlib import Path

QUEUE = Path(os.environ.get("TEMP", ".")) / "shcman"
EXE = "stronghold crusader.exe"
STRIP = 40              # height of the two text lines above each picture
GAP = 6
BG, FG, DIM = "#14161a", "#e6e6e6", "#8a8f98"

user32, dwm, kernel32 = ctypes.windll.user32, ctypes.windll.dwmapi, ctypes.windll.kernel32


class RECT(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long), ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


class SIZE(ctypes.Structure):
    _fields_ = [("cx", ctypes.c_long), ("cy", ctypes.c_long)]


class THUMB(ctypes.Structure):
    _fields_ = [("dwFlags", wintypes.DWORD), ("rcDestination", RECT), ("rcSource", RECT),
                ("opacity", ctypes.c_ubyte), ("fVisible", wintypes.BOOL), ("fSourceClientAreaOnly", wintypes.BOOL)]


dwm.DwmRegisterThumbnail.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.POINTER(wintypes.HANDLE)]
dwm.DwmUnregisterThumbnail.argtypes = [wintypes.HANDLE]
dwm.DwmUpdateThumbnailProperties.argtypes = [wintypes.HANDLE, ctypes.POINTER(THUMB)]
dwm.DwmQueryThumbnailSourceSize.argtypes = [wintypes.HANDLE, ctypes.POINTER(SIZE)]
kernel32.OpenProcess.restype = wintypes.HANDLE
kernel32.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR,
                                                ctypes.POINTER(wintypes.DWORD)]
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]


kernel32.WriteProcessMemory.argtypes = [wintypes.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t,
                                        ctypes.POINTER(ctypes.c_size_t)]


def write_view(handle, x, y):
    """The view and its two fine offsets: four numbers next to each other, written at once."""
    buf = (ctypes.c_int32 * 4)(x, y, 150 + (x & 31), 16 + (y & 15))
    n = ctypes.c_size_t()
    kernel32.WriteProcessMemory(handle, VIEW_X, ctypes.byref(buf), 16, ctypes.byref(n))


kernel32.ReadProcessMemory.argtypes = [wintypes.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t,
                                       ctypes.POINTER(ctypes.c_size_t)]
gdi32 = ctypes.windll.gdi32
user32.GetDC.restype = wintypes.HDC
user32.GetDC.argtypes = [wintypes.HWND]
user32.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]
user32.PrintWindow.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]
gdi32.CreateCompatibleDC.restype = wintypes.HDC
gdi32.CreateCompatibleDC.argtypes = [wintypes.HDC]
gdi32.CreateCompatibleBitmap.restype = wintypes.HBITMAP
gdi32.CreateCompatibleBitmap.argtypes = [wintypes.HDC, ctypes.c_int, ctypes.c_int]
gdi32.SelectObject.argtypes = [wintypes.HDC, wintypes.HANDLE]
gdi32.DeleteObject.argtypes = [wintypes.HANDLE]
gdi32.DeleteDC.argtypes = [wintypes.HDC]
gdi32.GetDIBits.argtypes = [wintypes.HDC, wintypes.HBITMAP, wintypes.UINT, wintypes.UINT, ctypes.c_void_p,
                            ctypes.c_void_p, wintypes.UINT]
# The game's minimap at 1024x768: its inside, and what one minimap pixel is in view pixels (the white
# rectangle is 33x42 for a view of 37 columns of 32 px and 84 rows of 8 px). The minimap shows the
# surroundings and re-centres as the view moves, so a point on it has no fixed place on the map:
# what is fixed is the distance from the white rectangle (the view) to the point.
MINIMAP = (683, 632, 812, 752)
MINIMAP_SCALE = (36, 16)


def read_view(handle):
    buf, n = (ctypes.c_int32 * 2)(), ctypes.c_size_t()
    ok = kernel32.ReadProcessMemory(handle, VIEW_X, ctypes.byref(buf), 8, ctypes.byref(n))
    return (buf[0], buf[1]) if ok else None


def view_rectangle(hwnd):
    """The centre of the white view rectangle on the game's minimap, in game pixels, from a picture
    of the game window (PrintWindow: only that window, also when it is covered)."""
    w, h = 1024, 768
    sdc = user32.GetDC(hwnd)
    mdc = gdi32.CreateCompatibleDC(sdc)
    bmp = gdi32.CreateCompatibleBitmap(sdc, w, h)
    old = gdi32.SelectObject(mdc, bmp)
    try:
        user32.PrintWindow(hwnd, mdc, 1 | 2)        # client area, full content
        import struct
        info = struct.pack("<IiiHHIIiiII", 40, w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
        buf = ctypes.create_string_buffer(w * h * 4)
        gdi32.GetDIBits(mdc, bmp, 0, h, buf, info, 0)
    finally:
        gdi32.SelectObject(mdc, old)
        gdi32.DeleteObject(bmp)
        gdi32.DeleteDC(mdc)
        user32.ReleaseDC(hwnd, sdc)
    x0, y0, x1, y1 = MINIMAP
    raw = buf.raw
    xs, ys = [], []
    for y in range(y0, y1 + 1):
        row = raw[(y * w + x0) * 4:(y * w + x1 + 1) * 4]
        for i in range(0, len(row), 4):
            if row[i] > 235 and row[i + 1] > 235 and row[i + 2] > 235:
                xs.append(x0 + i // 4)
                ys.append(y)
    if len(xs) < 40:
        return None
    return (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2


def exe_of(pid):
    h = kernel32.OpenProcess(0x1000, False, pid)        # PROCESS_QUERY_LIMITED_INFORMATION
    if not h:
        return ""
    try:
        buf, n = ctypes.create_unicode_buffer(520), wintypes.DWORD(520)
        return buf.value if kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n)) else ""
    finally:
        kernel32.CloseHandle(h)


def game_windows():
    """{pid: hwnd} of every visible game window."""
    found = {}

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(hwnd, _):
        if user32.IsWindowVisible(hwnd) and user32.GetWindowTextLengthW(hwnd):
            pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value not in found and exe_of(pid.value).lower().endswith(EXE):
                found[pid.value] = hwnd
        return True

    user32.EnumWindows(each, 0)
    return found


# --- the game manager (optional: only for the text above each picture) ------------------------
def manager_up(max_age=5.0):
    try:
        return time.time() - json.loads((QUEUE / "alive.json").read_text())["time"] < max_age
    except (OSError, ValueError, KeyError):
        return False


def send(cmds, timeout=8):
    if not manager_up():
        return None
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
                time.sleep(0.005)
                continue
            res.unlink()
            return out["results"]
        time.sleep(0.02)
    return None


END = 24_000            # the benchmark game's length, for the progress figure
TAX = ["bribe 3", "bribe 2", "bribe 1", "none", "1", "2", "3", "4", "5", "6", "7", "8"]
RATIONS = ["none", "half", "normal", "extra", "double"]
# The game's map view (atlas/mechanics/view.md in the trainer's folder; Stronghold Crusader 1.1):
# x and y in pixels, two fine offsets that must follow them, the limits, and the two bytes that
# decide whether a cursor at the window's edge scrolls the map. Moving the view does not change the
# game: three identical games with the view left alone, edge scrolling off, and the view moved 46
# times ended in the same state, units and building stamps.
VIEW_X, VIEW_Y, FINE_X, FINE_Y = 0x9A9C90, 0x9A9C94, 0x9A9C98, 0x9A9C9C
VIEW_MIN, VIEW_MAX = (32, 16), (5344, 2536)
VIEW_HOME = (704, 2232)                 # where a game starts: centred on the keep (Aw-Lub, player 1)
EDGE_AT, EDGE_ON, EDGE_OFF = 0x467BE8, (0x7F, 0x06), (0xEB, 0x38)

REPLAYS = Path(__file__).resolve().parent.parent / "replays"
# Sort the cameras by one of these, highest first ("score" is the trainer's: gold and people as shares
# of the human reference game, multiplied; 100 is the human's result).
SORTS = [("score", "score"), ("gold", "gold"), ("people", "people"), ("progress", "progress")]
SORT_START = 1
HUMAN_GOLD, HUMAN_PEOPLE = 13017, 304
GROUPS = [("replay", "#6fb7ff"), ("training", "#7ee08a"), ("research", "#ffc861"), ("", FG)]    # role prefix, colour; in this order on the console


def roles():
    """{pid: role} from the file the trainer and the lab write (shcman's folder, roles.json)."""
    try:
        return {int(k): v for k, v in json.loads((QUEUE / "roles.json").read_text()).items()}
    except (OSError, ValueError):
        return {}


def set_role(pid, role):
    """Mark a window in roles.json (None clears it)."""
    try:
        d = json.loads((QUEUE / "roles.json").read_text())
    except (OSError, ValueError):
        d = {}
    if role:
        d[str(pid)] = role
    else:
        d.pop(str(pid), None)
    tmp = QUEUE / "roles-console.tmp"
    tmp.write_text(json.dumps(d))
    tmp.replace(QUEUE / "roles.json")


def group_of(role):
    return next(i for i, (name, _) in enumerate(GROUPS) if (role or "").startswith(name))


SCREENS = {14: "", 41: "main menu", 29: "end of game (stats)"}


class Console:
    def __init__(self, check=False):
        self.check = check
        self.root = tk.Tk()
        self.root.title("Stronghold Crusader: console")
        self.root.configure(bg=BG)
        self.root.geometry("1280x760")
        bar = tk.Frame(self.root, bg=BG)
        bar.pack(fill="x")
        self.hide = tk.BooleanVar(value="--no-hide" not in sys.argv)
        tk.Checkbutton(bar, text="Keep the game windows behind this console", variable=self.hide, command=self.apply_hide,
                       bg=BG, fg=FG, selectcolor=BG, activebackground=BG, activeforeground=FG,
                       font=("Segoe UI", 10)).pack(side="left", padx=6, pady=3)
        tk.Label(bar, text="Sort:", bg=BG, fg=DIM, font=("Segoe UI", 10)).pack(side="left", padx=(14, 2))
        self.sort = ttk.Combobox(bar, state="readonly", width=9, values=["as placed"] + [k for k, _ in SORTS])
        self.sort.current(SORT_START)
        self.sort.pack(side="left")
        self.sort.bind("<<ComboboxSelected>>", lambda e: self.resort())
        self.nums = {}          # pid -> {"score", "gold", "people", "progress"} of the game it is playing now
        tk.Label(bar, text="Show:", bg=BG, fg=DIM, font=("Segoe UI", 10)).pack(side="left", padx=(14, 2))
        self.per = tk.IntVar(value=0)       # cameras per page; 0 = all of them
        for text, n in (("All", 0), ("1", 1), ("2", 2), ("3", 3), ("4", 4), ("6", 6)):
            tk.Radiobutton(bar, text=text, value=n, variable=self.per, command=self.set_per, indicatoron=False, width=3,
                           bg="#22262e", fg=FG, selectcolor="#3a64c8", activebackground="#2e3440", activeforeground=FG,
                           relief="flat", font=("Segoe UI", 10)).pack(side="left", padx=1, pady=3)
        self.page = tk.IntVar(value=0)
        self.slider = tk.Scale(bar, from_=1, to=1, orient="horizontal", showvalue=False, length=200, bg=BG, fg=FG,
                               troughcolor="#22262e", highlightthickness=0, sliderlength=40,
                               command=lambda v: self.set_page(int(v) - 1))
        self.slider.pack(side="left", padx=(12, 4))
        self.page_text = tk.Label(bar, text="", bg=BG, fg=DIM, font=("Segoe UI", 10), width=12, anchor="w")
        self.page_text.pack(side="left")
        self.edge_off = tk.BooleanVar(value=True)
        tk.Checkbutton(bar, text="No edge scrolling in the games", variable=self.edge_off, command=self.edge_changed,
                       bg=BG, fg=FG, selectcolor=BG, activebackground=BG, activeforeground=FG,
                       font=("Segoe UI", 10)).pack(side="left", padx=(14, 4))
        self.edge_done = {}     # pid -> the setting last written to that game
        self.mm = None          # a click or drag on a camera's minimap: (pid, process handle, last time)
        self.pan = None         # a middle-button drag: (pid, start x, start y, view x, view y, scale, process handle)
        self.pan_want = {}      # pid -> (x, y): the view to write, newest only
        self.cycle = tk.BooleanVar(value=False)
        tk.Checkbutton(bar, text="Auto-cycle", variable=self.cycle, bg=BG, fg=FG, selectcolor=BG, activebackground=BG,
                       activeforeground=FG, font=("Segoe UI", 10)).pack(side="left", padx=4)
        self.every = tk.Spinbox(bar, from_=2, to=120, width=3, font=("Segoe UI", 10))
        self.every.delete(0, "end"); self.every.insert(0, "8")
        self.every.pack(side="left")
        tk.Label(bar, text="s", bg=BG, fg=DIM, font=("Segoe UI", 10)).pack(side="left")
        tk.Label(self.root, bg=BG, fg=DIM, font=("Segoe UI", 9), anchor="w",
                 text="  click a camera: zoom    drag onto another: swap    middle-button drag, or click the minimap: move that game's map (double middle: the keep)    wheel: size / pages    "
                      "\u2190 \u2192: pages    Esc: grid"
                 ).pack(fill="x", side="bottom")
        self.home = {}          # hwnd -> (x, y) where a hidden window was
        rp = tk.Frame(self.root, bg=BG)
        rp.pack(fill="x")
        tk.Label(rp, text="Replay:", bg=BG, fg="#6fb7ff", font=("Segoe UI", 10)).pack(side="left", padx=(8, 4))
        self.replay_box = ttk.Combobox(rp, state="readonly", width=58, postcommand=self.list_replays)
        self.replay_box.pack(side="left")
        tk.Label(rp, text="speed", bg=BG, fg=DIM, font=("Segoe UI", 10)).pack(side="left", padx=(10, 2))
        self.replay_speed = tk.Spinbox(rp, values=(20, 40, 50, 70, 90, 200, 500, 1000, 5000), width=6, font=("Segoe UI", 10))
        self.replay_speed.delete(0, "end"); self.replay_speed.insert(0, "90")
        self.replay_speed.pack(side="left")
        tk.Button(rp, text="Play", command=self.replay_play, bg="#3a64c8", fg=FG, relief="flat", width=7,
                  font=("Segoe UI", 10)).pack(side="left", padx=(10, 2), pady=2)
        tk.Button(rp, text="Stop", command=self.replay_stop, bg="#22262e", fg=FG, relief="flat", width=7,
                  font=("Segoe UI", 10)).pack(side="left", padx=2)
        self.replay_status = tk.Label(rp, text="plays in a new game window of its own", bg=BG, fg=DIM,
                                      font=("Segoe UI", 10), anchor="w")
        self.replay_status.pack(side="left", padx=10)
        self.replay_files, self.replay_pid = [], None
        self.list_replays()
        self.canvas = tk.Canvas(self.root, bg=BG, highlightthickness=0)
        self.canvas.pack(fill="both", expand=True)
        self.root.update()
        self.top = user32.GetParent(self.canvas.winfo_id()) or self.canvas.winfo_id()
        while user32.GetParent(self.top):
            self.top = user32.GetParent(self.top)
        # Layered: Windows then does not count the console as covering the windows behind it, so the
        # games behind it keep drawing (a covered game stops drawing and its picture here freezes).
        user32.SetWindowLongW(self.top, -20, user32.GetWindowLongW(self.top, -20) | 0x80000)
        user32.SetLayeredWindowAttributes(self.top, 0, 255, 2)
        self.thumbs = {}        # pid -> (hwnd, thumbnail handle)
        self.cells = {}         # pid -> (x, y, w, h) of the picture, canvas coordinates
        self.info = {}          # pid -> text
        self.order = []
        self.roles = {}         # pid -> what the window is used for ("training econ2", "research view")
        self.big = None         # the camera shown large (click), or None: the grid
        self.split = 0.76       # the large camera's share of the width
        self.cols = 0           # cameras per row in the grid (0: the best fit)
        self.divider = None
        self.drag = None
        self.canvas.bind("<ButtonPress-1>", self.press)
        self.canvas.bind("<B1-Motion>", self.motion)
        self.canvas.bind("<ButtonRelease-1>", self.release)
        self.canvas.bind("<MouseWheel>", self.wheel)
        self.root.bind("<Escape>", self.escape)
        self.canvas.bind("<ButtonPress-2>", self.pan_press)
        self.canvas.bind("<B2-Motion>", self.pan_move)
        self.canvas.bind("<ButtonRelease-2>", self.pan_release)
        self.canvas.bind("<Double-Button-2>", self.pan_home)
        threading.Thread(target=self.view_writer, daemon=True).start()
        self.root.bind("<Left>", lambda e: self.set_page(self.page.get() - 1))
        self.root.bind("<Right>", lambda e: self.set_page(self.page.get() + 1))
        self.font = tkfont.Font(family="Segoe UI", size=10)
        self.font_big = tkfont.Font(family="Segoe UI", size=11)
        self.root.after(1000, self.tick_cycle)
        self.canvas.bind("<Configure>", lambda e: self.layout())
        self.root.protocol("WM_DELETE_WINDOW", self.close)
        threading.Thread(target=self.poll_manager, daemon=True).start()
        self.refresh()

    # --- which windows ---
    def refresh(self):
        # A replay plays in its own game window, watched there: no camera for it, and not tucked away.
        away = {p for p, r in roles().items() if (r or "").startswith("replay")} | ({self.replay_pid} - {None})
        every = game_windows()
        if self.replay_pid is None:         # a replay window an earlier console opened: Stop closes it too
            self.replay_pid = next((p for p in away if p in every), None)
        now = {p: h for p, h in every.items() if p not in away}
        for pid in [p for p, (hwnd, _) in self.thumbs.items() if now.get(p) != hwnd]:
            hwnd, t = self.thumbs.pop(pid)
            dwm.DwmUnregisterThumbnail(t)
            if pid in away:
                self.bring_back(hwnd)
        for pid, hwnd in now.items():
            if pid not in self.thumbs:
                t = wintypes.HANDLE()
                hr = dwm.DwmRegisterThumbnail(self.top, hwnd, ctypes.byref(t))
                if self.check:
                    print(f"game {pid}: window {hwnd:#x}, thumbnail {'ok' if hr == 0 else f'failed {hr & 0xFFFFFFFF:#x}'}")
                if hr == 0:
                    self.thumbs[pid] = (hwnd, t)
        if self.hide.get():
            self.apply_hide()       # games opened since, and the console moved
        before, was = list(self.order), self.roles
        self.roles = roles()
        self.order = [p for p in self.order if p in self.thumbs] + sorted(p for p in self.thumbs if p not in self.order)
        if self.roles != was or len(self.order) != len(before):
            # Training games first, then research, then the rest (a stable sort: your own swaps stay within a group).
            self.order.sort(key=lambda p: group_of(self.roles.get(p)))
        key = self.sort.get()
        if key != "as placed" and not self.drag:
            # Highest first, within the groups; games between two runs (no numbers) keep their place at the end.
            self.order.sort(key=lambda p: (group_of(self.roles.get(p)), -self.nums.get(p, {}).get(key, -1)))
        if self.order != before or self.roles != was or not self.cells:
            self.set_page(self.page.get())      # (not on every pass: it would cut a drag short)
        if not self.check:
            self.root.after(1500, self.refresh)

    # --- where each picture goes ---
    def pages(self):
        per = self.per.get()
        return max(1, -(-len(self.order) // per)) if per else 1

    def set_per(self):
        self.big = None
        self.cols = 0
        self.set_page(0)

    def set_page(self, i):
        n = self.pages()
        self.page.set(i % n)
        self.slider.configure(to=n)
        if int(self.slider.get()) != self.page.get() + 1:
            self.slider.set(self.page.get() + 1)
        self.page_text.configure(text=f"page {self.page.get() + 1} of {n}" if n > 1 else "")
        self.layout()

    def tick_cycle(self):
        try:
            secs = max(2, int(self.every.get()))
        except ValueError:
            secs = 8
        if self.cycle.get() and not self.drag:
            if self.big in self.order:              # zoomed: the next camera becomes the large one
                self.big = self.order[(self.order.index(self.big) + 1) % len(self.order)]
                self.layout()
            elif self.pages() > 1:
                self.set_page(self.page.get() + 1)
        self.root.after(secs * 1000, self.tick_cycle)

    def boxes(self, W, H):
        """[(pid, x, y, w, h)]: the space each camera gets (text line included)."""
        per = self.per.get()
        if per and self.big not in self.order:      # a page of `per` cameras: gallery (1), two, three...
            i = min(self.page.get(), self.pages() - 1) * per
            shown = self.order[i:i + per]
            return self.grid(shown, W, H, per if per <= 3 else 0)    # two or three: side by side
        n = len(self.order)
        if self.big in self.order and n > 1:        # one camera large, the rest in a strip on the right
            bw = int((W - 3 * GAP) * self.split)
            self.divider = (GAP + bw, GAP + bw + GAP)
            out = [(self.big, GAP, GAP, bw, H - 2 * GAP)]
            rest = [p for p in self.order if p != self.big]
            sx, sw = 2 * GAP + bw, W - 3 * GAP - bw
            rows = len(rest)
            cols = 1
            while cols < rows and (H / -(-rows // cols) - STRIP) * 4 / 3 < sw / cols * 0.6:
                cols += 1                           # a second column when the strip is wide and the pictures tiny
            rows = -(-len(rest) // cols)
            cw, ch = (sw - GAP * (cols - 1)) / cols, (H - GAP * (rows + 1)) / rows
            out += [(p, sx + (i % cols) * (cw + GAP), GAP + (i // cols) * (ch + GAP), cw, ch) for i, p in enumerate(rest)]
            return out
        self.divider = None
        if self.big in self.order:
            return [(self.big, GAP, GAP, W - 2 * GAP, H - 2 * GAP)]
        return self.grid(self.order, W, H, self.cols)

    @staticmethod
    def grid(pids, W, H, cols):
        n = len(pids)
        if not cols:                                # the grid that gives the biggest pictures (games are 4:3)
            best = None
            for c in range(1, n + 1):
                r = -(-n // c)
                size = min((W - GAP * (c + 1)) / c, ((H - GAP * (r + 1)) / r - STRIP) * 4 / 3)
                if best is None or size > best[0]:
                    best = (size, c)
            cols = best[1]
        cols = max(1, min(n, cols))
        rows = -(-n // cols)
        cw, ch = (W - GAP * (cols + 1)) / cols, (H - GAP * (rows + 1)) / rows
        return [(p, GAP + (i % cols) * (cw + GAP), GAP + (i // cols) * (ch + GAP), cw, ch) for i, p in enumerate(pids)]

    def layout(self):
        c = self.canvas
        c.delete("all")
        W, H = c.winfo_width(), c.winfo_height()
        self.cells = {}
        if not self.order:
            c.create_text(W // 2, H // 2, fill=DIM, font=("Segoe UI", 13),
                          text="No Stronghold Crusader window is open.\nThe console fills in by itself when games start.",
                          justify="center")
            return
        # Canvas -> top-level client coordinates, for Windows.
        origin = wintypes.POINT(0, 0)
        user32.ClientToScreen(self.top, ctypes.byref(origin))
        ox, oy = c.winfo_rootx() - origin.x, c.winfo_rooty() - origin.y
        boxes = self.boxes(W, H)
        off = THUMB()
        off.dwFlags, off.fVisible = 0x8, False
        for pid in set(self.thumbs) - {b[0] for b in boxes}:
            dwm.DwmUpdateThumbnailProperties(self.thumbs[pid][1], ctypes.byref(off))
        self.widths, self.src = {}, {}
        for pid, x0, y0, cw, ch in boxes:
            hwnd, t = self.thumbs[pid]
            ch -= STRIP
            src = SIZE()
            dwm.DwmQueryThumbnailSourceSize(t, ctypes.byref(src))
            sw, sh = max(src.cx, 1), max(src.cy, 1)
            self.src[pid] = (sw, sh)
            k = max(min(cw / sw, ch / sh), 0.01)
            w, h = int(sw * k), int(sh * k)
            px, py = int(x0 + (cw - w) / 2), int(y0 + STRIP + (ch - h) / 2)
            self.cells[pid] = (px, py, w, h)
            p = THUMB()
            p.dwFlags = 0x1 | 0x4 | 0x8 | 0x10      # destination, opacity, visible, client area only
            p.rcDestination = RECT(px + ox, py + oy, px + ox + w, py + oy + h)
            p.opacity, p.fVisible, p.fSourceClientAreaOnly = 255, True, True
            hr = dwm.DwmUpdateThumbnailProperties(t, ctypes.byref(p))
            if self.check:
                print(f"game {pid}: source {sw}x{sh} -> picture {w}x{h} at {px},{py} {'ok' if hr == 0 else 'FAILED'}")
            role = self.roles.get(pid)
            colour = GROUPS[group_of(role)][1]
            c.create_rectangle(px - 1, py - 1, px + w, py + h, outline="#4c8dff" if pid == self.big else "#2a2e36")
            c.create_rectangle(px - 1, py - STRIP + 2, px + 2, py - 3, fill=colour if role else "#2a2e36", outline="")
            small = user32.IsIconic(hwnd)
            self.widths[pid] = w - 9
            font = self.font_big if pid == self.big else self.font
            c.create_text(px + 7, py - STRIP * 3 // 4 + 1, anchor="w", fill=DIM if small else colour, font=font,
                          text=self.fit(pid, 0, "minimised: no live picture" if small else None), tags=(f"t{pid}",))
            c.create_text(px + 7, py - STRIP // 4 - 1, anchor="w", fill=DIM, font=font, text=self.fit(pid, 1),
                          tags=(f"u{pid}",))
        if self.divider:
            c.create_rectangle(self.divider[0] + 1, GAP, self.divider[1] - 1, H - GAP, fill="#2a2e36", outline="")

    def fit(self, pid, line=0, note=None):
        """One of the camera's two text lines, cut from the end until it fits above its picture."""
        info = self.info.get(pid) or ([f"game {pid}"], [])
        parts = list(info[line]) + ([note] if note and line == 0 else [])
        role = self.roles.get(pid)
        if line == 0:
            # Short, so the figures still fit: the run's name shows when the camera is large.
            tag = ("FREE" if not role else "TRAIN" if role.startswith("training")
                   else "REPLAY" if role.startswith("replay") else role.upper())
            parts.insert(0, tag)
            if role and role.startswith(("training", "replay")):
                parts.append(role)
        elif role and role.startswith("research") and parts:
            parts.insert(0, "(not a benchmark game)")
        font = self.font_big if pid == self.big else self.font
        while len(parts) > 1 and font.measure("   ".join(parts)) > self.widths.get(pid, 9999):
            parts.pop()
        return "   ".join(parts)

    # --- the mouse: on the console only; nothing here is sent to a game ---
    def cell_at(self, x, y):
        for pid, (px, py, w, h) in self.cells.items():
            if px <= x <= px + w and py - STRIP <= y <= py + h:
                return pid
        return None

    def press(self, e):
        if self.mm_press(e):            # on a camera's minimap: move that game's map, nothing else
            self.drag = None
            return
        on_bar = self.divider and self.divider[0] - 3 <= e.x <= self.divider[1] + 3
        self.drag = ("bar", None, e.x, e.y) if on_bar else ("cell", self.cell_at(e.x, e.y), e.x, e.y)

    def motion(self, e):
        if self.mm:
            return self.mm_go(e)
        if not self.drag:
            return
        kind, pid, x, y = self.drag
        if kind == "bar":
            self.split = max(0.3, min(0.9, (e.x - GAP) / max(1, self.canvas.winfo_width() - 3 * GAP)))
            self.layout()
        elif pid is not None and abs(e.x - x) + abs(e.y - y) > 10:
            self.canvas.delete("ghost")
            over = self.cell_at(e.x, e.y)
            if over is not None and over != pid:
                px, py, w, h = self.cells[over]
                self.canvas.create_rectangle(px - 3, py - 3, px + w + 2, py + h + 2, outline="#ffd24c", width=3, tags="ghost")
            self.canvas.configure(cursor="fleur")

    def release(self, e):
        if self.mm:
            return self.mm_release()
        drag, self.drag = self.drag, None
        self.canvas.configure(cursor="")
        self.canvas.delete("ghost")
        if not drag or drag[0] == "bar" or drag[1] is None:
            return
        _, pid, x, y = drag
        over = self.cell_at(e.x, e.y)
        if abs(e.x - x) + abs(e.y - y) > 10:        # a drag: the two cameras change places
            if over is not None and over != pid:
                i, j = self.order.index(pid), self.order.index(over)
                self.order[i], self.order[j] = self.order[j], self.order[i]
                if self.big in (pid, over):
                    self.big = over if self.big == pid else pid
        else:                                       # a click: this camera large, or back to where it was
            self.big = None if self.big == pid else pid
        self.layout()

    # --- the map view of a game: the middle button drags it (the view is not part of the game) ---
    def pan_press(self, e):
        if self.mm_press(e):
            return
        pid = self.cell_at(e.x, e.y)
        if pid is None:
            return
        # The agent refuses a write outside an offline game: that is the permission for this drag.
        r = send([f"agent {pid} peek i32 {VIEW_X} {VIEW_Y}"], timeout=2)
        if not r or not r[0].get("ok") or None in r[0].get("values", [None]):
            return
        vx, vy = r[0]["values"]
        ok = send([f"agent {pid} poke i32 {VIEW_X} {vx}"], timeout=2)
        if not ok or not ok[0].get("ok"):
            return
        # Then write straight into the game's memory, all four numbers in one write, on every mouse
        # move: through the agent each move took several round trips and the map jumped.
        h = kernel32.OpenProcess(0x0008 | 0x0010 | 0x0020, False, pid)      # VM_OPERATION | VM_READ | VM_WRITE
        if not h:
            return
        w = self.cells[pid][2]
        self.pan = (pid, e.x, e.y, vx, vy, self.src.get(pid, (1024, 768))[0] / max(1, w), h)
        self.canvas.configure(cursor="fleur")

    def pan_move(self, e):
        if self.mm:
            return self.mm_go(e)
        if not self.pan:
            return
        pid, x0, y0, vx, vy, k, h = self.pan
        x = max(VIEW_MIN[0], min(VIEW_MAX[0], int(vx - (e.x - x0) * k)))
        y = max(VIEW_MIN[1], min(VIEW_MAX[1], int(vy - (e.y - y0) * k)))
        write_view(h, x, y)

    def pan_release(self, e):
        self.mm_release()
        if self.pan:
            kernel32.CloseHandle(self.pan[6])
        self.pan = None
        self.canvas.configure(cursor="")

    # --- the game's own minimap, on the camera: click or drag on it to move that game's map ---
    def on_minimap(self, e):
        """(pid, game x, game y) when the mouse is on a camera's minimap, else None."""
        pid = self.cell_at(e.x, e.y)
        if pid is None or self.src.get(pid) != (1024, 768):
            return None
        px, py, w, h = self.cells[pid]
        gx, gy = (e.x - px) * 1024 / max(1, w), (e.y - py) * 768 / max(1, h)
        x0, y0, x1, y1 = MINIMAP
        return (pid, gx, gy) if x0 <= gx <= x1 and y0 <= gy <= y1 else None

    def mm_press(self, e):
        hit = self.on_minimap(e)
        if not hit:
            return False
        pid = hit[0]
        r = send([f"agent {pid} peek i32 {VIEW_X}"], timeout=2)
        if not r or not r[0].get("ok") or r[0]["values"][0] is None:
            return True
        ok = send([f"agent {pid} poke i32 {VIEW_X} {r[0]['values'][0]}"], timeout=2)     # offline games only
        if not ok or not ok[0].get("ok"):
            return True
        h = kernel32.OpenProcess(0x0008 | 0x0010 | 0x0020, False, pid)
        if h:
            self.mm = (pid, h, 0.0)
            self.mm_go(e)
        return True

    def mm_go(self, e):
        if not self.mm or time.time() - self.mm[2] < 0.06:
            return
        pid, h, _ = self.mm
        hit = self.on_minimap(e)
        at = view_rectangle(self.thumbs[pid][0]) if hit and hit[0] == pid else None
        v = read_view(h)
        if at and v:
            x = max(VIEW_MIN[0], min(VIEW_MAX[0], int(v[0] + (hit[1] - at[0]) * MINIMAP_SCALE[0])))
            y = max(VIEW_MIN[1], min(VIEW_MAX[1], int(v[1] + (hit[2] - at[1]) * MINIMAP_SCALE[1])))
            write_view(h, x, y)
        self.mm = (pid, h, time.time())

    def mm_release(self):
        if self.mm:
            kernel32.CloseHandle(self.mm[1])
        self.mm = None

    def pan_home(self, e):
        pid = self.cell_at(e.x, e.y)
        if pid is not None:
            self.pan_want[pid] = VIEW_HOME

    def view_writer(self):
        """Writes the newest wanted view of each game, and each game's edge-scrolling setting."""
        while True:
            try:
                for pid in list(self.pan_want):
                    x, y = self.pan_want.pop(pid)
                    send([f"agent {pid} poke i32 {VIEW_X} {x}", f"agent {pid} poke i32 {VIEW_Y} {y}",
                          f"agent {pid} poke i32 {FINE_X} {150 + (x & 31)}", f"agent {pid} poke i32 {FINE_Y} {16 + (y & 15)}"],
                         timeout=3)
                want = EDGE_OFF if self.edge_off.get() else EDGE_ON
                for pid in list(self.thumbs):
                    if self.edge_done.get(pid) != want:
                        r = send([f"agent {pid} peek u8 {EDGE_AT} {EDGE_AT + 1}"], timeout=3)
                        now = tuple(r[0].get("values") or ()) if r and r[0].get("ok") else None
                        if now == want:
                            self.edge_done[pid] = want
                        elif now in (EDGE_ON, EDGE_OFF):        # only ever swap the two known byte pairs
                            send([f"agent {pid} poke u8 {EDGE_AT} {want[0]}", f"agent {pid} poke u8 {EDGE_AT + 1} {want[1]}"],
                                 timeout=3)
                            if want == EDGE_OFF:        # it has drifted to a corner by now: back to the keep
                                self.pan_want.setdefault(pid, VIEW_HOME)
                for pid in [p for p in self.edge_done if p not in self.thumbs]:
                    del self.edge_done[pid]
            except Exception:
                pass
            time.sleep(0.05 if self.pan else 0.5)

    def edge_changed(self):
        self.edge_done = {}

    def wheel(self, e):
        """Grid: more or fewer cameras per row. Pages: the next or previous page. Zoomed: the large camera's size."""
        up = e.delta > 0
        if self.per.get() and self.big not in self.order:
            return self.set_page(self.page.get() + (-1 if up else 1))
        if self.big in self.order:
            self.split = max(0.3, min(0.9, self.split + (0.04 if up else -0.04)))
        else:
            n = len(self.order)
            cur = self.cols or max(1, round(n ** 0.5 + 0.49))
            self.cols = max(1, min(n, cur + (-1 if up else 1)))
        self.layout()

    def escape(self, e=None):
        self.big, self.cols = None, 0
        self.per.set(0)
        self.set_page(0)

    # --- replays: the bot's best game (or any saved one) played in a window of its own ---
    def list_replays(self):
        rows = []
        for f in sorted(REPLAYS.glob("*.json"), key=lambda f: f.stat().st_mtime, reverse=True):
            try:
                rows.append((f, json.loads(f.read_text()).get("title") or f.stem))
            except (OSError, ValueError):
                pass
        self.replay_files = rows
        self.replay_box["values"] = [f"{t}   [{f.name}]" for f, t in rows]
        if rows and self.replay_box.current() < 0:
            self.replay_box.current(0)

    def replay_play(self):
        i = self.replay_box.current()
        if i < 0 or i >= len(self.replay_files):
            return self.replay_status.configure(text="no replay file in " + str(REPLAYS))
        path = self.replay_files[i][0]
        try:
            speed = max(20, min(100000, int(self.replay_speed.get())))
        except ValueError:
            speed = 90
        self.replay_status.configure(text="setting up the game...")
        threading.Thread(target=self.replay_run, args=(path, speed), daemon=True).start()

    def replay_run(self, path, speed):
        say = lambda t: self.root.after(0, lambda: self.replay_status.configure(text=t))
        try:
            r = json.loads(path.read_text())            # read now: the trainer rewrites its best as it improves
            # A replay gets a game window of its own, opened here and closed by Stop: it never
            # borrows one from the trainer. The console's own replay window is used again while it lives.
            games = send(["games"], timeout=15)
            alive = {g["pid"] for g in games[0].get("games", [])} if games and games[0].get("ok") else set()
            pid = self.replay_pid if self.replay_pid in alive else None
            if pid is None:
                say("opening a new game window for the replay...")
                out = send(["launch 1"], timeout=240)
                if not out or not out[0].get("ok"):
                    return say("cannot open a new window: " + (out[0].get("error") if out else "no answer from the game manager"))
                new = out[0]["launched"][0]
                pid = new["pid"]
                self.replay_pid = pid       # from here on the console leaves this window alone
                if not new.get("menu"):
                    send([f"kill {pid}"], timeout=60)
                    return say("the new game window did not reach the main menu; try again")
                say("setting up the game...")

            def agent(cmd, timeout=120):
                out = send([f"agent {pid} {cmd}"], timeout=timeout)
                if not out or not out[0].get("ok"):
                    raise RuntimeError(f"{cmd.split()[0]}: {(out[0].get('error') if out else 'no answer from the game manager')}")
                return out[0]
            set_role(pid, "replay " + (r.get("title") or path.stem)[:60])
            self.replay_pid = pid
            agent("quit"); agent("lobby")
            if agent(f"setup raw {r['raw']}").get("raw") != r["raw"]:
                raise RuntimeError("the replay's game settings did not load")
            agent(f"seed {r['seed']}"); agent("plan clear")
            end = r["end"]["tick"]
            plan = [f"at 1 speed {speed}"] + [f"at {s['tick']} {s['cmd']}" for s in r["steps"]]
            plan += [f"at {end} snapshot", f"at {end + 1} speed 20"]
            for k in range(0, len(plan), 200):
                part = plan[k:k + 200]
                for cmd, out in zip(part, send([f"agent {pid} {c}" for c in part], timeout=120) or []):
                    if not out.get("ok"):
                        raise RuntimeError(f"cannot plan {cmd!r}: {out.get('error')}")
            # The console may have switched edge scrolling off in it before it knew: the window is yours to use.
            send([f"agent {pid} poke u8 {EDGE_AT} {EDGE_ON[0]}", f"agent {pid} poke u8 {EDGE_AT + 1} {EDGE_ON[1]}"], timeout=5)
            agent("restart nowait", timeout=180)
            self.root.after(0, self.replay_show, pid)
            say(f"playing in its own window (game {pid}) at speed {speed}; it should end with {r['end'].get('gold', 0):,} gold, "
                f"{r['end'].get('people', 0)} people")
        except Exception as err:
            say(f"could not play: {err}")

    def replay_show(self, pid):
        """The replay's own game window in front of everything, the console included."""
        hwnd = game_windows().get(pid)
        if hwnd:
            self.bring_back(hwnd)
            user32.SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x0001 | 0x0002)     # top of the stack; no move, no resize
            user32.SetForegroundWindow(hwnd)

    def replay_stop(self):
        pid = self.replay_pid
        if pid is None:
            return
        self.replay_pid = None
        set_role(pid, None)
        self.replay_status.configure(text="stopped: the replay's window is closed")
        threading.Thread(target=send, args=([f"kill {pid}"], 60), daemon=True).start()
        if self.big == pid:
            self.big = None
            self.layout()

    # --- out of the way, still running and still drawing ---
    def apply_hide(self):
        """Tuck the game windows behind the console, or put them back.

        The game draws only the part of its window that nothing covers (and nothing at all when it is
        off the screen), so a covered game freezes in its picture here. The console is a layered window,
        which Windows does not count as covering: a game directly behind the console keeps drawing in full.
        """
        if self.hide.get():
            r = RECT()
            user32.GetWindowRect(self.top, ctypes.byref(r))
            for hwnd, _ in self.thumbs.values():
                if user32.IsIconic(hwnd):
                    continue
                g = RECT()
                user32.GetWindowRect(hwnd, ctypes.byref(g))
                if hwnd not in self.home:
                    self.home[hwnd] = (g.left, g.top)
                # Right below the console in the stack, at its top-left corner; no resize, no focus.
                user32.SetWindowPos(hwnd, self.top, r.left + 8, r.top + 8, 0, 0, 0x0001 | 0x0010)
        else:
            for hwnd in list(self.home):
                self.bring_back(hwnd)

    def bring_back(self, hwnd):
        at = self.home.pop(hwnd, None)
        if at and user32.IsWindow(hwnd):
            user32.SetWindowPos(hwnd, 1, at[0], at[1], 0, 0, 0x0001 | 0x0010)

    # --- the text above each picture ---
    def poll_manager(self):
        while True:
            try:
                r = send(["games"])
                games = (r[0].get("games") or []) if r and r[0].get("ok") else []
                pids = [g["pid"] for g in games if g.get("running")]
                live = [g for g in games if g.get("running")]
                cmds = []
                for p in pids:
                    cmds += [f"agent {p} state", f"agent {p} popularity", f"agent {p} peek i32 0xD64384"]
                rs = send(cmds, timeout=12) if cmds else []
                for i, g in enumerate(live):
                    s, pop, pk = (rs[3 * i:3 * i + 3] if rs and len(rs) >= 3 * i + 3 else (None, None, None))
                    one, two = [f"game {g['pid']}", f"core {g.get('core')}"], []
                    screen = SCREENS.get(g.get("screen"), "menus (between games)")
                    if screen:
                        one.append(screen)
                        self.nums.pop(g["pid"], None)
                    elif s and s.get("ok"):
                        t = s.get("tick", 0)
                        # The most telling first: what does not fit above a small picture is cut from the end.
                        score = 100 * (max(s.get("gold", 0), 0) / HUMAN_GOLD * s.get("people", 0) / HUMAN_PEOPLE) ** 0.5
                        self.nums[g["pid"]] = {"score": score, "gold": s.get("gold", 0), "people": s.get("people", 0),
                                               "progress": t}
                        one = [f"{min(100, t * 100 // END)}%", f"score {score:.1f}", f"gold {s.get('gold', 0):,}",
                               f"people {s.get('people', 0)}/{s.get('housing', 0)}"]
                        if pk and pk.get("ok") and pop and pop.get("ok"):
                            tot = pop.get("total", 0)
                            one.append(f"pop {pk['values'][0] // 100} ({'+' if tot > 0 else ''}{tot})")
                        one += [f"tick {t:,}", f"game {g['pid']}", f"core {g.get('core')}"]
                        st = s.get("stock") or {}
                        food = sum(st.get(k, 0) for k in ("bread", "cheese", "meat", "apples"))
                        arms = sum(st.get(k, 0) for k in ("bows", "crossbows", "spears", "pikes", "maces", "swords",
                                                          "leather_armor", "metal_armor"))
                        tax = s.get("tax", 3)
                        two = [f"tax {TAX[tax] if 0 <= tax < len(TAX) else tax}",
                               f"rations {RATIONS[s['rations']] if 0 <= s.get('rations', -1) < 5 else '?'}",
                               f"food {food}", f"wood {st.get('wood', 0)}", f"stone {st.get('stone', 0)}"]
                        two += [f"{k} {st[k]}" for k in ("iron", "wheat", "flour", "hops", "ale") if st.get(k)]
                        if arms:
                            two.append(f"weapons {arms}")
                        if pop and pop.get("ok"):
                            f = pop.get("good_things", 0), pop.get("bad_things", 0)
                            if any(f):
                                two.append(f"good/bad things {f[0]}/{f[1]}")
                    else:
                        one.append(f"tick {g.get('tick', 0):,}")
                    self.info[g["pid"]] = (one, two)
                self.root.after(0, self.show_info)
            except Exception:
                pass
            time.sleep(1.0)

    def resort(self):
        self.root.focus_set()       # (or the arrow keys would change the sort, not the page)
        key = self.sort.get()
        self.order.sort(key=lambda p: (group_of(self.roles.get(p)), -self.nums.get(p, {}).get(key, -1)))
        self.set_page(self.page.get())

    def show_info(self):
        for pid in self.order:
            if self.info.get(pid) and pid in self.cells and not user32.IsIconic(self.thumbs[pid][0]):
                self.canvas.itemconfigure(f"t{pid}", text=self.fit(pid, 0))
                self.canvas.itemconfigure(f"u{pid}", text=self.fit(pid, 1))

    def close(self):
        if self.edge_off.get():             # leave the games as they were found: edge scrolling back on
            for pid in list(self.thumbs):
                send([f"agent {pid} poke u8 {EDGE_AT} {EDGE_ON[0]}", f"agent {pid} poke u8 {EDGE_AT + 1} {EDGE_ON[1]}"], timeout=2)
        for hwnd in list(self.home):
            self.bring_back(hwnd)
        for _, t in self.thumbs.values():
            dwm.DwmUnregisterThumbnail(t)
        self.root.destroy()


def main():
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(1)
    except Exception:
        pass
    check = "--check" in sys.argv
    console = Console(check)
    if "--per" in sys.argv:                 # start in a layout: --per 3 (cameras per page), --zoom (first camera large)
        console.per.set(int(sys.argv[sys.argv.index("--per") + 1]))
        console.set_per()
    if "--zoom" in sys.argv and console.order:
        console.big = console.order[0]
        console.layout()
    if "--play" in sys.argv:                # start the newest replay at once, as the Play button would
        console.list_replays()
        console.root.after(1500, console.replay_play)
    if check:
        console.root.update()
        r = send(["games"])
        print("manager:", "up" if r else "not running", "; games shown:", len(console.thumbs))
        console.close()
        return
    console.root.mainloop()


if __name__ == "__main__":
    main()
