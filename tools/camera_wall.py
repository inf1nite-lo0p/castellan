"""Camera wall: every Stronghold Crusader window, live, in one window.

    pythonw tools\\camera_wall.py            (or double-click tools\\camera-wall.cmd)
    python  tools\\camera_wall.py --check    (print what it finds and exit: a self-test)

Each game window is shown as a live picture drawn by Windows itself (a DWM thumbnail: the same thing
as the taskbar preview), so it costs the games nothing and works when they are behind other windows.
A minimised game shows no live picture: Windows does not draw minimised windows.

Above each picture: the game's process id, CPU core, tick, gold and people (from the game manager,
shcman, when it is running; the pictures work without it). Click a picture to bring that game to
the front. The wall follows games opening and closing by itself.
"""
import ctypes
import json
import os
import sys
import threading
import time
import tkinter as tk
import uuid
from ctypes import wintypes
from pathlib import Path

QUEUE = Path(os.environ.get("TEMP", ".")) / "shcman"
EXE = "stronghold crusader.exe"
STRIP = 22              # height of the text line above each picture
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


SCREENS = {14: "", 41: "main menu", 29: "end of game (stats)", 20: "end of game"}


class Wall:
    def __init__(self, check=False):
        self.check = check
        self.root = tk.Tk()
        self.root.title("Stronghold Crusader: camera wall")
        self.root.configure(bg=BG)
        self.root.geometry("1280x760")
        self.canvas = tk.Canvas(self.root, bg=BG, highlightthickness=0)
        self.canvas.pack(fill="both", expand=True)
        self.root.update()
        self.top = user32.GetParent(self.canvas.winfo_id()) or self.canvas.winfo_id()
        while user32.GetParent(self.top):
            self.top = user32.GetParent(self.top)
        self.thumbs = {}        # pid -> (hwnd, thumbnail handle)
        self.cells = {}         # pid -> (x, y, w, h) of the picture, canvas coordinates
        self.info = {}          # pid -> text
        self.order = []
        self.canvas.bind("<Configure>", lambda e: self.layout())
        self.canvas.bind("<Button-1>", self.click)
        self.root.protocol("WM_DELETE_WINDOW", self.close)
        threading.Thread(target=self.poll_manager, daemon=True).start()
        self.refresh()

    # --- which windows ---
    def refresh(self):
        now = game_windows()
        for pid in [p for p, (hwnd, _) in self.thumbs.items() if now.get(p) != hwnd]:
            dwm.DwmUnregisterThumbnail(self.thumbs.pop(pid)[1])
        for pid, hwnd in now.items():
            if pid not in self.thumbs:
                t = wintypes.HANDLE()
                hr = dwm.DwmRegisterThumbnail(self.top, hwnd, ctypes.byref(t))
                if self.check:
                    print(f"game {pid}: window {hwnd:#x}, thumbnail {'ok' if hr == 0 else f'failed {hr & 0xFFFFFFFF:#x}'}")
                if hr == 0:
                    self.thumbs[pid] = (hwnd, t)
        order = sorted(self.thumbs)
        if order != self.order:
            self.order = order
        self.layout()
        if not self.check:
            self.root.after(1500, self.refresh)

    # --- where each picture goes ---
    def layout(self):
        c = self.canvas
        c.delete("all")
        W, H = c.winfo_width(), c.winfo_height()
        n = len(self.order)
        self.cells = {}
        if not n:
            c.create_text(W // 2, H // 2, fill=DIM, font=("Segoe UI", 13),
                          text="No Stronghold Crusader window is open.\nThe wall fills in by itself when games start.",
                          justify="center")
            return
        # The grid that gives the biggest pictures (games are 4:3 or wider).
        best = None
        for cols in range(1, n + 1):
            rows = -(-n // cols)
            cw, ch = (W - GAP * (cols + 1)) / cols, (H - GAP * (rows + 1)) / rows - STRIP
            if cw <= 0 or ch <= 0:
                continue
            size = min(cw, ch * 4 / 3)
            if best is None or size > best[0]:
                best = (size, cols, rows, cw, ch)
        _, cols, rows, cw, ch = best
        # Canvas -> top-level client coordinates, for Windows.
        origin = wintypes.POINT(0, 0)
        user32.ClientToScreen(self.top, ctypes.byref(origin))
        ox, oy = c.winfo_rootx() - origin.x, c.winfo_rooty() - origin.y
        for i, pid in enumerate(self.order):
            hwnd, t = self.thumbs[pid]
            x0 = GAP + (i % cols) * (cw + GAP)
            y0 = GAP + (i // cols) * (ch + STRIP + GAP)
            src = SIZE()
            dwm.DwmQueryThumbnailSourceSize(t, ctypes.byref(src))
            sw, sh = max(src.cx, 1), max(src.cy, 1)
            k = min(cw / sw, ch / sh)
            w, h = int(sw * k), int(sh * k)
            px, py = int(x0 + (cw - w) / 2), int(y0 + STRIP)
            self.cells[pid] = (px, py, w, h)
            p = THUMB()
            p.dwFlags = 0x1 | 0x4 | 0x8 | 0x10      # destination, opacity, visible, client area only
            p.rcDestination = RECT(px + ox, py + oy, px + ox + w, py + oy + h)
            p.opacity, p.fVisible, p.fSourceClientAreaOnly = 255, True, True
            hr = dwm.DwmUpdateThumbnailProperties(t, ctypes.byref(p))
            if self.check:
                print(f"game {pid}: source {sw}x{sh} -> picture {w}x{h} at {px},{py} {'ok' if hr == 0 else 'FAILED'}")
            c.create_rectangle(px - 1, py - 1, px + w, py + h, outline="#2a2e36")
            small = user32.IsIconic(hwnd)
            c.create_text(px + 2, y0 + STRIP // 2, anchor="w", fill=DIM if small else FG, font=("Segoe UI", 10),
                          text=(self.info.get(pid) or f"game {pid}") + ("   (minimised: no live picture)" if small else ""),
                          tags=(f"t{pid}",))

    def click(self, e):
        for pid, (x, y, w, h) in self.cells.items():
            if x <= e.x <= x + w and y - STRIP <= e.y <= y + h:
                hwnd = self.thumbs[pid][0]
                if user32.IsIconic(hwnd):
                    user32.ShowWindow(hwnd, 9)
                user32.SetForegroundWindow(hwnd)

    # --- the text above each picture ---
    def poll_manager(self):
        while True:
            try:
                r = send(["games"])
                games = (r[0].get("games") or []) if r and r[0].get("ok") else []
                pids = [g["pid"] for g in games if g.get("running")]
                st = send([f"agent {p} state" for p in pids]) if pids else []
                for g, s in zip([g for g in games if g.get("running")], st or []):
                    parts = [f"game {g['pid']}", f"core {g.get('core')}"]
                    screen = SCREENS.get(g.get("screen"), f"screen {g.get('screen')}")
                    if screen:
                        parts.append(screen)
                    elif s and s.get("ok"):
                        parts.append(f"tick {s.get('tick', 0):,}")
                        if s.get("gold") is not None:
                            parts.append(f"gold {s['gold']:,}")
                        if s.get("people") is not None:
                            parts.append(f"people {s['people']}")
                    else:
                        parts.append(f"tick {g.get('tick', 0):,}")
                    self.info[g["pid"]] = "   ".join(parts)
                self.root.after(0, self.show_info)
            except Exception:
                pass
            time.sleep(1.0)

    def show_info(self):
        for pid in self.order:
            if self.info.get(pid) and not user32.IsIconic(self.thumbs[pid][0]):
                self.canvas.itemconfigure(f"t{pid}", text=self.info[pid])

    def close(self):
        for _, t in self.thumbs.values():
            dwm.DwmUnregisterThumbnail(t)
        self.root.destroy()


def main():
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(1)
    except Exception:
        pass
    check = "--check" in sys.argv
    wall = Wall(check)
    if check:
        wall.root.update()
        r = send(["games"])
        print("manager:", "up" if r else "not running", "; games shown:", len(wall.thumbs))
        wall.close()
        return
    wall.root.mainloop()


if __name__ == "__main__":
    main()
