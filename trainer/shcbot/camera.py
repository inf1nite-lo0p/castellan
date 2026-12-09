"""Move the camera with the arrow keys, steering by what the screen shows.

Measured: a 0.05 s arrow tap scrolls exactly one step (~50 px) in any direction; 0.02 s does
nothing; 0.1 s and longer accelerate unpredictably. So the bot moves in single STEP taps and
checks the screen between them. Holding keys / mouse edge-scrolling are not used.

  coarse: the minimap. Its content scrolls too, so the camera's place on the map is
          (white rectangle position) - (how far the minimap content moved since home).
  fine:   the keep on the main screen (template match), when it is in view.
"""
import time

import cv2
import numpy as np
import pydirectinput

from . import screen

MINIMAP = (686, 634, 800, 754)     # inner area of the minimap (right edge: advisor hand)
MAP_AREA = (0, 60, 1024, 620)
SCREEN_PX_PER_MINIMAP_PX = 32       # the camera rectangle (32 px wide) shows 1024 px


def minimap(img):
    x1, y1, x2, y2 = MINIMAP
    return img[y1:y2, x1:x2]


def camera_rect(mm):
    """Centre of the white camera rectangle on the minimap, or None.

    The rectangle is a 1 px outline, 33 wide x 42 tall at 1024x768. Light sand and roads on the
    minimap also have near-white pixels, so instead of the extent of all white pixels, find the
    rows and columns that are mostly white (the rectangle's edges).
    """
    white = (mm.min(axis=2) > 225)
    rows = np.where(white.sum(axis=1) >= 25)[0]
    cols = np.where(white.sum(axis=0) >= 30)[0]
    if len(rows) < 1 or len(cols) < 1:
        return None
    # one edge may be cut off at the minimap border: then use the known size
    x1, x2 = cols.min(), cols.max()
    y1, y2 = rows.min(), rows.max()
    if x2 - x1 < 20:
        x2 = x1 + 32 if x1 + 32 < mm.shape[1] else x2
        x1 = x2 - 32
    if y2 - y1 < 30:
        y2 = y1 + 41 if y1 + 41 < mm.shape[0] else y2
        y1 = y2 - 41
    return float((x1 + x2) / 2), float((y1 + y2) / 2)


def content_shift(home_mm, mm):
    """How far the minimap picture moved since home (minimap px), ignoring the white box."""
    a = cv2.cvtColor(home_mm, cv2.COLOR_BGR2GRAY).astype(np.float32)
    b = cv2.cvtColor(mm, cv2.COLOR_BGR2GRAY).astype(np.float32)
    win = cv2.createHanningWindow(a.shape[::-1], cv2.CV_32F)
    (dx, dy), response = cv2.phaseCorrelate(a, b, win)
    return dx, dy, response


def camera_error(home_img, img):
    """Where the camera is relative to home, in screen pixels: (+x = right of home, +y = below)."""
    hm, mm = minimap(home_img), minimap(img)
    home_rect, rect = camera_rect(hm), camera_rect(mm)
    if home_rect is None or rect is None:
        return None
    sx, sy, _ = content_shift(hm, mm)
    ex = (rect[0] - sx) - home_rect[0]
    ey = (rect[1] - sy) - home_rect[1]
    return ex * SCREEN_PX_PER_MINIMAP_PX, ey * SCREEN_PX_PER_MINIMAP_PX


STEP_TAP = 0.05      # seconds: one precise scroll step
STEP_PX = 50         # how far one step scrolls the view


def step(key, n=1):
    """n precise single-step scrolls ('left', 'right', 'up', 'down')."""
    for _ in range(n):
        pydirectinput.keyDown(key)
        time.sleep(STEP_TAP)
        pydirectinput.keyUp(key)
        time.sleep(0.12)


def follow(ref, target_xy, tolerance=25, max_steps=60, kill=None, log=print, min_score=0.7):
    """Step the camera until the picture `ref` sits at target_xy on screen (e.g. keep -> home)."""
    for _ in range(max_steps):
        if kill:
            kill.check()
        time.sleep(0.4)
        x, y, score = find_template(screen.grab(), ref)
        if score < min_score:
            log(f"   lost sight of the reference picture (match {score:.2f})")
            return False
        dx, dy = x - target_xy[0], y - target_xy[1]
        if abs(dx) <= tolerance and abs(dy) <= tolerance:
            return True
        # picture too far right on screen -> the camera has to move right
        if abs(dx) > abs(dy):
            step("right" if dx > 0 else "left")
        else:
            step("down" if dy > 0 else "up")
    return False


def tap(key, seconds):
    pydirectinput.keyDown(key)
    time.sleep(seconds)
    pydirectinput.keyUp(key)
    time.sleep(0.25)


def scroll_towards(ex, ey, tolerance):
    """One correction step: tap the arrow keys for the larger error; True if within tolerance."""
    if abs(ex) <= tolerance and abs(ey) <= tolerance:
        return True
    # error = camera minus target: camera too far right -> press left
    if abs(ex) >= abs(ey):
        tap("left" if ex > 0 else "right", min(0.3, 0.03 + abs(ex) / 2500))
    else:
        tap("up" if ey > 0 else "down", min(0.3, 0.03 + abs(ey) / 2500))
    return False


def find_template(img, ref):
    x1, y1, x2, y2 = MAP_AREA
    res = cv2.matchTemplate(img[y1:y2, x1:x2], ref, cv2.TM_CCOEFF_NORMED)
    _, score, _, (x, y) = cv2.minMaxLoc(res)
    return x + x1, y + y1, float(score)


def go_home(home_img, keep_ref, keep_at, kill=None, max_steps=40, log=print):
    """Scroll back to the home view. keep_at = where keep_ref sits in home_img."""
    for step in range(max_steps):
        if kill:
            kill.check()
        img = screen.grab()
        kx, ky, score = find_template(img, keep_ref)
        if score > 0.7:  # fine: the keep is on screen
            ex, ey = kx - keep_at[0], ky - keep_at[1]
            # keep drawn right of where it should be = camera is LEFT of home
            if scroll_towards(-ex, -ey, tolerance=24):
                log(f"   camera home (keep within {abs(ex)},{abs(ey)} px) after {step} steps")
                return True
            continue
        err = camera_error(home_img, img)
        if err is None:
            log("   can't read the minimap")
            return False
        scroll_towards(*err, tolerance=24)
    log("   could not get home")
    return False
