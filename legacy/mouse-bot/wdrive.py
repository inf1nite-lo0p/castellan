"""Like drive.py, but through the game window: no real mouse, no focus change.

    python wdrive.py c,650,370 w,1 s,name      # c=click r=right-click m=move w=wait s=save (always saves atlas/raw/wlive.png)
"""
import ctypes
import sys
import time

import cv2

from shcbot import window

ctypes.windll.shcore.SetProcessDpiAwareness(2)
for step in sys.argv[1:]:
    op, *a = step.split(",")
    if op == "c":
        window.post_click(int(a[0]), int(a[1]))
    elif op == "r":
        window.post_click(int(a[0]), int(a[1]), right=True)
    elif op == "m":
        window.post_move(int(a[0]), int(a[1]))
    elif op == "w":
        time.sleep(float(a[0]))
    elif op == "s":
        cv2.imwrite(f"atlas/raw/{a[0]}.png", window.grab())
time.sleep(0.3)
cv2.imwrite("atlas/raw/wlive.png", window.grab())
