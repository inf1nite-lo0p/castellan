"""Windows helpers: DPI awareness, finding/focusing the game window, kill switch."""
import ctypes
import threading
import time
from ctypes import wintypes

from pynput import keyboard

user32 = ctypes.windll.user32

GAME_TITLE = "Crusader"  # exact window title of Stronghold Crusader


def make_dpi_aware():
    """Without this, Windows display scaling (125%, 150%) makes every coordinate wrong."""
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except (AttributeError, OSError):
        user32.SetProcessDPIAware()


def find_game_window():
    hwnd = user32.FindWindowW(None, GAME_TITLE)
    return hwnd or None


def focus_game():
    hwnd = find_game_window()
    if not hwnd:
        raise SystemExit(f'Game window "{GAME_TITLE}" not found. Is Stronghold Crusader running?')
    user32.ShowWindow(hwnd, 9)  # SW_RESTORE
    user32.SetForegroundWindow(hwnd)
    time.sleep(0.5)
    return hwnd


def game_rect():
    hwnd = find_game_window()
    if not hwnd:
        return None
    r = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


class KillSwitch:
    """Press F12 at any time to stop the bot."""

    def __init__(self, key=keyboard.Key.f12):
        self.key = key
        self.stopped = threading.Event()
        self._listener = keyboard.Listener(on_press=self._on_press)
        self._listener.daemon = True
        self._listener.start()

    def _on_press(self, key):
        if key == self.key:
            print("\n[F12] stop requested")
            self.stopped.set()

    def check(self):
        if self.stopped.is_set():
            raise KeyboardInterrupt("kill switch")
