"""Check label recognition and popularity-reason colours against the atlas screenshots.

    python test_labels.py
"""
import cv2

from build_labels import RATION_SHOTS, RAW, TAX_SHOTS
from shcbot.labels import LabelReader, colour_sign, popularity_reasons


def shot(name):
    return cv2.imread(str(RAW / f"{name}.png"))


def main():
    reader = LabelReader()
    ok = total = 0

    def check(label, got, want):
        nonlocal ok, total
        total += 1
        ok += got == want
        print(f"{'ok  ' if got == want else 'FAIL'} {label}: got {got}, expected {want}")

    for level, name in enumerate(TAX_SHOTS):
        check(f"tax {name}", reader.tax_level(shot(name)), level)
    check("tax keep_tax_left4 (unseen)", reader.tax_level(shot("keep_tax_left4")), 0)
    check("tax keep_tax_start (unseen)", reader.tax_level(shot("keep_tax_start")), 3)
    check("tax extra_taxrestore (unseen)", reader.tax_level(shot("extra_taxrestore")), 3)
    for level, name in enumerate(RATION_SHOTS):
        check(f"rations {name}", reader.ration_level(shot(name)), level)
    check("rations extra_rations2 (unseen)", reader.ration_level(shot("extra_rations2")), 2)
    check("rations extra_gran (unseen)", reader.ration_level(shot("extra_gran")), 4)
    check("rations on keep panel", reader.ration_level(shot("keep_tax_start")), None)

    check("title keep", reader.title(shot("keep_tax_right5")), "keep")
    check("title granary", reader.title(shot("extra_gran")), "granary")
    check("title stockpile", reader.title(shot("stockpile_selected")), "stockpile")
    check("title none (castle tab)", reader.title(shot("tab_castle")), None)

    reasons = popularity_reasons(shot("book_popularity"))
    want = {"food": 0, "tax": 1, "crowding": 0, "fear_factor": 0, "religion": 0, "ale": 0, "coming_month": 1}
    for k, v in want.items():
        check(f"reason {k}", reasons[k], v)
    check("red -4 (half rations)", colour_sign(shot("granary_bowl1"), (640, 657)), -1)
    check("green +4 (extra rations)", colour_sign(shot("granary_bowl2"), (640, 657)), 1)
    print(f"\n{ok}/{total} correct")


if __name__ == "__main__":
    main()
