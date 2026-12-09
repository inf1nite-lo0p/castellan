"""The clumsy v1 Stronghold Crusader bot: plays with the mouse, like a human.

It follows a build order: open a tab, pick a building, try spots in a spiral around
your keep, and check with screenshots whether a building actually appeared.

    python bot.py                 # calm human speed
    python bot.py --speed 3       # sweaty pro speed
    python bot.py --dry-run       # move the mouse around but never click

F12 stops it at any time. Slamming the mouse into the top-left corner also stops it.
Only use it against the built-in AI or in private lobbies.
"""
import argparse
import json
import random
import time
from datetime import datetime
from pathlib import Path

import cv2
import pydirectinput

from shcbot import screen
from shcbot.mouse import Mouse
from shcbot.win import KillSwitch, focus_game, make_dpi_aware

ROOT = Path(__file__).parent
CAL_FILE = ROOT / "calibration.json"

CHANGE_THRESHOLD = 12.0   # pixel diff that counts as "a building appeared"
MAX_FAILS_PER_SPOT = 2    # after this, the spot is treated as blocked (rock, water, tree...)
RETRY_WAIT = 8.0          # seconds to wait for resources when nothing could be placed


def spiral_spots(cx, cy, step=75, rings=7, skip_rings=2):
    """Candidate screen spots around the keep, nearest ring first, skipping the keep itself."""
    spots = []
    for r in range(skip_rings, rings + 1):
        ring = []
        for dx in range(-r, r + 1):
            for dy in range(-r, r + 1):
                if max(abs(dx), abs(dy)) == r:
                    # SHC's camera is isometric, so squash vertically
                    ring.append((cx + dx * step, cy + int(dy * step * 0.6)))
        random.shuffle(ring)
        spots.extend(ring)
    return spots


class Bot:
    def __init__(self, cal, mouse, kill, dry_run, log_dir):
        self.cal = cal
        self.mouse = mouse
        self.kill = kill
        self.dry_run = dry_run
        self.log_dir = log_dir
        self.spots = self.map_only(spiral_spots(*cal["keep_center"]))
        self.used = set()
        self.fails = {}

    def map_only(self, spots):
        """Drop spots that are off-screen or on the bottom panel (clicking there would hit buttons)."""
        width, height = screen.screen_size()
        panel_points = [xy for name, xy in self.cal.items() if name != "keep_center"]
        panel_top = min(y for _, y in panel_points) - 50
        margin = 40

        def on_map(x, y):
            if not (margin <= x <= width - margin and 70 <= y <= panel_top):
                return False
            # the advisor portrait sticks up out of the panel in the bottom-right corner
            if x > width * 0.79 and y > height * 0.72:
                return False
            return True

        return [(x, y) for x, y in spots if on_map(x, y)]

    def say(self, msg):
        print(f"[{datetime.now():%H:%M:%S}] {msg}")

    def click(self, name):
        x, y = self.cal[name]
        if self.dry_run:
            self.mouse.move(x, y)
        else:
            self.mouse.click(x, y)

    def park_cursor(self):
        self.mouse.move(*self.cal["neutral"])
        time.sleep(0.15)

    def free_spots(self):
        return [s for s in self.spots
                if s not in self.used and self.fails.get(s, 0) < MAX_FAILS_PER_SPOT]

    def try_place(self, step):
        """Return True if the building appeared somewhere."""
        for spot in self.free_spots()[:4]:
            self.kill.check()
            region = screen.box_around(*spot)
            self.park_cursor()
            before = screen.grab(region)

            self.click(step["category"])
            self.click(step["button"])
            if self.dry_run:
                self.mouse.move(*spot)
            else:
                self.mouse.click(*spot)
                self.mouse.right_click()  # drop the building from the cursor
            self.park_cursor()
            time.sleep(0.4)
            after = screen.grab(region)

            score = screen.change_score(before, after)
            if score >= CHANGE_THRESHOLD:
                self.used.add(spot)
                self.say(f"  placed {step['building']} at {spot} (change {score:.1f})")
                cv2.imwrite(str(self.log_dir / f"{len(self.used):03d}_{step['building']}.png"),
                            screen.grab())
                return True
            self.fails[spot] = self.fails.get(spot, 0) + 1
            self.say(f"  nothing appeared at {spot} (change {score:.1f}), trying another spot")
        return False

    def run(self, order):
        self.say(f"Starting: {order['name']} ({len(order['steps'])} steps)")
        for i, step in enumerate(order["steps"], 1):
            self.say(f"Step {i}/{len(order['steps'])}: {step['building']}")
            while not self.try_place(step):
                if not self.free_spots():
                    self.say("Out of spots! Re-run calibrate.py --only keep_center")
                    return
                self.say(f"  probably not enough resources, waiting {RETRY_WAIT:.0f}s...")
                time.sleep(RETRY_WAIT)
                if self.dry_run:
                    break
        self.say("Build order finished. The economy is (hopefully) alive.")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--order", default=str(ROOT / "build_orders" / "basic_economy.json"))
    ap.add_argument("--speed", type=float, default=1.0)
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    make_dpi_aware()
    if not CAL_FILE.exists():
        raise SystemExit("No calibration.json yet. Run: python calibrate.py")
    cal = json.loads(CAL_FILE.read_text())
    order = json.loads(Path(args.order).read_text())

    missing = [n for s in order["steps"] for n in (s["category"], s["button"]) if n not in cal]
    missing += [n for n in ("keep_center", "neutral") if n not in cal]
    if missing:
        raise SystemExit(f"Not calibrated yet: {sorted(set(missing))}. Run: python calibrate.py")

    log_dir = ROOT / "runs" / datetime.now().strftime("%Y%m%d-%H%M%S")
    log_dir.mkdir(parents=True, exist_ok=True)

    kill = KillSwitch()
    bot = Bot(cal, Mouse(kill, speed=args.speed), kill, args.dry_run, log_dir)
    focus_game()
    print("Bot is live. F12 = stop.")
    try:
        bot.run(order)
    except (KeyboardInterrupt, pydirectinput.FailSafeException):
        print("Stopped.")
    print(f"Screenshots of each placement: {log_dir}")


if __name__ == "__main__":
    main()
