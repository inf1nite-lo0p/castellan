"""Scan the whole map with the arrow keys and stitch it into one picture (the bot's map memory).

The camera goes to the top-left corner, then sweeps the map row by row (zig-zag), taking a
screenshot every STRIDE steps. How far the view really moved between two screenshots is
measured by matching their overlap, so stopping short at a map edge doesn't break the stitch.

    python scan_map.py            # scan, stitch, save to atlas/maps/<timestamp>/
    python scan_map.py --stitch atlas/maps/<timestamp>   # re-stitch saved tiles

F12 stops it. Keyboard only: the mouse stays parked on the panel.
"""
import argparse
import json
import time
from datetime import datetime
from pathlib import Path

import cv2
import numpy as np
import pydirectinput

from shcbot import screen
from shcbot.camera import STEP_PX, step
from shcbot.win import KillSwitch, focus_game, make_dpi_aware

ROOT = Path(__file__).parent
VIEW = (0, 40, 1024, 620)         # the part of the screen that shows the map
STRIDE_X, STRIDE_Y = 16, 7        # steps between screenshots (~800 px, ~350 px)


def view():
    x1, y1, x2, y2 = VIEW
    return screen.grab()[y1:y2, x1:x2]


def same(a, b):
    return float(np.mean(np.abs(a.astype(np.int16) - b.astype(np.int16)))) < 3


def go_to_edge(key, kill):
    prev = view()
    while True:
        kill.check()
        step(key, 10)
        time.sleep(0.3)
        cur = view()
        if same(prev, cur):
            return
        prev = cur


def measure_shift(prev, cur, dx_guess, dy_guess, pw=180, ph=120):
    """Real (dx, dy) the view moved, found by locating a patch of `prev` inside `cur`.

    A point at x in prev shows at x - dx in cur, so the patch is taken from the part of prev
    that should still be on screen after the move (the overlap of the two screenshots).
    """
    h, w = prev.shape[:2]
    px = dx_guess + 20 if dx_guess > 0 else (20 if dx_guess < 0 else w // 2 - pw // 2)
    py = dy_guess + 20 if dy_guess > 0 else (20 if dy_guess < 0 else h // 2 - ph // 2)
    px, py = int(np.clip(px, 0, w - pw)), int(np.clip(py, 0, h - ph))
    patch = prev[py:py + ph, px:px + pw]
    res = cv2.matchTemplate(cur, patch, cv2.TM_CCOEFF_NORMED)
    _, score, _, (x, y) = cv2.minMaxLoc(res)
    return px - x, py - y, float(score)


def scan(out, kill):
    focus_game()
    pydirectinput.PAUSE = 0
    print("going to the top-left corner...")
    go_to_edge("left", kill)
    go_to_edge("up", kill)

    tiles, pos = [], (0, 0)
    prev = view()
    row, direction = 0, "right"
    while True:
        # one row
        col = 0
        while True:
            kill.check()
            name = f"r{row:02d}_c{col:02d}.png"
            cv2.imwrite(str(out / name), prev)
            tiles.append({"file": name, "x": pos[0], "y": pos[1]})
            print(f"  tile {name} at {pos}")
            step(direction, STRIDE_X)
            time.sleep(0.35)
            cur = view()
            if same(prev, cur):
                break  # end of the row
            guess = STRIDE_X * STEP_PX * (1 if direction == "right" else -1)
            dx, dy, score = measure_shift(prev, cur, guess, 0)
            if score < 0.5:
                dx, dy = guess, 0
                print(f"    (weak overlap match {score:.2f}: using the step count)")
            pos = (pos[0] + dx, pos[1] + dy)
            prev = cur
            col += 1
        # next row
        step("down", STRIDE_Y)
        time.sleep(0.35)
        cur = view()
        if same(prev, cur):
            break  # bottom of the map
        dx, dy, score = measure_shift(prev, cur, 0, STRIDE_Y * STEP_PX)
        if score < 0.5:
            dx, dy = 0, STRIDE_Y * STEP_PX
        pos = (pos[0] + dx, pos[1] + dy)
        prev = cur
        row += 1
        direction = "left" if direction == "right" else "right"
    (out / "tiles.json").write_text(json.dumps(tiles, indent=1))
    return tiles


def stitch(folder, scale=0.5):
    tiles = json.loads((folder / "tiles.json").read_text())
    xs = [t["x"] for t in tiles]
    ys = [t["y"] for t in tiles]
    h, w = cv2.imread(str(folder / tiles[0]["file"])).shape[:2]
    x0, y0 = min(xs), min(ys)
    W, H = max(xs) - x0 + w, max(ys) - y0 + h
    canvas = np.zeros((int(H * scale) + 2, int(W * scale) + 2, 3), np.uint8)
    for t in tiles:
        img = cv2.imread(str(folder / t["file"]))
        img = cv2.resize(img, (int(w * scale), int(h * scale)), interpolation=cv2.INTER_AREA)
        x, y = int((t["x"] - x0) * scale), int((t["y"] - y0) * scale)
        canvas[y:y + img.shape[0], x:x + img.shape[1]] = img
    out = folder / "map.png"
    cv2.imwrite(str(out), canvas)
    print(f"stitched {len(tiles)} tiles -> {out} ({canvas.shape[1]}x{canvas.shape[0]}, scale {scale})")
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--stitch", help="only re-stitch an existing scan folder")
    args = ap.parse_args()
    make_dpi_aware()
    if args.stitch:
        stitch(Path(args.stitch))
        return
    out = ROOT / "atlas" / "maps" / datetime.now().strftime("%Y%m%d-%H%M%S")
    out.mkdir(parents=True)
    kill = KillSwitch()
    try:
        scan(out, kill)
    except (KeyboardInterrupt, pydirectinput.FailSafeException):
        print("stopped")
        return
    stitch(out)


if __name__ == "__main__":
    main()
