"""Find where a building can go by trying: click a grid of points, stop at the first that sticks.

    python probe_place.py TAB_X TAB_Y BTN_X BTN_Y [x1 y1 x2 y2 stepx stepy]

Success for farms = one more farm hut on screen (atlas/labels/farm_hut.png), because orchard
trees blossom and change colour by themselves. Other buildings: the area around the click changed
a lot between before and after (mouse parked off the map). Saves atlas/raw/probe_ok.png on success.
"""
import sys, time
from pathlib import Path
import cv2, numpy as np
import pydirectinput
from shcbot import screen
from shcbot.mouse import Mouse
from shcbot.win import KillSwitch, focus_game, make_dpi_aware

RAW = Path(__file__).parent / "atlas" / "raw"
PARK = (40, 700)


def look(mouse):
    mouse.move(*PARK)
    time.sleep(0.35)
    return screen.grab()


def changed(a, b, cx, cy, r=60):
    x1, y1, x2, y2 = max(0, cx - r), max(0, cy - r), cx + r, min(620, cy + r)
    d = np.abs(a[y1:y2, x1:x2].astype(int) - b[y1:y2, x1:x2].astype(int)).sum(axis=2)
    return float((d > 60).mean())


HUT = cv2.imread(str(Path(__file__).parent / "atlas" / "labels" / "farm_hut.png"))


def count_huts(img, thr=0.6):
    """Farm huts on screen (non-maximum suppressed)."""
    res = cv2.matchTemplate(img[:620], HUT, cv2.TM_CCOEFF_NORMED)
    found = []
    while True:
        _, score, _, (x, y) = cv2.minMaxLoc(res)
        if score < thr:
            return found
        found.append((x + HUT.shape[1] // 2, y + HUT.shape[0] // 2))
        res[max(0, y - 30):y + 30, max(0, x - 30):x + 30] = -1


def main():
    a = list(map(int, sys.argv[1:]))
    tab, btn = a[0:2], a[2:4]
    farm = tab == [221, 748]
    x1, y1, x2, y2, sx, sy = a[4:10] if len(a) >= 10 else (180, 120, 850, 500, 80, 60)
    make_dpi_aware()
    kill = KillSwitch()
    m = Mouse(kill, speed=2.5)
    pydirectinput.PAUSE = 0
    focus_game()
    m.move(*PARK); m.right_click(); m.right_click()
    m.click(*tab); time.sleep(0.3)
    for cy in range(y1, y2 + 1, sy):
        for cx in range(x1, x2 + 1, sx):
            kill.check()
            m.click(*btn); time.sleep(0.2)
            before = look(m)
            m.click(cx, cy); time.sleep(0.4)
            after = look(m)
            if farm:
                nb, na = len(count_huts(before)), len(count_huts(after))
                ok = na > nb
                print(f"({cx},{cy}) huts {nb} -> {na}", flush=True)
            else:
                # a new building is a big change that stays; swaying trees and walkers move on
                time.sleep(0.6)
                after2 = look(m)
                c1, c2 = changed(before, after, cx, cy), changed(before, after2, cx, cy)
                drift = changed(after, after2, cx, cy)
                ok = c1 > 0.25 and c2 > 0.25 and drift < 0.08
                print(f"({cx},{cy}) change {c1:.2f}/{c2:.2f} drift {drift:.2f}", flush=True)
            if ok:
                cv2.imwrite(str(RAW / "probe_ok.png"), after)
                m.right_click(); m.right_click()
                print("PLACED at", cx, cy)
                return
    m.right_click(); m.right_click()
    print("nothing placed")


if __name__ == "__main__":
    main()
