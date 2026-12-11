"""Read numbers from the game's screen.

The game draws every digit from a fixed bitmap font, so a digit looks pixel-for-pixel the same
each time. The reader slides each known digit image ("template") across the number and keeps the
best non-overlapping matches. That also works when digits touch, which they do in italic fonts.

The game uses several number fonts; each has its own templates in atlas/digits/<font>/:
  panel    - black digits in panels (stockpile, army, food, weapons)
  text     - black serif digits inside sentences (granary: "58 units of food.")
  book     - green (good) or red (bad) italic digits in the advisor's book (gold, population)
  book_big - the same font, larger: popularity in the advisor's book
  pop      - the same ink, wider digits: population / housing ("13/16") in the advisor's book
"""
from pathlib import Path

import cv2
import numpy as np

DIGITS_DIR = Path(__file__).resolve().parent.parent / "atlas" / "digits"
FONTS = ("panel", "text", "book", "book_big", "pop")
MIN_MATCH = 0.70      # template match score (0..1) needed to count as a digit
BOOK_SLANT = 0.3      # the book font leans right by ~0.3 px per px of height
PITCH = {"panel": 0.62, "text": 0.62, "book": 0.42, "book_big": 0.75, "pop": 0.6}  # digit width / height


def ink_mask(img, font):
    """Boolean mask of the pixels that belong to the digits (book digits are also un-slanted)."""
    if font in ("book", "book_big", "pop"):
        # ink is green (or red when things go badly); the page is pale yellow, the coins orange
        hsv = cv2.cvtColor(img, cv2.COLOR_BGR2HSV).astype(np.int16)
        hue, sat = hsv[:, :, 0], hsv[:, :, 1]
        green = (hue >= 33) & (hue <= 90) & (sat > 70)
        red = ((hue <= 6) | (hue >= 170)) & (sat > 110)
        mask = (green | red).astype(np.uint8)
        k = 3 if font == "book_big" else 2
        mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, np.ones((k, k), np.uint8))
        h, w = mask.shape
        shear = np.float32([[1, BOOK_SLANT, 0], [0, 1, 0]])  # push the bottom right: italic -> upright
        mask = cv2.warpAffine(mask, shear, (w + int(BOOK_SLANT * h) + 1, h), flags=cv2.INTER_NEAREST)
        return mask > 0
    return img.astype(np.int16).mean(axis=2) < 75


# ---------------------------------------------------------------- segmentation (for harvesting)

def split_wide(mask, box, pitch):
    """Cut a blob of touching digits at the thinnest columns, guessing the count from the pitch."""
    x1, y1, x2, y2 = box
    w, h = x2 - x1, y2 - y1
    n = max(1, round(w / (pitch * h)))
    if n == 1:
        return [box]
    cols = mask[y1:y2, x1:x2].sum(axis=0)
    cuts = [0]
    for k in range(1, n):
        centre = round(k * w / n)
        lo, hi = max(cuts[-1] + 2, centre - 2), min(w - 2, centre + 3)
        cuts.append(lo + int(np.argmin(cols[lo:hi])) if hi > lo else centre)
    cuts.append(w)
    return [[x1 + a, y1, x1 + b, y2] for a, b in zip(cuts, cuts[1:]) if b - a >= 2]


def glyph_boxes(mask, font="panel"):
    """Digit-sized blobs of ink sorted left to right; noise dropped, touching digits split."""
    n, _, stats, _ = cv2.connectedComponentsWithStats(mask.astype(np.uint8), connectivity=8)
    boxes = [[x, y, x + w, y + h] for x, y, w, h, area in stats[1:] if area >= 4 and h >= 4]
    if not boxes:
        return []
    # digits are the tallest things in a number box: drop specks, stains and punctuation
    tallest = max(b[3] - b[1] for b in boxes)
    boxes = [b for b in boxes if b[3] - b[1] >= 0.7 * tallest and b[2] - b[0] <= 8 * tallest]
    # icons and borders touch the left edge of the crop and are wider than a digit
    boxes = [b for b in boxes if not (b[0] == 0 and b[2] - b[0] > tallest)]
    boxes.sort()
    merged = []  # pieces of one broken glyph sit on top of each other: join them
    for box in boxes:
        if merged:
            last = merged[-1]
            overlap = min(last[2], box[2]) - max(last[0], box[0])
            if overlap > 0.5 * min(last[2] - last[0], box[2] - box[0]):
                merged[-1] = [min(last[0], box[0]), min(last[1], box[1]),
                              max(last[2], box[2]), max(last[3], box[3])]
                continue
        merged.append(box)
    return [piece for b in merged for piece in split_wide(mask, b, PITCH[font])]


def first_word(boxes):
    """Keep the leading run of glyphs (stops at the first space)."""
    if not boxes:
        return boxes
    height = max(b[3] - b[1] for b in boxes)
    word = [boxes[0]]
    for box in boxes[1:]:
        if box[0] - word[-1][2] > 0.3 * height:
            break
        word.append(box)
    return word


