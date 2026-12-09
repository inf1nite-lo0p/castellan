"""The game in a window (cnc-ddraw, windowed 1024x768): capture it and click it without the real mouse.

grab() uses PrintWindow, so it works while other windows cover the game.
post_click() sends mouse messages straight to the game window; the user's cursor is untouched.
"""
import ctypes
import ctypes.wintypes as W
import time

import numpy as np

user32, gdi32 = ctypes.windll.user32, ctypes.windll.gdi32
WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP = 0x200, 0x201, 0x202, 0x204, 0x205
MK_LBUTTON, MK_RBUTTON = 1, 2
W_, H_ = 1024, 768


class _BIH(ctypes.Structure):
    _fields_ = [("biSize", W.DWORD), ("biWidth", W.LONG), ("biHeight", W.LONG), ("biPlanes", W.WORD),
                ("biBitCount", W.WORD), ("biCompression", W.DWORD), ("biSizeImage", W.DWORD),
                ("x", W.LONG), ("y", W.LONG), ("c1", W.DWORD), ("c2", W.DWORD)]


# With several games running, the process whose window to use (None: the first one found).
TARGET_PID = None


def windows():
    """[(hwnd, pid)] of every game window."""
    out, h = [], None
    while True:
        h = user32.FindWindowExW(None, h, None, "Crusader")
        if not h:
            return out
        pid = ctypes.c_ulong()
        user32.GetWindowThreadProcessId(h, ctypes.byref(pid))
        out.append((h, pid.value))


def hwnd():
    for h, pid in windows():
        if TARGET_PID is None or pid == TARGET_PID:
            return h
    raise SystemExit(f'Game window "Crusader" not found (target pid {TARGET_PID})')


def grab():
    """BGR image of the game window, even when covered."""
    h = hwnd()
    hdc = user32.GetWindowDC(h)
    mdc = gdi32.CreateCompatibleDC(hdc)
    bmp = gdi32.CreateCompatibleBitmap(hdc, W_, H_)
    old = gdi32.SelectObject(mdc, bmp)
    user32.PrintWindow(h, mdc, 2)
    bi = _BIH(ctypes.sizeof(_BIH), W_, -H_, 1, 32, 0, 0, 0, 0, 0, 0)
    buf = ctypes.create_string_buffer(W_ * H_ * 4)
    gdi32.GetDIBits(mdc, bmp, 0, H_, buf, ctypes.byref(bi), 0)
    gdi32.SelectObject(mdc, old); gdi32.DeleteObject(bmp); gdi32.DeleteDC(mdc); user32.ReleaseDC(h, hdc)
    return np.frombuffer(buf, np.uint8).reshape(H_, W_, 4)[:, :, :3].copy()


def _lp(x, y):
    return (int(y) << 16) | (int(x) & 0xFFFF)


def post_move(x, y):
    user32.PostMessageW(hwnd(), WM_MOUSEMOVE, 0, _lp(x, y))


def post_click(x, y, hold=0.08, right=False):
    h = hwnd()
    down, up, mk = (WM_RBUTTONDOWN, WM_RBUTTONUP, MK_RBUTTON) if right else (WM_LBUTTONDOWN, WM_LBUTTONUP, MK_LBUTTON)
    user32.PostMessageW(h, WM_MOUSEMOVE, 0, _lp(x, y)); time.sleep(0.05)
    user32.PostMessageW(h, down, mk, _lp(x, y)); time.sleep(hold)
    user32.PostMessageW(h, up, 0, _lp(x, y))


def post_drag(x0, y0, x1, y1, steps=12, pause=0.03):
    """Press the left button at (x0, y0), move to (x1, y1) in steps, release there."""
    h = hwnd()
    user32.PostMessageW(h, WM_MOUSEMOVE, 0, _lp(x0, y0)); time.sleep(0.05)
    user32.PostMessageW(h, WM_LBUTTONDOWN, MK_LBUTTON, _lp(x0, y0)); time.sleep(0.1)
    for i in range(1, steps + 1):
        x, y = round(x0 + (x1 - x0) * i / steps), round(y0 + (y1 - y0) * i / steps)
        user32.PostMessageW(h, WM_MOUSEMOVE, MK_LBUTTON, _lp(x, y)); time.sleep(pause)
    time.sleep(0.1)
    user32.PostMessageW(h, WM_LBUTTONUP, 0, _lp(x1, y1))
