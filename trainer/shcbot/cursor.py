"""Measure how far the game's own cursor has drifted from the Windows cursor.

The game builds its cursor from mouse movements, so after a while it no longer sits exactly
where the bot moved the Windows cursor. The bottom panel's six tabs are a safe ruler: clicking
them only switches menus. Clicking across the tab row and noting where the opened tab changes
tells how far off the game's cursor is horizontally.
"""
import time
from pathlib import Path

import cv2
import numpy as np

from . import screen

RAW = Path(__file__).resolve().parent.parent / "atlas" / "raw"
TABS = ["castle", "industry", "farm", "town", "weapons", "food"]
TAB_X = [149, 185, 221, 257, 293, 329]
TAB_Y = 748
PANEL = (130, 640, 620, 735)       # where each tab's building buttons are drawn


class TabReader:
    def __init__(self):
        x1, y1, x2, y2 = PANEL
        self.refs = []
        for name in TABS:
            img = cv2.imread(str(RAW / f"tab_{name}.png"))
            self.refs.append(cv2.cvtColor(img[y1:y2, x1:x2], cv2.COLOR_BGR2GRAY).astype(np.float32))

    def which(self, img):
        """Index of the tab whose menu is showing, or None."""
        x1, y1, x2, y2 = PANEL
        cur = cv2.cvtColor(img[y1:y2, x1:x2], cv2.COLOR_BGR2GRAY).astype(np.float32)
        diffs = [float(np.mean(np.abs(cur - r))) for r in self.refs]
        best = int(np.argmin(diffs))
        return best if diffs[best] < 25 else None


def tab_scan(mouse, xs, y=TAB_Y, reader=None, settle=0.35):
    """Click each x on the tab row; return [(x, tab index or None)]."""
    reader = reader or TabReader()
    out = []
    for x in xs:
        mouse.click(x, y)
        mouse.move(40, 700)
        time.sleep(settle)
        out.append((x, reader.which(screen.grab())))
    return out


def horizontal_drift(scan):
    """Estimate drift from where the opened tab switches between neighbours.

    The true boundary between tab i and i+1 is halfway between their centres. If the switch
    happens at x_click, the game's cursor was at boundary when Windows was at x_click:
    drift = boundary - x_click (game cursor = windows cursor + drift).
    """
    estimates = []
    for (xa, ta), (xb, tb) in zip(scan, scan[1:]):
        if ta is not None and tb is not None and tb == ta + 1:
            boundary = (TAB_X[ta] + TAB_X[tb]) / 2
            estimates.append(boundary - (xa + xb) / 2)
    return float(np.median(estimates)) if estimates else None
