"""Check the digit reader against every atlas screenshot whose numbers are known.

    python test_digits.py
"""
import cv2

from harvest_digits import GOLD, POPULARITY, RAW
from shcbot.digits import DigitReader

GOLD_VALUES = {
    "back_to_castle_tab": 7940, "back_to_castle_tab_2": 8000, "book_army": 8000, "book_close": 7916,
    "book_fear_factor": 8000, "book_food": 8000, "book_open": 7911, "book_popularity": 8000,
    "book_population": 8000, "book_religion": 8000, "book_stores": 8000, "book_weapons": 8000,
    "granary_selected": 8000, "keep_selected": 7921, "stockpile_selected": 7934, "tab_castle": 7690,
    "tab_farm": 7790, "tab_food": 7905, "tab_industry": 7740, "tab_town": 7850, "tab_weapons": 7900,
}
STOCKPILE = {"wood": (150, 180, 95), "stone": (262, 300, 50), "iron": (322, 356, 0)}


def crop(name, box):
    x1, y1, x2, y2 = box
    return cv2.imread(str(RAW / f"{name}.png"))[y1:y2, x1:x2]


def main():
    reader = DigitReader()
    ok = total = 0

    def check(label, got, want):
        nonlocal ok, total
        total += 1
        ok += got == want
        print(f"{'ok  ' if got == want else 'FAIL'} {label}: read {got}, expected {want}")

    for name, gold in GOLD_VALUES.items():
        check(f"{name} gold", reader.read_int(crop(name, GOLD), "book"), gold)
        check(f"{name} popularity", reader.read_int(crop(name, POPULARITY), "book_big"), 100)
    for name, pop in {"btn_swirl": 90, "btn_horn": 90, "tour3_end": 86, "granary_bowl2": 94}.items():
        check(f"{name} popularity (unseen)", reader.read_int(crop(name, POPULARITY), "book_big"), pop)
    for item, (x1, x2, want) in STOCKPILE.items():
        check(f"stockpile {item}", reader.read_int(crop("stockpile_selected", (x1, 724, x2, 752)), "panel"), want)
    check("granary food units", reader.read_int(crop("granary_selected", (132, 693, 200, 713)), "text", True), 58)
    check("granary months", reader.read_int(crop("granary_selected", (132, 713, 200, 733)), "text", True), 36)
    print(f"\n{ok}/{total} correct")


if __name__ == "__main__":
    main()


def test_unknown_digit():
    """A number containing a digit we have no template for must read as None, never a guess."""
    import numpy as np
    from shcbot import digits
    reader = DigitReader()
    img = crop("extra_pop97", POPULARITY)  # "98"
    saved = reader.templates["book_big"]
    reader.templates["book_big"] = [(c, t) for c, t in saved if c != "8"]  # pretend we never saw an 8
    reader._save_unknown = lambda *a: None
    got = reader.read_int(img, "book_big")
    reader.templates["book_big"] = saved
    print(f"{'ok  ' if got is None else 'FAIL'} unknown digit gives None: got {got}")


test_unknown_digit()
