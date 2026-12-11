"""Explore the game UI and screenshot every screen, to build the bot's 'game atlas'.

Each tour step runs a few clicks and then saves a screenshot to atlas/raw/<name>.png.
Coordinates are for 1024x768 (the game's resolution here).

    python explore.py                 # run the default tour
    python explore.py --only book     # run only steps whose name contains 'book'

F12 stops it at any time.
"""
import argparse
import time
from pathlib import Path

import cv2
import pydirectinput

from shcbot import screen
from shcbot.mouse import Mouse
from shcbot.win import KillSwitch, focus_game, make_dpi_aware

ROOT = Path(__file__).parent
OUT = ROOT / "atlas" / "raw"

NEUTRAL = (40, 700)
TABS = {
    "tab_castle": (149, 748),
    "tab_industry": (185, 748),
    "tab_farm": (221, 748),
    "tab_town": (257, 748),
    "tab_weapons": (293, 748),
    "tab_food": (329, 748),
}

# (name, [actions]); an action is ("click", x, y), ("rclick",), ("key", "esc") or ("wait", s)
TOUR = [(name, [("click", *xy)]) for name, xy in TABS.items()] + [
    ("book_open", [("click", 895, 715)]),
    ("book_close", [("rclick",)]),
    ("keep_selected", [("click", 520, 350)]),
    ("granary_selected", [("rclick",), ("click", 395, 335)]),
    ("stockpile_selected", [("rclick",), ("click", 578, 470)]),
    ("back_to_castle_tab", [("rclick",), ("click", *TABS["tab_castle"])]),
]

BOOK = (895, 715)
BOOK_PAGES = {
    "popularity": (454, 647), "army": (584, 647), "fear_factor": (454, 680), "stores": (584, 680),
    "population": (454, 713), "weapons": (584, 713), "food": (454, 746), "religion": (584, 746),
}
TOUR2 = [(f"book_{page}", [("rclick",), ("click", *BOOK), ("wait", 0.4), ("click", *xy)])
         for page, xy in BOOK_PAGES.items()] + [
    ("granary_selected", [("rclick",), ("click", 390, 300)]),
    ("back_to_castle_tab_2", [("rclick",), ("click", *TABS["tab_castle"])]),
]
# positions of the keep and granary depend on the camera: check them on a fresh screenshot first
KEEP = (470, 370)
GRANARY = (365, 300)
TAX_LEFT, TAX_RIGHT = (378, 700), (563, 700)
BOWLS = [(480, 660), (413, 693), (540, 693), (450, 743), (515, 743)]
TOUR3 = (
    [("keep_tax_start", [("rclick",), ("click", *KEEP)])]
    + [(f"keep_tax_left{i}", [("click", *TAX_LEFT)]) for i in range(1, 5)]
    + [(f"keep_tax_right{i}", [("click", *TAX_RIGHT)]) for i in range(1, 12)]
    + [("granary_rations_start", [("rclick",), ("click", *GRANARY)])]
    + [(f"granary_bowl{i}", [("click", *xy)]) for i, xy in enumerate(BOWLS)]
)
# small buttons that close with a right-click
for _name, _xy in {"info_i": (640, 685), "x_tool": (640, 712), "swirl": (640, 745)}.items():
    TOUR3 += [(f"btn_{_name}", [("rclick",), ("click", *_xy), ("wait", 0.5)]),
              (f"btn_{_name}_closed", [("rclick",), ("wait", 0.3)])]
# windows with their own close buttons: Allies (horn, X top-right), Greatest Lord (crown, tick)
TOUR3 += [
    ("btn_horn", [("rclick",), ("click", 568, 745), ("wait", 0.5)]),
    ("btn_horn_closed", [("click", 826, 160), ("wait", 0.3)]),
    ("btn_crown", [("click", 600, 745), ("wait", 0.5)]),
    ("btn_crown_closed", [("click", 772, 484), ("wait", 0.3)]),
    ("tour3_end", [("rclick",), ("click", *TABS["tab_castle"])]),
]
TOURS = {"1": TOUR, "2": TOUR2, "3": TOUR3}


def run_step(mouse, actions):
    for act in actions:
        kind = act[0]
        if kind == "click":
            mouse.click(act[1], act[2])
        elif kind == "rclick":
            mouse.right_click()
        elif kind == "key":
            pydirectinput.press(act[1])
        elif kind == "wait":
            time.sleep(act[1])
    mouse.move(*NEUTRAL)
    time.sleep(0.7)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only")
    ap.add_argument("--tour", default="1", choices=sorted(TOURS))
    args = ap.parse_args()

    make_dpi_aware()
    OUT.mkdir(parents=True, exist_ok=True)
    kill = KillSwitch()
    mouse = Mouse(kill, speed=2.0)
    focus_game()

    for name, actions in TOURS[args.tour]:
        if args.only and args.only not in name:
            continue
        kill.check()
        run_step(mouse, actions)
        path = OUT / f"{name}.png"
        cv2.imwrite(str(path), screen.grab())
        print("saved", path.name)


if __name__ == "__main__":
    try:
        main()
    except (KeyboardInterrupt, pydirectinput.FailSafeException):
        print("stopped")