def crop_glyph(mask, box):
    """The glyph's own pixels, trimmed to its ink."""
    x1, y1, x2, y2 = box
    g = mask[y1:y2, x1:x2]
    rows, cols = np.where(g.any(axis=1))[0], np.where(g.any(axis=0))[0]
    if len(rows) == 0:
        return None
    return g[rows[0]:rows[-1] + 1, cols[0]:cols[-1] + 1].astype(np.uint8)


def save_template(glyph, font, char):
    out = DIGITS_DIR / font
    out.mkdir(parents=True, exist_ok=True)
    n = len(list(out.glob(f"{char}_*.png")))
    cv2.imwrite(str(out / f"{char}_{n:02d}.png"), glyph * 255)


# ---------------------------------------------------------------- reading

class DigitReader:
    def __init__(self):
        self.templates = {font: [] for font in FONTS}
        for font in FONTS:
            for path in sorted((DIGITS_DIR / font).glob("*.png")):
                img = cv2.imread(str(path), cv2.IMREAD_GRAYSCALE)
                pad = cv2.copyMakeBorder((img > 127).astype(np.float32), 1, 1, 1, 1,
                                         cv2.BORDER_CONSTANT, value=0)
                char = path.name[0]
                self.templates[font].append(("/" if char == "s" else char, pad))

    def matches(self, mask, font):
        """All confident digit matches as (x1, x2, char, score), best first."""
        found = []
        image = cv2.copyMakeBorder(mask.astype(np.float32), 2, 2, 2, 2, cv2.BORDER_CONSTANT, value=0)
        for char, tmpl in self.templates[font]:
            th, tw = tmpl.shape
            if th > image.shape[0] or tw > image.shape[1]:
                continue
            res = cv2.matchTemplate(image, tmpl, cv2.TM_CCOEFF_NORMED)
            ys, xs = np.where(res >= MIN_MATCH)
            for y, x in zip(ys, xs):
                found.append((x - 2, x - 2 + tw, char, float(res[y, x])))
        found.sort(key=lambda m: -m[3])
        return found

    def read(self, img, font, word_only=False, allowed=None):
        """Return (text, worst_score); '' if nothing matched. allowed: characters that may appear."""
        mask = ink_mask(img, font)
        kept = []
        for x1, x2, char, score in self.matches(mask, font):
            if allowed is not None and char not in allowed:
                continue
            width = x2 - x1
            # a digit may overlap its neighbour a little (italics), never by much
            # the "/" leans over its neighbours more than any digit does
            if all(min(x2, k[1]) - max(x1, k[0]) <= (0.5 if "/" in (char, k[2]) else 0.35)
                   * min(width, k[1] - k[0]) for k in kept):
                kept.append((x1, x2, char, score))
        kept.sort()
        if word_only and kept:
            height = mask.shape[0]
            word = [kept[0]]
            for m in kept[1:]:
                if m[0] - word[-1][1] > 0.3 * height:
                    break
                word.append(m)
            kept = word
        text = "".join(m[2] for m in kept)
        # ink that no match explains = a digit we have never seen: answer "unknown", never guess
        cols = np.where(mask.any(axis=0))[0]
        if word_only and len(cols):
            # the first word is the run of ink from the first column until a gap wider than a
            # space; unmatched ink inside it (an unknown digit) must still count as unexplained
            gap = 3  # px: digits sit 0-2 px apart, a space is wider
            end = cols[0]
            for c in cols[1:]:
                if c - end > gap:
                    break
                end = c
            cols = cols[cols <= end]
        covered = np.zeros(mask.shape[1], bool)
        for x1, x2, _, _ in kept:
            covered[max(0, x1):max(0, x2)] = True
        if int((~covered[cols]).sum()) > 2:
            self._save_unknown(img, font)
            return text + "?", 0.0
        return text, min((m[3] for m in kept), default=0.0)

    @staticmethod
    def _save_unknown(img, font):
        out = DIGITS_DIR / "unknown" / font
        out.mkdir(parents=True, exist_ok=True)
        cv2.imwrite(str(out / f"{len(list(out.glob('*.png'))):04d}.png"), img)

    def read_ratio(self, img, font="pop"):
        """'13/16' -> (13, 16), or None (population / housing in the advisor's book)."""
        text, _ = self.read(img, font)
        if text.count("/") != 1:
            return None
        a, _, b = text.partition("/")
        return (int(a), int(b)) if a.isdigit() and b.isdigit() else None

    def read_int(self, img, font, word_only=False):
        """The number, or None if nothing readable was found."""
        # a plain number never has a "/": without this an italic 7 can match the slash
        text, _ = self.read(img, font, word_only, allowed="0123456789")
        return int(text) if text.isdigit() else None
