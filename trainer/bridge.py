"""A fast bridge to the game window: one long-running process, commands in, results out.

Run it on Windows (it stays up):    python bridge.py
Talk to it from WSL:                python3 bc.py 'click 830 655' 'wait 1' 'book' 'grab live'

It never touches the real mouse or keyboard focus: clicks, moves and keys are window messages
(the game runs windowed through cnc-ddraw), and pictures come from PrintWindow, so the game can
sit behind other windows while the user works.

Transport: request/result JSON files in %TEMP%\\shcbridge (no network: WSL here is NAT behind a TUN).
A request is a list of command strings; the result lists one answer per command plus timing.
"""
import ctypes
import json
import os
import time
import traceback
from pathlib import Path

import cv2

from shcbot import window
from shcbot.digits import DigitReader
from shcbot.labels import LabelReader
from watch import GRANARY_LINES, STOCK_X, crop, read_book

ROOT = Path(__file__).parent
QUEUE = Path(os.environ["TEMP"]) / "shcbridge"
user32 = ctypes.windll.user32
WM_KEYDOWN, WM_KEYUP = 0x100, 0x101

VK = {"left": 0x25, "up": 0x26, "right": 0x27, "down": 0x28, "add": 0x6B, "subtract": 0x6D,
      "space": 0x20, "enter": 0x0D, "esc": 0x1B, "tab": 0x09, "shift": 0x10, "ctrl": 0x11,
      "home": 0x24, "end": 0x23, "pageup": 0x21, "pagedown": 0x22, "delete": 0x2E,
      **{f"f{i}": 0x6F + i for i in range(1, 13)}}


def key_lparam(vk, up):
    scan = user32.MapVirtualKeyW(vk, 0)
    ext = vk in (0x25, 0x26, 0x27, 0x28, 0x24, 0x23, 0x21, 0x22, 0x2E)
    lp = 1 | (scan << 16) | (ext << 24)
    if up:
        lp |= (1 << 30) | (1 << 31)
    return lp


class Bridge:
    def __init__(self):
        self.digits, self.labels = DigitReader(), LabelReader()
        self.last = None

    def look(self, settle=0.0):
        if settle:
            time.sleep(settle)
        self.last = window.grab()
        return self.last

    def key(self, name, secs=0.05):
        vk = VK.get(name.lower()) or ord(name.upper()[0])
        h = window.hwnd()
        user32.PostMessageW(h, WM_KEYDOWN, vk, key_lparam(vk, False))
        time.sleep(secs)
        user32.PostMessageW(h, WM_KEYUP, vk, key_lparam(vk, True))

    def open_panel(self, x, y, name):
        """Click a building; return the screen once its panel (title `name`) shows, else None."""
        for dx, dy in ((0, 0), (12, -8), (-12, 8)):
            window.post_click(40, 700, right=True); window.post_click(40, 700, right=True)
            window.post_move(x + dx, y + dy); time.sleep(0.15)
            window.post_click(x + dx, y + dy)
            img = self.look(0.35)
            if self.labels.title(img) == name:
                return img
        return None

    def run(self, cmd):
        op, *a = cmd.split()
        n = [float(v) if "." in v else int(v) for v in a if v.lstrip("-").replace(".", "").isdigit()]
        if op == "ping":
            return "pong"
        if op == "games":          # [[hwnd, pid], ...]
            return [[int(h), pid] for h, pid in window.windows()]
        if op == "target":         # target PID | target none: which game window to drive
            window.TARGET_PID = None if a[0] == "none" else int(a[0])
            return window.TARGET_PID
        if op == "click":
            window.post_click(n[0], n[1], hold=n[2] if len(n) > 2 else 0.08); return "ok"
        if op == "drag":           # drag X0 Y0 X1 Y1: left button down, move, up
            window.post_drag(n[0], n[1], n[2], n[3]); return "ok"
        if op == "rclick":
            window.post_click(n[0], n[1], right=True); return "ok"
        if op == "move":
            window.post_move(n[0], n[1]); return "ok"
        if op == "deselect":
            window.post_click(40, 700, right=True); window.post_click(40, 700, right=True); return "ok"
        if op == "key":
            self.key(a[0], float(a[1]) if len(a) > 1 else 0.05); return "ok"
        if op == "wait":
            time.sleep(n[0]); return "ok"
        if op == "grab":
            img = self.look()
            path = ROOT / "atlas" / "raw" / f"{a[0] if a else 'blive'}.png"
            cv2.imwrite(str(path), img); return str(path)
        if op == "book":
            return read_book(self.look(), self.digits)
        if op == "title":
            return self.labels.title(self.look())
        if op == "granary":
            img = self.open_panel(n[0], n[1], "granary")
            out = None if img is None else {k: self.digits.read_int(crop(img, b), "text", word_only=True)
                                            for k, b in GRANARY_LINES.items()}
            self.run("deselect"); return out
        if op == "stockpile":
            img = self.open_panel(n[0], n[1], "stockpile")
            out = None if img is None else {k: self.digits.read_int(img[724:752, x - 27:x + 27], "panel")
                                            for k, x in STOCK_X.items()}
            self.run("deselect"); return out
        if op == "diff":   # how much the picture changed since the last look (0..255)
            before = self.last if self.last is not None else self.look()
            after = self.look(n[0] if n else 0.3)
            return round(float(cv2.absdiff(before, after).mean()), 2)
        raise ValueError(f"unknown command {op!r}")


def main():
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
    QUEUE.mkdir(exist_ok=True)
    for f in QUEUE.glob("*"):
        f.unlink()
    b = Bridge()
    print("bridge up, queue", QUEUE, flush=True)
    while True:
        reqs = sorted(QUEUE.glob("req-*.json"))
        if not reqs:
            time.sleep(0.01)
            continue
        for req in reqs:
            try:
                cmds = json.loads(req.read_text())
            except (OSError, ValueError):
                continue    # still being written
            req.unlink()
            t0, out = time.time(), []
            for c in cmds:
                try:
                    out.append(b.run(c))
                except SystemExit as e:      # game window gone (closed or restarting): report, keep serving
                    out.append({"error": str(e)})
                    break
                except Exception as e:
                    out.append({"error": f"{type(e).__name__}: {e}", "trace": traceback.format_exc(limit=2)})
                    break
            res = QUEUE / req.name.replace("req-", "res-")
            tmp = res.with_suffix(".tmp")
            tmp.write_text(json.dumps({"results": out, "ms": round((time.time() - t0) * 1000)}))
            tmp.replace(res)


if __name__ == "__main__":
    main()
