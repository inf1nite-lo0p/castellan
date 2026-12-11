"""Cut digits out of atlas screenshots whose values are known, and save them as templates.

    python harvest_digits.py          # rebuild atlas/digits/<font>/ from the samples below

A sample is only used when the number of glyphs found equals the number of known digits,
so a bad crop box can never teach the reader a wrong digit.
"""
import shutil

import cv2

import numpy as np

from shcbot.digits import DIGITS_DIR, crop_glyph, first_word, glyph_boxes, ink_mask, save_template

RAW = DIGITS_DIR.parent / "raw"
GOLD = (829, 701, 860, 718)
POPULARITY = (836, 674, 884, 699)
POPULATION = (826, 717, 870, 734)   # "13/16" = people / housing

# (screenshot, (x1, y1, x2, y2), font, known digits, word_only)
SAMPLES = [
    ("stockpile_selected", (140, 724, 600, 752), "panel", "9505000000", False),
    ("book_stores", (200, 724, 600, 752), "panel", "9505000000", False),
    ("g2_stock", (140, 724, 600, 752), "panel", "650000000", False),
    ("g2_stock2", (138, 724, 192, 752), "panel", "103", False),
    ("eb_stock", (138, 724, 192, 752), "panel", "28", False),
    ("book_army", (195, 738, 610, 760), "panel", "5400000000", False),
    ("book_food", (280, 715, 570, 738), "panel", "00580", False),
    ("granary_selected", (132, 693, 200, 713), "text", "58", True),
    ("granary_selected", (132, 713, 200, 733), "text", "36", True),
    ("granary_selected", (132, 733, 200, 753), "text", "1", True),
    ("g2_granary", (132, 693, 200, 713), "text", "10", True),
    ("g2_granary", (132, 713, 200, 733), "text", "2", True),
    ("g2_gran2", (132, 693, 200, 713), "text", "33", True),
    ("g2_gran2", (132, 713, 200, 733), "text", "7", True),
    # crops the reader saved as unknown (atlas/digits/unknown/text), already cut to the line
    ("textcrop_19", (0, 0, 68, 20), "text", "19", True),
    ("textcrop_14", (0, 0, 68, 20), "text", "14", True),
    ("panelcrop_576", (0, 0, 54, 28), "panel", "576", False),
    ("run7_end", (826, 700, 868, 718), "pop", "754", False),   # the gold line's 7 differs from the people line's
    ("panelcrop_571", (0, 0, 54, 28), "panel", "571", False),
    ("panelcrop_17", (0, 0, 54, 28), "panel", "17", False),
    ("book_open", POPULARITY, "book_big", "100", False),
    ("btn_info_i", POPULARITY, "book_big", "94", False),
    ("btn_x_tool", POPULARITY, "book_big", "90", False),
    ("btn_crown", POPULARITY, "book_big", "86", False),
    ("extra_now4", POPULARITY, "book_big", "88", False),
    ("extra_gran", POPULARITY, "book_big", "93", False),
    ("extra_taxrestore", POPULARITY, "book_big", "84", False),
    ("extra_rations2", POPULARITY, "book_big", "95", False),
    ("back_to_castle_tab", GOLD, "book", "7940", False),
    ("book_close", GOLD, "book", "7916", False),
    ("book_open", GOLD, "book", "7911", False),
    ("book_army", GOLD, "book", "8000", False),
    ("keep_selected", GOLD, "book", "7921", False),
    ("stockpile_selected", GOLD, "book", "7934", False),
    ("tab_castle", GOLD, "book", "7690", False),
    ("tab_farm", GOLD, "book", "7790", False),
    ("tab_food", GOLD, "book", "7905", False),
    ("tab_industry", GOLD, "book", "7740", False),
    ("tab_town", GOLD, "book", "7850", False),
    ("tab_weapons", GOLD, "book", "7900", False),
    # population / housing ("s" = the "/" glyph)
    ("fb_keep1_ghost", POPULATION, "pop", "0s0", False),
    ("fb_gran_ghost", POPULATION, "pop", "2s8", False),
    ("speed_plus1", POPULATION, "pop", "7s8", False),
    ("hovel_ghost", POPULATION, "pop", "8s8", False),
    ("cost_apothecary", POPULATION, "pop", "4s8", False),
    ("hovel_placed", POPULATION, "pop", "9s16", False),
    ("fb_pop_13_16", POPULATION, "pop", "13s16", False),
    ("g2_pop41", POPULATION, "pop", "40s50", False),
    ("fb_74_0_25_32", POPULARITY, "book_big", "74", False),
    ("g2_gold", (826, 700, 868, 718), "pop", "155", False),   # gold under 1000 uses the wide font
    ("g2_gold2", (826, 700, 868, 718), "pop", "346", False),
    ("g2_chapel_after", (826, 700, 868, 718), "pop", "116", False),
    ("hovel_placed", POPULARITY, "book_big", "92", False),
] 

# Glyphs the automatic splitter gets wrong (touching or broken digits): cut by column range.
# (screenshot, box, font, char, (first column, last column + 1) inside the box)
HAND = [
    ("fb_74_0_25_32", GOLD, "book", "0", (22, 32)),        # a lone red 0 is wider than usual
    ("fb_74_0_25_32", POPULATION, "pop", "2", (2, 10)),    # "2" breaks into small pieces
    ("fb_74_0_25_32", POPULATION, "pop", "5", (10, 19)),
]


def main():
    for font in ("panel", "text", "book", "book_big", "pop"):
        shutil.rmtree(DIGITS_DIR / font, ignore_errors=True)
    kept = {}
    for name, (x1, y1, x2, y2), font, known, word_only in SAMPLES:
        img = cv2.imread(str(RAW / f"{name}.png"))[y1:y2, x1:x2]
        mask = ink_mask(img, font)
        boxes = glyph_boxes(mask, font)
        if word_only:
            boxes = first_word(boxes)
        if len(boxes) != len(known):
            print(f"SKIP {name} {font}: found {len(boxes)} glyphs, expected {len(known)} ({known})")
            continue
        for box, char in zip(boxes, known):
            glyph = crop_glyph(mask, box)
            same = kept.setdefault(font, [])
            if glyph is None or any(c == char and g.shape == glyph.shape and np.array_equal(g, glyph)
                                    for c, g in same):
                continue
            same.append((char, glyph))
            save_template(glyph, font, char)
        print(f"ok   {name} {font}: {known}")

    for name, (x1, y1, x2, y2), font, char, (c1, c2) in HAND:
        mask = ink_mask(cv2.imread(str(RAW / f"{name}.png"))[y1:y2, x1:x2], font)
        glyph = crop_glyph(mask, [c1, 0, c2, mask.shape[0]])
        save_template(glyph, font, char)
        kept.setdefault(font, []).append((char, glyph))
        print(f"hand {name} {font}: {char}")

    for font, items in kept.items():
        have = sorted({c for c, _ in items})
        missing = sorted(set("0123456789") - set(have) - {"s"})
        print(f"{font}: {len(items)} templates, digits {''.join(have)}, missing {''.join(missing) or 'none'}")


if __name__ == "__main__":
    main()
