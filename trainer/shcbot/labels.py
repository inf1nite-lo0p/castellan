"""Recognise fixed UI labels (tax level, ration level, panel title) by comparing images."""
from pathlib import Path

import cv2
import numpy as np

LABELS_DIR = Path(__file__).resolve().parent.parent / "atlas" / "labels"

TAX_BOX = (335, 728, 600, 756)       # "No taxes"  +1   (keep panel)
RATION_BOX = (480, 618, 662, 664)    # "Full rations"  0   (granary panel)
TITLE_BOX = (130, 622, 280, 662)     # "Stone Keep" / "Granary" / "Stockpile"

TAX_NAMES = ["generous bribe", "large bribe", "small bribe", "no taxes", "low", "average", "high",
             "mean", "extortionate", "downright cruel", "even crueler", "crueler than cruel"]
TAX_POPULARITY = [7, 5, 3, 1, -2, -4, -6, -8, -12, -16, -20, -24]
TAX_GOLD_PER_10 = [-10, -8, -6, 0, 8, 12, 14, 18, 20, 24, 26, 30]
NO_TAXES = 3

RATION_NAMES = ["none", "half", "full", "extra", "double"]
RATION_POPULARITY = [-8, -4, 0, 4, 8]
FULL_RATIONS = 2
# granary bowl to click for each ration level (index as RATION_NAMES)
RATION_BOWLS = [(450, 743), (413, 693), (480, 660), (540, 693), (515, 743)]

MIN_LABEL_SCORE = 0.75


def _load(folder):
    out = []
    for path in sorted((LABELS_DIR / folder).glob("*.png")):
        out.append((path.stem, cv2.imread(str(path), cv2.IMREAD_GRAYSCALE)))
    return out


def _crop(screen, box):
    x1, y1, x2, y2 = box
    return cv2.cvtColor(screen[y1:y2, x1:x2], cv2.COLOR_BGR2GRAY)


class LabelReader:
    def __init__(self):
        self.tax = _load("tax")
        self.rations = _load("rations")
        self.titles = _load("title")

    @staticmethod
    def _best(crop, items):
        best_name, best = None, -1.0
        for name, img in items:
            score = float(cv2.matchTemplate(crop, img, cv2.TM_CCOEFF_NORMED).max())
            if score > best:
                best_name, best = name, score
        return (best_name, best) if best >= MIN_LABEL_SCORE else (None, best)

    def title(self, screen):
        """Which panel is open at the bottom: 'keep', 'granary', 'stockpile' or None."""
        return self._best(_crop(screen, TITLE_BOX), self.titles)[0]

    def tax_level(self, screen):
        """0..11 (see TAX_NAMES), or None when the keep panel isn't showing."""
        name, _ = self._best(_crop(screen, TAX_BOX), self.tax)
        return int(name) if name is not None else None

    def ration_level(self, screen):
        """0..4 (see RATION_NAMES), or None when the granary panel isn't showing."""
        name, _ = self._best(_crop(screen, RATION_BOX), self.rations)
        return int(name) if name is not None else None


# ---------------------------------------------------------------- popularity reasons by colour

POPULARITY_FACTORS = {  # book -> popularity page: the mask next to each number is green/red/yellow
    "food": (275, 650), "tax": (280, 674), "crowding": (275, 698), "fear_factor": (275, 722),
    "religion": (435, 650), "ale": (435, 674), "coming_month": (495, 752),
}


def colour_sign(screen, xy):
    """+1 if the number/mask at xy is green, -1 if red, 0 if neutral (yellow / black)."""
    x, y = xy
    patch = screen[max(0, y - 10):y + 10, max(0, x - 18):x + 26]
    hsv = cv2.cvtColor(patch, cv2.COLOR_BGR2HSV).astype(np.int16)
    hue, sat, val = hsv[:, :, 0], hsv[:, :, 1], hsv[:, :, 2]
    strong = (sat > 110) & (val > 70)
    green = int(((hue >= 40) & (hue <= 85) & strong).sum())
    red = int((((hue <= 6) | (hue >= 170)) & strong).sum())
    if green > 12 and green > 2 * red:
        return 1
    if red > 12 and red > 2 * green:
        return -1
    return 0


def popularity_reasons(screen):
    return {name: colour_sign(screen, xy) for name, xy in POPULARITY_FACTORS.items()}
