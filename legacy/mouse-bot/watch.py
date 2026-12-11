"""Watch the advisor's book and the date, and log how things change (for measuring the economy).

    python watch.py --seconds 120 --every 2 --tag hovels      # -> runs/watch-<tag>-<time>.jsonl

Each line: real seconds since start, months passed (counted when the date text changes),
popularity, gold, people, housing. Read-only: it never clicks or presses anything.
"""
import argparse
import json
import time
from datetime import datetime
from pathlib import Path

import numpy as np

from shcbot import screen
from shcbot.digits import DigitReader
from shcbot.win import KillSwitch, make_dpi_aware

ROOT = Path(__file__).parent
POPULARITY_BOX = (836, 674, 884, 699)
GOLD_BOX = (829, 701, 860, 718)        # 4-digit gold: narrow "book" digits
GOLD_BOX_WIDE = (826, 700, 868, 718)   # gold under 1000: wide "pop" digits
POPULATION_BOX = (826, 717, 870, 734)
POPULATION_BOX_WIDE = (818, 717, 878, 734)   # "42/74" overflows the tight box; the wide one
                                             # catches red page marks on short numbers, so try both
DATE_BOX = (395, 742, 480, 764)


def crop(img, box):
    x1, y1, x2, y2 = box
    return img[y1:y2, x1:x2]


def read_gold(img, reader):
    # 4-digit gold is drawn narrow ("book"); the wide box would read only part of it (1075 -> 107)
    narrow = reader.read_int(crop(img, GOLD_BOX), "book")
    if narrow is not None and narrow >= 1000:
        return narrow
    g = reader.read_int(crop(img, GOLD_BOX_WIDE), "pop")
    return g if g is not None else narrow


def read_book(img, reader):
    people = reader.read_ratio(crop(img, POPULATION_BOX_WIDE)) or reader.read_ratio(crop(img, POPULATION_BOX))
    return {
        "popularity": reader.read_int(crop(img, POPULARITY_BOX), "book_big"),
        "gold": read_gold(img, reader),
        "people": people[0] if people else None,
        "housing": people[1] if people else None,
    }


class MonthCounter:
    """Counts months by watching the date text change (no need to read it)."""

    def __init__(self):
        self.last, self.months = None, 0

    def update(self, img):
        d = crop(img, DATE_BOX).astype(np.int16)
        if self.last is not None and float(np.mean(np.abs(d - self.last))) > 4:
            self.months += 1
        self.last = d
        return self.months


GRANARY_LINES = {"food": (132, 693, 200, 713), "months": (132, 713, 200, 733), "types": (132, 733, 200, 753)}


def read_granary(mouse, xy, reader):
    """Click the granary, read its three text lines, close it again."""
    mouse.move(40, 700); mouse.right_click(); mouse.right_click()
    mouse.move(*xy); time.sleep(0.3)    # rest on it first: a bare click on the map sometimes does nothing
    mouse.click(*xy)
    mouse.move(40, 700)
    time.sleep(0.5)
    img = screen.grab()
    out = {k: reader.read_int(crop(img, b), "text", word_only=True) for k, b in GRANARY_LINES.items()}
    mouse.right_click(); mouse.right_click()
    return out


STOCK_X = {"wood": 165, "hops": 218, "stone": 278, "iron": 338, "pitch": 398, "wheat": 458, "ale": 518, "flour": 578}


def read_stockpile(mouse, xy, reader):
    """Click the stockpile, read the eight counts under the goods, close it again."""
    mouse.move(40, 700); mouse.right_click(); mouse.right_click()
    mouse.move(*xy); time.sleep(0.3)    # rest on it first: a bare click on the map sometimes does nothing
    mouse.click(*xy)
    mouse.move(40, 700)
    time.sleep(0.5)
    img = screen.grab()
    out = {k: reader.read_int(img[724:752, x - 27:x + 27], "panel") for k, x in STOCK_X.items()}
    mouse.right_click(); mouse.right_click()
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seconds", type=float, default=120)
    ap.add_argument("--every", type=float, default=2)
    ap.add_argument("--tag", default="watch")
    ap.add_argument("--granary", help="X,Y of the granary: also read its food every --granary-every s")
    ap.add_argument("--granary-every", type=float, default=13)
    ap.add_argument("--stockpile", help="X,Y of the stockpile: also read goods with the granary")
    args = ap.parse_args()
    make_dpi_aware()
    kill = KillSwitch()
    reader, months = DigitReader(), MonthCounter()
    out = ROOT / "runs" / f"watch-{args.tag}-{datetime.now():%H%M%S}.jsonl"
    out.parent.mkdir(exist_ok=True)
    mouse = None
    if args.granary or args.stockpile:
        from shcbot.mouse import Mouse
        from shcbot.win import focus_game
        mouse = Mouse(kill, speed=2.5)
        focus_game()
        gxy = tuple(int(v) for v in args.granary.split(",")) if args.granary else None
        sxy = tuple(int(v) for v in args.stockpile.split(",")) if args.stockpile else None
    t0, last, last_g = time.time(), None, -1e9
    with out.open("w") as f:
        while time.time() - t0 < args.seconds:
            kill.check()
            img = screen.grab()
            row = {"t": round(time.time() - t0, 1), "month": months.update(img), **read_book(img, reader)}
            if mouse and time.time() - last_g >= args.granary_every:
                if gxy:
                    row.update(read_granary(mouse, gxy, reader))
                if sxy:
                    stock = read_stockpile(mouse, sxy, reader)
                    row.update({k: v for k, v in stock.items() if v != 0 or k == "wood"})
                last_g = time.time()
            f.write(json.dumps(row) + "\n")
            f.flush()
            key = {k: v for k, v in row.items() if k not in ("t", "food", "months", "types", "wood")}
            if "food" in row or "wood" in row:
                print(row)
                last = key
                continue
            if key != last:
                print(row)
                last = key
            time.sleep(args.every)
    print("log:", out)


if __name__ == "__main__":
    main()
