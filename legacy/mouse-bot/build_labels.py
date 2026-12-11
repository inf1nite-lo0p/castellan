"""Cut the tax-level, ration-level and panel-title labels out of the atlas screenshots.

    python build_labels.py

The bot recognises the current tax / ration setting by comparing the label on screen
against these images (atlas/labels/).
"""
import cv2

from shcbot.labels import LABELS_DIR, RATION_BOX, TAX_BOX, TITLE_BOX

RAW = LABELS_DIR.parent / "raw"

TAX_SHOTS = [  # tax level index (0 = generous bribe ... 11 = crueler than cruel) -> screenshot
    "keep_tax_left3", "keep_tax_right1", "keep_tax_right2", "keep_tax_right3", "keep_tax_right4",
    "keep_tax_right5", "keep_tax_right6", "keep_tax_right7", "keep_tax_right8", "keep_tax_right9",
    "keep_tax_right10", "keep_tax_right11",
]
RATION_SHOTS = ["granary_bowl3", "granary_bowl1", "granary_bowl0", "granary_bowl2", "granary_bowl4"]
TITLE_SHOTS = {"keep": "keep_tax_start", "granary": "granary_rations_start", "stockpile": "stockpile_selected"}


def cut(shot, box, out):
    x1, y1, x2, y2 = box
    img = cv2.imread(str(RAW / f"{shot}.png"))[y1:y2, x1:x2]
    out.parent.mkdir(parents=True, exist_ok=True)
    cv2.imwrite(str(out), img)
    print("saved", out.relative_to(LABELS_DIR))


def main():
    for level, shot in enumerate(TAX_SHOTS):
        cut(shot, TAX_BOX, LABELS_DIR / "tax" / f"{level:02d}.png")
    for level, shot in enumerate(RATION_SHOTS):
        cut(shot, RATION_BOX, LABELS_DIR / "rations" / f"{level}.png")
    for name, shot in TITLE_SHOTS.items():
        cut(shot, TITLE_BOX, LABELS_DIR / "title" / f"{name}.png")


if __name__ == "__main__":
    main()
