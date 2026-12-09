"""Drive the game with a short list of steps, then save a screenshot (for exploring by hand).

    python drive.py c,512,400 w,1 k,esc s,menu      (commas instead of spaces: cmd.exe eats quotes)

steps:
    c X Y          left click (held, like a player)
    r X Y          right click
    m X Y          move the mouse
    d X1 Y1 X2 Y2  drag with the left button held
    k KEY [SECS]   press a key (default hold 0.05 s); names as in pydirectinput
    t TEXT         type text
    w SECS         wait
    s NAME         screenshot to atlas/raw/NAME.png
A screenshot atlas/raw/live.png is always saved at the end. F12 stops.
"""
import sys
import time
from pathlib import Path

import cv2
import pydirectinput

from shcbot import screen
from shcbot.mouse import Mouse
from shcbot.win import KillSwitch, focus_game, make_dpi_aware

RAW = Path(__file__).parent / "atlas" / "raw"


def run(steps):
    make_dpi_aware()
    kill = KillSwitch()
    mouse = Mouse(kill, speed=2.5)
    pydirectinput.PAUSE = 0
    focus_game()
    for raw in steps:
        kill.check()
        raw = raw.replace(",", " ")
        op, *a = raw.split(" ", 1)
        args = a[0].split() if a else []
        if op == "c":
            mouse.click(int(args[0]), int(args[1]))
        elif op == "r":
            mouse.move(int(args[0]), int(args[1]))
            mouse.right_click()
        elif op == "m":
            mouse.move(int(args[0]), int(args[1]))
        elif op == "d":
            x1, y1, x2, y2 = map(int, args)
            mouse.move(x1, y1)
            pydirectinput.mouseDown()
            time.sleep(0.1)
            mouse.move(x2, y2)
            time.sleep(0.1)
            pydirectinput.mouseUp()
        elif op == "k":
            secs = float(args[1]) if len(args) > 1 else 0.05
            pydirectinput.keyDown(args[0])
            time.sleep(secs)
            pydirectinput.keyUp(args[0])
            time.sleep(0.1)
        elif op == "t":
            pydirectinput.write(a[0], interval=0.05)
        elif op == "w":
            t_end = time.time() + float(args[0])
            while time.time() < t_end:
                kill.check()
                time.sleep(0.2)
        elif op == "s":
            cv2.imwrite(str(RAW / f"{args[0]}.png"), screen.grab())
        else:
            raise SystemExit(f"unknown step {raw!r}")
    img = screen.grab()
    cv2.imwrite(str(RAW / "live.png"), img)
    print("screen", img.shape[1], "x", img.shape[0])


if __name__ == "__main__":
    run(sys.argv[1:])
