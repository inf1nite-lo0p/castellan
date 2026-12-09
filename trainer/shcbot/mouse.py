"""Human-ish mouse control through SendInput (pydirectinput), which DirectX games accept."""
import math
import random
import time

import pydirectinput

pydirectinput.PAUSE = 0
pydirectinput.FAILSAFE = True  # slam the mouse into the top-left corner to abort


class Mouse:
    def __init__(self, kill, speed=1.0):
        self.kill = kill
        self.speed = speed  # 1.0 = calm human, 3.0 = sweaty pro

    def move(self, x, y):
        sx, sy = pydirectinput.position()
        dist = math.hypot(x - sx, y - sy)
        steps = max(4, int(dist / (40 * self.speed)))
        # slight curve so it looks like a hand, not a ruler
        bend_x = random.uniform(-0.08, 0.08) * (y - sy)
        bend_y = random.uniform(-0.08, 0.08) * (x - sx)
        for i in range(1, steps + 1):
            self.kill.check()
            t = i / steps
            ease = t * t * (3 - 2 * t)
            arc = math.sin(math.pi * t)
            px = sx + (x - sx) * ease + bend_x * arc
            py = sy + (y - sy) * ease + bend_y * arc
            pydirectinput.moveTo(int(px), int(py))
            time.sleep(0.008 / self.speed)
        pydirectinput.moveTo(int(x), int(y))

    def click(self, x, y, button="left"):
        self.move(x, y)
        time.sleep(random.uniform(0.04, 0.12) / self.speed)
        self._press(button)
        time.sleep(random.uniform(0.08, 0.2) / self.speed)

    def right_click(self):
        self._press("right")
        time.sleep(0.1 / self.speed)

    @staticmethod
    def _press(button):
        # SHC ignores clicks that are released instantly: hold the button like a human
        pydirectinput.mouseDown(button=button)
        time.sleep(random.uniform(0.09, 0.14))
        pydirectinput.mouseUp(button=button)
