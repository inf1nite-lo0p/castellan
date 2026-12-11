"""Look at and operate the game like a player: open panels, read them, change settings.

Every action checks the screen afterwards (e.g. that the panel that opened really is the
granary). If what it sees is not what it expected, it raises GameMismatch instead of
clicking blindly: usually the camera moved, or a unit was in the way.
"""
import json
import time
from pathlib import Path

import cv2

from . import screen
from .digits import DigitReader
from .labels import (FULL_RATIONS, RATION_BOWLS, LabelReader, colour_sign,
                     popularity_reasons)

ROOT = Path(__file__).resolve().parent.parent
ATLAS = json.loads((ROOT / "atlas" / "atlas.json").read_text())

BOOK = tuple(ATLAS["always_visible"]["advisor_book"]["click"])
BOOK_POPULARITY_PAGE = tuple(ATLAS["panels"]["book_overview"]["buttons"]["popularity"])
POPULARITY_BOX = (836, 674, 884, 699)
GOLD_BOX = (829, 701, 860, 718)
TAX_LEFT, TAX_RIGHT = (378, 700), (563, 700)
NEUTRAL = (40, 700)


KEEP_REF = ROOT / "atlas" / "labels" / "keep_ref.png"
KEEP_REF_AT = (395, 245)   # where keep_ref.png sat when calibration.json was made
MAP_AREA = (0, 60, 1024, 625)
MIN_KEEP_SCORE = 0.55


class GameMismatch(RuntimeError):
    pass


def find_keep(img, ref):
    """How far the camera moved since calibration: (dx, dy, score) of the keep picture."""
    x1, y1, x2, y2 = MAP_AREA
    res = cv2.matchTemplate(img[y1:y2, x1:x2], ref, cv2.TM_CCOEFF_NORMED)
    _, score, _, (x, y) = cv2.minMaxLoc(res)
    return x + x1 - KEEP_REF_AT[0], y + y1 - KEEP_REF_AT[1], float(score)


class Game:
    def __init__(self, mouse, cal):
        self.mouse = mouse
        self.cal = cal  # needs "keep" and "granary" screen positions for the current camera
        self.digits = DigitReader()
        self.labels = LabelReader()
        self.keep_ref = cv2.imread(str(KEEP_REF))
        self.offset = (0, 0)

    # ------------------------------------------------------------ basics
    def look(self, settle=0.5):
        self.mouse.move(*NEUTRAL)
        time.sleep(settle)
        return screen.grab()

    def deselect(self):
        """Right-click twice on the panel: drops any selected unit, building or open window."""
        self.mouse.move(*NEUTRAL)
        self.mouse.right_click()
        self.mouse.right_click()

    def track_camera(self):
        """Find the keep on screen; building positions follow it when the camera moves."""
        dx, dy, score = find_keep(self.look(0.2), self.keep_ref)
        if score < MIN_KEEP_SCORE:
            raise GameMismatch(f"can't see the keep on screen (match {score:.2f}): scroll back to it")
        if (dx, dy) != self.offset:
            print(f"   (camera moved: keep found {dx:+d},{dy:+d} px from calibration)")
            self.offset = (dx, dy)

    # alternative spots on each building, tried in turn when a walking peasant is in the way
    CLICK_SPOTS = {"keep": [(0, 0), (40, -15), (60, -30)], "granary": [(0, 0), (-4, 10), (6, -8)]}

    def open_building(self, name):
        seen = None
        for dx, dy in self.CLICK_SPOTS.get(name, [(0, 0)]):
            self.deselect()
            self.track_camera()
            x, y = self.cal[name]
            self.mouse.click(x + self.offset[0] + dx, y + self.offset[1] + dy)
            img = self.look()
            seen = self.labels.title(img)
            if seen == name:
                return img
            print(f"   (clicked the {name}, got {seen!r}: something in the way, trying another spot)")
        raise GameMismatch(f"could not open the {name} after 3 tries (last panel: {seen!r})")

    # ------------------------------------------------------------ reading
    def corner(self, img=None):
        """Popularity and gold from the advisor's book (always visible, no clicks)."""
        img = screen.grab() if img is None else img
        x1, y1, x2, y2 = POPULARITY_BOX
        pop = self.digits.read_int(img[y1:y2, x1:x2], "book_big")
        x1, y1, x2, y2 = GOLD_BOX
        gold = self.digits.read_int(img[y1:y2, x1:x2], "book")
        colour = colour_sign(img, ((POPULARITY_BOX[0] + POPULARITY_BOX[2]) // 2,
                                   (POPULARITY_BOX[1] + POPULARITY_BOX[3]) // 2))
        return {"popularity": pop, "popularity_red": colour < 0, "gold": gold}

    def reasons(self):
        """Why popularity moves: +1 / 0 / -1 per factor, from the book's popularity page."""
        self.deselect()
        self.mouse.click(*BOOK)
        time.sleep(0.4)
        self.mouse.click(*BOOK_POPULARITY_PAGE)
        img = self.look()
        result = popularity_reasons(img)
        self.deselect()
        return result

    def tax(self):
        level = self.labels.tax_level(self.open_building("keep"))
        if level is None:
            raise GameMismatch("keep panel open but the tax label is unreadable")
        return level

    def rations(self):
        level = self.labels.ration_level(self.open_building("granary"))
        if level is None:
            raise GameMismatch("granary panel open but the rations label is unreadable")
        return level

    # ------------------------------------------------------------ acting
    def set_tax(self, target):
        current = self.tax()
        arrow = TAX_RIGHT if target > current else TAX_LEFT
        for _ in range(abs(target - current)):
            self.mouse.click(*arrow)
        got = self.labels.tax_level(self.look())
        if got != target:
            raise GameMismatch(f"wanted tax level {target}, the keep shows {got}")
        self.deselect()
        return current, got

    def set_rations(self, target):
        current = self.rations()
        if target != current:
            self.mouse.click(*RATION_BOWLS[target])
        got = self.labels.ration_level(self.look())
        if got != target:
            raise GameMismatch(f"wanted ration level {target}, the granary shows {got}")
        self.deselect()
        return current, got


__all__ = ["Game", "GameMismatch", "FULL_RATIONS"]
