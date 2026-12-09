"""Helpers for the map view (scroll position) of SHC 1.1: see atlas/mechanics/view.md.

    from mech.view_lib import View
    v = View(lab)            # lab = mech.lab.Lab(PID)
    v.get()                  # {'x':..,'y':..} raw view (pixels: x = 32 px per column, y = 8 px per row)
    v.set(x, y)              # poke the view (then clamped by the game on its next scroll/centre)
    v.edge(False)            # switch edge scrolling off (2-byte code patch), v.edge(True) back on
    v.cursor()               # Windows cursor + the game window rect (Windows python helper)
"""
import json
import subprocess

VIEW_X = 0x9A9C90          # i32, view object 0x9A9C18 + 0x78: left edge, pixels (32 per grid column)
VIEW_Y = 0x9A9C94          # i32, view object + 0x7C: top edge, pixels (8 per grid row)
FINE_X = 0x9A9C98          # i32, +0x80: 150 + (x & 31), set by the clamp (0x4E2DF0); a draw offset
FINE_Y = 0x9A9C9C          # i32, +0x84: 16 + (y & 15), likewise
VIEW_COLS = 0x9A9CA0       # i32, +0x88: view width in 32-px columns (37 at 1024x768)
VIEW_ROWS = 0x9A9CA4       # i32, +0x8C: view height in 8-px rows (84 at 1024x768)
HALF_COLS = 0x9A9CC4       # i32, +0xAC: what centre-on-tile subtracts from the tile's column (15)
HALF_ROWS = 0x9A9CC8       # i32, +0xB0: ... from the tile's row (46)
SCROLL_DIR = 0x00DC3DDC    # i32, scroll state 0xDC3DD8 + 4: 0..7 (0 up, clockwise), 15 none
EDGE_SITE = 0x00467BE8     # `jg +6` after GetCursorPos in the mouse poll (0x467B10)
EDGE_ON = bytes([0x7F, 0x06])
EDGE_OFF = bytes([0xEB, 0x38])   # jmp 0x467C22: skip all four edge tests

WINPY = "/mnt/c/Users/Mohammad/AppData/Local/Programs/Python/Python312/python.exe"
WINHELPER = r"C:\Users\Mohammad\AppData\Local\Temp\shc_view_win.py"   # copy of mech/view_win.py


MAP_HALF = 199            # row r = x + y - 199 on a 400x400 map (screen grid of 400 rows x 200/201 cells)


def tile_to_cell(x, y):
    """Map tile (x, y) -> screen grid cell (row, col). Exact for all 80,200 cells (view_grid.py)."""
    r = x + y - MAP_HALF
    return r, x - r // 2


def cell_to_tile(r, c):
    x = c + r // 2
    return x, r + MAP_HALF - x


def _helper():
    """Copy mech/view_win.py where Windows python can run it."""
    import os, shutil
    src = os.path.join(os.path.dirname(os.path.abspath(__file__)), "view_win.py")
    shutil.copy(src, "/mnt/c/Users/Mohammad/AppData/Local/Temp/shc_view_win.py")


class View:
    def __init__(self, lab):
        self.lab = lab

    def peek(self, *addrs):
        return self.lab.a("peek i32 " + " ".join(hex(a) for a in addrs))["values"]

    def get(self):
        x, y, d = self.peek(VIEW_X, VIEW_Y, SCROLL_DIR)
        return {"x": x, "y": y, "dir": d}

    def set(self, x, y):
        self.lab.a(f"poke i32 {VIEW_X} {x}")
        self.lab.a(f"poke i32 {VIEW_Y} {y}")

    def edge_state(self):
        h = self.lab.a(f"read {EDGE_SITE} 2")["hex"]
        return {"7f06": True, "eb38": False}.get(h, h)

    def edge(self, on):
        """Edge scrolling on/off. Writes the second byte last so every intermediate state is valid."""
        now = self.edge_state()
        if now is on:
            return
        if now not in (True, False):
            raise RuntimeError(f"unexpected code at {EDGE_SITE:#x}: {now}")
        b = EDGE_ON if on else EDGE_OFF
        self.lab.a(f"poke u8 {EDGE_SITE} {b[0]}")
        self.lab.a(f"poke u8 {EDGE_SITE + 1} {b[1]}")

    def dims(self):
        cols, rows, hc, hr = self.peek(VIEW_COLS, VIEW_ROWS, HALF_COLS, HALF_ROWS)
        return {"cols": cols, "rows": rows, "half_cols": hc, "half_rows": hr}

    def limits(self, d=None):
        """The clamp of 0x4E2DF0 for a 400x400 map, normal zoom: (xmin, xmax, ymin, ymax)."""
        d = d or self.dims()
        return 32, (200 - d["cols"] + 4) * 32, 16, (401 - d["rows"]) * 8

    def centre_xy(self, tx, ty, d=None):
        """The view (x, y) that the game's own centre-on-tile (0x4E38A0) gives, clamp included."""
        d = d or self.dims()
        r, c = tile_to_cell(tx, ty)
        x, y = (c - d["half_cols"]) * 32, (r - d["half_rows"]) * 8
        x0, x1, y0, y1 = self.limits(d)
        return min(max(x, x0), x1), min(max(y, y0), y1)

    def centre(self, tx, ty):
        """Centre the view on tile (tx, ty), as the game does (also writes the fine offsets)."""
        x, y = self.centre_xy(tx, ty)
        self.put(x, y)
        return x, y

    def put(self, x, y):
        """Write the view and its fine offsets together, as the game's clamp would."""
        self.set(x, y)
        self.lab.a(f"poke i32 {FINE_X} {150 + (x & 31)}")
        self.lab.a(f"poke i32 {FINE_Y} {16 + (y & 15)}")

    def centre_tile(self, d=None):
        """The tile the view is centred on (inverse of centre_xy, exact for unclamped views)."""
        d = d or self.dims()
        v = self.get()
        return cell_to_tile(v["y"] // 8 + d["half_rows"], v["x"] // 32 + d["half_cols"])

    def shot(self, path):
        """Screenshot of this window only (PrintWindow, works while it is off-screen); saves PNG."""
        from PIL import Image
        raw = r"C:\Users\Mohammad\AppData\Local\Temp\shc_view_shot_%d.raw" % self.lab.pid
        _helper()
        out = subprocess.run([WINPY, WINHELPER, str(self.lab.pid), "shot", raw], capture_output=True, text=True, timeout=60)
        m = json.loads(out.stdout)
        wsl = "/mnt/c/Users/Mohammad/AppData/Local/Temp/shc_view_shot_%d.raw" % self.lab.pid
        im = Image.frombuffer("RGBA", (m["w"], m["h"]), open(wsl, "rb").read(), "raw", "BGRA", 0, 1).convert("RGB")
        im.save(path)
        return im

    def key(self, how, vk):
        """PostMessage WM_KEYDOWN ('down') / WM_KEYUP ('up') of virtual key vk to this window only."""
        _helper()
        subprocess.run([WINPY, WINHELPER, str(self.lab.pid), how, str(vk)], capture_output=True, timeout=60)

    def cursor(self):
        _helper()
        out = subprocess.run([WINPY, WINHELPER, str(self.lab.pid), "info"], capture_output=True, text=True, timeout=60)
        return json.loads(out.stdout)
