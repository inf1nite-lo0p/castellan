"""Economy bot: start a Free Build game and grow a peaceful town by itself, checking every step.

    python econ_bot.py [--months 36] [--no-restart]

It uses what was measured and stored in atlas/economy.json:
  * farms only on lush oasis grass, free of plants (shcbot/terrain.py finds such spots),
  * one apple orchard feeds ~12 people at full rations,
  * the campfire holds at most 24 idle peasants, so population = jobs + 24 at most,
  * a hovel adds 8 housing, the Stone Keep 10.
Every placement is verified on screen (farm huts counted, housing read from the book, or a
lasting change where the building should be); a placement that does not stick is tried at the
next candidate spot. F12 stops it. Logs go to runs/econ-<time>.jsonl.
"""
import argparse
import json
import random
import time
from datetime import datetime
from pathlib import Path

import cv2
import numpy as np
import pydirectinput

from probe_place import count_huts
from shcbot import screen
from shcbot.digits import DigitReader
from shcbot.labels import RATION_BOWLS, RATION_NAMES, TAX_NAMES, LabelReader
from shcbot.mouse import Mouse
from shcbot.camera import find_template, follow
from shcbot.terrain import PATCH, classify, diamond_mask, farm_spots, trees
from shcbot.win import KillSwitch, focus_game, make_dpi_aware
from watch import MonthCounter, read_book, read_granary, read_stockpile

ROOT = Path(__file__).parent
PARK = (40, 700)
MONTH_S = 26.2            # at game speed 30

# panel buttons (1024x768)
TAB = {"castle": (149, 748), "industry": (185, 748), "farm": (221, 748), "town": (257, 748),
       "food": (329, 748)}
BTN = {"woodcutter": ("industry", (245, 680)), "apple_farm": ("farm", (375, 688)),
       "hovel": ("town", (155, 695)), "granary": ("food", (185, 690)),
       "stockpile": ("industry", (160, 680)), "chapel": ("town", (215, 690))}
STONE_KEEP_BTN = (360, 690)
START_GRANARY_BTN = (190, 690)      # the only button shown while "Site your granary"
GOLD_COST = {"chapel": 250}
TAX_LEFT, TAX_RIGHT = (378, 700), (563, 700)   # arrows on the keep panel
NO_TAXES, AVERAGE_TAX, FULL, EXTRA = 3, 5, 2, 3
KEY_BTN, RESTART, YES = (641, 655), (510, 359), (438, 352)
STOCKPILE_OFFSET = (80, 25)         # stockpile appears this far from the keep click
KEEP_HALF = (110, 80)               # rough half-size of the Stone Keep + stockpile footprint


WOOD_HUT = cv2.imread(str(ROOT / "atlas" / "labels" / "wood_hut.png"))


def count_tpl(img, tpl, thr=0.55):
    """Copies of a small picture on screen (non-maximum suppressed)."""
    res = cv2.matchTemplate(img[:620], tpl, cv2.TM_CCOEFF_NORMED)
    found = []
    while True:
        _, score, _, (x, y) = cv2.minMaxLoc(res)
        if score < thr:
            return found
        found.append((x + tpl.shape[1] // 2, y + tpl.shape[0] // 2))
        res[max(0, y - 30):y + 30, max(0, x - 30):x + 30] = -1


class Bot:
    def __init__(self, log_path):
        make_dpi_aware()
        self.kill = KillSwitch()
        self.m = Mouse(self.kill, speed=2.5)
        pydirectinput.PAUSE = 0
        self.digits, self.labels = DigitReader(), LabelReader()
        self.log_f = open(log_path, "w")
        self.used = []          # (x, y, half_w, half_h) areas already built on
        self.jobs = 0
        self.counts = {}
        self.keep = self.granary = self.stockpile = None

    # ---------------------------------------------------------------- basics
    def log(self, **kw):
        kw["time"] = datetime.now().strftime("%H:%M:%S")
        self.log_f.write(json.dumps(kw) + "\n")
        self.log_f.flush()
        print(" ".join(f"{k}={v}" for k, v in kw.items() if k != "time"), flush=True)

    def look(self, settle=0.35):
        self.m.move(*PARK)
        time.sleep(settle)
        return screen.grab()

    def deselect(self):
        self.m.move(*PARK)
        self.m.right_click()
        self.m.right_click()

    def unstick(self):
        """Clicks on the map can stop selecting buildings late in a game (runs 10-11): a build
        button stays armed with no ghost to show it. Clicking a build tab clears it."""
        self.log(event="unstick")
        self.deselect()
        self.m.click(*TAB["town"]); self.wait(0.4)
        self.deselect()

    def wait(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            self.kill.check()
            time.sleep(0.2)

    def book(self):
        b = read_book(self.look(0.1), self.digits)
        g = b["gold"]
        if g is not None:
            # gold moves slowly (tax ~40/month, buildings a few hundred): a jump means a misread
            # (470 read as 4703, 1075 as 107). Believe a jump only when the next read agrees.
            last, pending = getattr(self, "gold_last", None), getattr(self, "gold_pending", None)
            if last is None or abs(g - last) <= 400 or g == pending:
                self.gold_last, self.gold_pending = g, None
            else:
                self.gold_pending = g
                b["gold"] = None
        return b

    def book_until(self, ok, timeout=4.0):
        """Read the book until ok(book) holds (numbers can be unreadable for a moment)."""
        end = time.time() + timeout
        b = self.book()
        while not ok(b) and time.time() < end:
            time.sleep(0.4)
            b = self.book()
        return b

    # ---------------------------------------------------------------- game control
    def restart(self):
        focus_game()
        self.deselect()
        self.m.click(*KEY_BTN); self.wait(0.8)
        self.m.click(*RESTART); self.wait(1.0)
        self.m.click(*YES); self.wait(6)
        b = self.book()
        if b["housing"] not in (0, None):
            raise SystemExit(f"restart did not give a fresh map (book {b})")
        self.log(event="restart", book=b)

    # ---------------------------------------------------------------- choosing the site
    def minimap_targets(self, img, n=8):
        """Oasis-rich minimap points, nearest to the current view first."""
        mm = img[634:754, 686:800]
        hsv = cv2.cvtColor(mm, cv2.COLOR_BGR2HSV).astype(np.float32)
        green = ((hsv[:, :, 0] >= 25) & (hsv[:, :, 0] <= 60) & (hsv[:, :, 2] < 150)).astype(np.float32)
        dens = cv2.blur(green, (15, 15))
        h, w = dens.shape
        Y, X = np.mgrid[0:h, 0:w]
        score = dens - 0.004 * np.hypot(X - w / 2, Y - h / 2)
        score[:10], score[-10:], score[:, :10], score[:, -10:] = -1, -1, -1, -1
        out = []
        for _ in range(n):
            y, x = np.unravel_index(np.argmax(score), score.shape)
            if score[y, x] < 0.2:
                break
            out.append((686 + int(x), 634 + int(y)))
            score[max(0, y - 12):y + 12, max(0, x - 12):x + 12] = -1   # next one somewhere else
        return out

    @staticmethod
    def separate(spots, k=3):
        """Up to k farm spots that don't overlap each other (340x170 diamonds)."""
        chosen = []
        for _, x, y in spots:
            if all(abs(x - cx) / 330 + abs(y - cy) / 165 >= 1 for cx, cy in chosen):
                chosen.append((x, y))
            if len(chosen) == k:
                break
        return chosen

    def go_to_oasis(self):
        """Jump the camera (minimap clicks) until the view has room for 3 separate orchards."""
        targets = self.minimap_targets(self.look())
        for tx, ty in targets:
            self.m.click(tx, ty)
            self.wait(0.8)
            farms = self.separate(farm_spots(self.look()))
            self.log(event="minimap_jump", to=[tx, ty], farm_spots=len(farms))
            if len(farms) >= 3:
                return farms
        raise SystemExit("no view with room for 3 orchards near the start")

    def keep_site(self, img, farms):
        """A spot for the keep: unblocked, off the best farm spots, close to them; sand or scrub
        preferred (oasis is saved for farms) but oasis is allowed when there is nothing else."""
        oasis, blocked = classify(img)
        rows, cols = oasis.shape
        fx, fy = farms[0]
        sites = []
        for cy in range(220, 540, 24):
            for cx in range(120, 760, 24):
                if any(abs(cx - x) / (170 + KEEP_HALF[0]) + abs(cy - y) / (85 + KEEP_HALF[1]) < 1
                       for x, y in farms[:3]):
                    continue
                m = diamond_mask(rows, cols, cx, cy, *KEEP_HALF)
                if blocked[m].mean() > 0.02:
                    continue
                cost = np.hypot(cx - fx, cy - fy) + 250 * float(oasis[m].mean())
                sites.append((cost, cx, cy))
        sites.sort()
        return sites

    # ---------------------------------------------------------------- building
    def overlaps(self, x, y, hw, hh):
        return any(abs(x - ux) / (hw + uhw) + abs(y - uy) / (hh + uhh) < 1
                   for ux, uy, uhw, uhh in self.used)

    def try_place(self, name, x, y):
        """Select the building, rest on the spot, click; True if it stuck."""
        tab, btn = BTN[name]
        self.deselect()
        before = self.look()
        huts = len(count_huts(before)) if name == "apple_farm" else None
        cutters = len(count_tpl(before, WOOD_HUT)) if name == "woodcutter" else None
        gold = self.book_until(lambda b: b["gold"] is not None)["gold"] if name in GOLD_COST else None
        housing = self.book_until(lambda b: b["housing"] is not None)["housing"] if name == "hovel" else None
        self.m.click(*TAB[tab]); self.wait(0.25)
        self.m.click(*btn); self.wait(0.25)
        self.m.move(x, y); self.wait(0.5)
        self.m.click(x, y); self.wait(0.4)
        self.deselect()
        after = self.look(0.5)
        if name == "apple_farm":
            ok = len(count_huts(after)) > huts
        elif name == "hovel":
            ok = (self.book_until(lambda b: (b["housing"] or 0) > (housing or 0), 3)["housing"] or 0) > (housing or 0)
        elif name in GOLD_COST and gold is not None:
            after_gold = self.book_until(lambda b: b["gold"] is not None and b["gold"] <= gold - GOLD_COST[name] + 40, 3)["gold"]
            ok = after_gold is not None and after_gold <= gold - GOLD_COST[name] + 40
            self.log(event="gold_check", building=name, at=[x, y], before=gold, after=after_gold)
        elif name == "woodcutter":
            n = len(count_tpl(after, WOOD_HUT))
            if n <= cutters:                      # a walker may hide it for a moment
                n = len(count_tpl(self.look(0.6), WOOD_HUT))
            ok = n > cutters
        else:
            time.sleep(0.6)
            after2 = self.look(0.1)
            c1, c2, drift = (changed(before, after, x, y), changed(before, after2, x, y),
                             changed(after, after2, x, y))
            ok = c1 > 0.2 and c2 > 0.2 and drift < 0.1
        return ok

    def build(self, name, candidates, half=(40, 30), tries=6):
        """Try candidate spots in order until one sticks."""
        n = 0
        for x, y in candidates:
            if self.overlaps(x, y, *half):
                continue
            n += 1
            if n > tries:
                break
            if self.try_place(name, x, y):
                self.used.append((x, y, *half))
                self.counts[name] = self.counts.get(name, 0) + 1
                self.jobs += 0 if name == "hovel" else 1
                self.log(event="built", building=name, at=[x, y], counts=self.counts)
                return True
            self.used.append((x, y, half[0] // 2, half[1] // 2))  # don't retry the same place
        self.log(event="build_failed", building=name)
        return False

    def farm_candidates(self):
        spots = farm_spots(self.look())
        return [(x, y) for _, x, y in spots]

    def near_services(self, x, y, r=110):
        """Too close to the stockpile/granary/keep doors: workers must reach them."""
        return any(p and np.hypot(x - p[0], y - p[1]) < r for p in (self.stockpile, self.granary, self.keep))

    def ground_candidates(self, near, radius=700, step=40):
        """Flat, unblocked, non-oasis spots near `near` (for hovels and the like), closest first."""
        img = self.look()
        oasis, blocked = classify(img)
        rows, cols = oasis.shape
        out = []
        for cy in range(60, 590, step):
            for cx in range(60, 980, step):
                if cx > 790 and cy > 520:
                    continue
                m = diamond_mask(rows, cols, cx, cy, 40, 30)
                if blocked[m].any() or self.near_services(cx, cy):
                    continue
                d = np.hypot(cx - near[0], cy - near[1])
                if d <= radius:
                    out.append((d + 15 * float(oasis[m].mean()) * 10, cx, cy))
        out.sort()
        return [(x, y) for _, x, y in out]

    def wood_candidates(self):
        """Open ground right next to trees - woodcutters cut the nearest trees."""
        img = self.look()
        oasis, blocked = classify(img)
        tr = trees(img)
        near_trees = cv2.dilate(tr.astype(np.uint8), np.ones((5, 5), np.uint8)) > 0
        out = []
        rows, cols = blocked.shape
        for r in range(2, rows - 2):
            for c in range(2, cols - 2):
                if near_trees[r, c] and not blocked[r - 1:r + 2, c - 1:c + 2].any():
                    x, y = int((c + 0.5) * PATCH), int((r + 0.5) * PATCH)
                    if (x > 790 and y > 520) or self.near_services(x, y, 140):
                        continue
                    # trees around this spot: more is better; then close to the stockpile
                    n_trees = int(tr[max(0, r - 4):r + 5, max(0, c - 4):c + 5].sum())
                    d = np.hypot(x - self.stockpile[0], y - self.stockpile[1])
                    out.append((-n_trees + d / 40, x, y))
        out.sort()
        return [(x, y) for _, x, y in out[::2]]

    # ---------------------------------------------------------------- camera: home and away
    def remember_home(self):
        """Picture of the keep's left wall and door: the lord on the roof, the stockpile to the
        right and the people at the campfire change, these walls don't."""
        img = self.look()
        kx, ky = self.keep
        x1, y1 = max(0, kx - 100), max(0, ky - 80)
        self.keep_ref = img[y1:ky + 15, x1:kx + 10].copy()
        self.home_at = (x1, y1)
        self.home_mm = self.minimap_box_centre()
        cv2.imwrite(str(ROOT / "runs" / "keep_ref_last.png"), self.keep_ref)

    def at_home_quick(self):
        return getattr(self, "keep_ref", None) is not None and self.at_home()

    def at_home(self, tol=20):
        x, y, score = find_template(self.look(), self.keep_ref)
        return score > 0.65 and abs(x - self.home_at[0]) <= tol and abs(y - self.home_at[1]) <= tol

    def go_home(self, back=None):
        """Back to the home view: undo the last minimap jump, then line up on the keep."""
        for attempt in range(3):
            target = back if attempt == 0 else self.home_mm
            if target is not None:
                self.m.click(*target)
                self.wait(0.8)
            ok = follow(self.keep_ref, self.home_at, tolerance=12, max_steps=40, kill=self.kill, min_score=0.6,
                        log=lambda msg: self.log(event="camera", msg=msg))
            self.deselect()
            if ok and self.at_home():
                return
            self.log(event="home_retry", attempt=attempt)
        cv2.imwrite(str(ROOT / "runs" / "lost_home.png"), self.look())
        self.log(event="lost_home")
        raise SystemExit("could not get the camera back home")

    def minimap_box_centre(self):
        from shcbot.camera import camera_rect
        mm = self.look()[634:754, 686:800]
        r = camera_rect(mm)
        return (686 + r[0], 634 + r[1]) if r else None

    def farm_away(self):
        """No room for orchards at home: jump to nearby oasis, build one there, come back."""
        centre = self.minimap_box_centre()
        if centre is None:
            return False
        for tx, ty in self.minimap_targets(self.look()):
            dx, dy = tx - centre[0], ty - centre[1]
            if abs(dx) < 6 and abs(dy) < 6 or abs(dx) > 35 or abs(dy) > 35:
                continue   # that is the home view itself, or too far for workers
            self.m.click(tx, ty)
            self.wait(0.8)
            new_centre = self.minimap_box_centre() or (tx, ty)
            back = (round(new_centre[0] - dx), round(new_centre[1] - dy))
            spots = self.separate(farm_spots(self.look()), k=3)
            built = False
            for x, y in spots:
                if self.try_place("apple_farm", x, y):
                    built = True
                    self.counts["apple_farm"] = self.counts.get("apple_farm", 0) + 1
                    self.jobs += 1
                    self.log(event="built", building="apple_farm", away=[tx, ty], at=[x, y], counts=self.counts)
                    break
            self.go_home(back)
            if built:
                return True
            self.log(event="no_farm_room_at", minimap=[tx, ty])
        return False

    # ---------------------------------------------------------------- taxes and rations
    def open_panel(self, name, xy, spots=((0, 0), (30, -15), (-20, 10), (50, -30))):
        """Click a building until its panel shows (a walker may be in the way)."""
        for dx, dy in spots:
            self.deselect()
            self.m.click(xy[0] + dx, xy[1] + dy)
            img = self.look(0.4)
            if self.labels.title(img) == name:
                return img
            if (dx, dy) == spots[1]:
                self.unstick()
        return None

    def set_level(self, what, target):
        """Set the tax (keep) or rations (granary) level; returns the level shown afterwards."""
        name, xy = ("keep", self.keep) if what == "tax" else ("granary", self.granary)
        img = self.open_panel(name, xy)
        if img is None:
            return None
        read = self.labels.tax_level if what == "tax" else self.labels.ration_level
        cur = read(img)
        if cur is not None and cur != target:
            if what == "tax":
                for _ in range(abs(target - cur)):
                    self.m.click(*(TAX_RIGHT if target > cur else TAX_LEFT)); self.wait(0.2)
            else:
                self.m.click(*RATION_BOWLS[target])
            cur = read(self.look(0.4))
        self.deselect()
        return cur

    def steward(self, s):
        """At most one change a month: food surplus -> extra rations; happy -> more tax;
        unhappy -> less tax, then back to full rations if food runs low."""
        pop, months = s.get("popularity"), s.get("months")
        if pop is None:
            return None
        if not hasattr(self, "tax"):
            self.tax, self.rations = NO_TAXES, FULL
        change = None
        if months is not None and months < 3 and self.rations > FULL:
            change = ("rations", FULL)
        elif pop < 70 and self.tax > NO_TAXES:
            change = ("tax", self.tax - 1)
        # a tiny town shows many "months supply": wait for a real surplus before extra rations
        elif months is not None and months >= 8 and self.rations < EXTRA and (s.get("people") or 0) >= 20:
            change = ("rations", EXTRA)
        # taxes only on top of extra rations (+4 pays for average tax -4), never bare (run 6)
        elif pop >= 90 and self.tax < AVERAGE_TAX and self.rations >= EXTRA and months is not None and months >= 6:
            change = ("tax", self.tax + 1)
        if change is None:
            return None
        got = self.set_level(*change)
        if got is not None:
            setattr(self, change[0], got)
        names = TAX_NAMES if change[0] == "tax" else RATION_NAMES
        self.log(event="steward", change=change[0], wanted=names[change[1]],
                 now=names[got] if got is not None else None)
        return f"{change[0]}:{names[got] if got is not None else '?'}"

    # ---------------------------------------------------------------- opening
    def found_town(self):
        farms = self.go_to_oasis()
        fx, fy = farms[0]
        sites = self.keep_site(self.look(), farms)
        tried = []
        for _, kx, ky in sites:
            if any(abs(kx - x) < 60 and abs(ky - y) < 40 for x, y in tried):
                continue
            tried.append((kx, ky))
            self.m.click(*STONE_KEEP_BTN); self.wait(0.3)
            self.m.move(kx, ky); self.wait(0.5)
            self.m.click(kx, ky); self.wait(1.0)
            b = self.book_until(lambda b: b["housing"] == 10, 3)
            if b["housing"] == 10:
                break
            self.log(event="keep_refused", at=[kx, ky])
            if len(tried) >= 6:
                raise SystemExit("could not place the keep")
        else:
            raise SystemExit("no place for the keep next to the oasis")
        self.keep = (kx, ky)
        self.used.append((kx, ky, *KEEP_HALF))
        self.log(event="keep", at=[kx, ky], farm_spot=[fx, fy])
        # granary: try spots around the keep until the "Site your granary" prompt goes away
        for dx, dy in [(170, 90), (-150, 80), (180, -60), (0, 150), (-160, -60), (220, 160)]:
            gx, gy = kx + dx, ky + dy
            if not (40 < gx < 980 and 40 < gy < 590) or self.overlaps(gx, gy, 50, 40):
                continue
            self.m.click(*START_GRANARY_BTN); self.wait(0.3)
            self.m.move(gx, gy); self.wait(0.5)
            self.m.click(gx, gy); self.wait(1.2)
            self.deselect()
            self.m.click(gx, gy - 10); self.wait(0.5)
            if self.labels.title(self.look()) == "granary":
                self.granary = (gx, gy - 10)
                self.used.append((gx, gy, 50, 40))
                self.deselect()
                self.log(event="granary", at=[gx, gy])
                break
            self.deselect()
        if not self.granary:
            raise SystemExit("could not place the granary")
        self.stockpile = self.find_stockpile()
        self.used += [(self.stockpile[0], self.stockpile[1], 70, 45), (self.granary[0], self.granary[1], 70, 50)]
        # room for the stockpile to grow: in run 6 hovels and orchards boxed it in and wood
        # stopped at 192 ("Needs to be placed adjacent to the stock pile")
        self.used.append((self.stockpile[0] + 110, self.stockpile[1] + 40, 220, 110))
        self.stockpiles = 1
        self.remember_home()

    def find_stockpile(self):
        """The stockpile appears beside the keep; click around until its panel opens."""
        kx, ky = self.keep
        for dx, dy in [(80, 25), (95, 10), (100, 30), (70, 40), (110, 0), (60, 55), (120, 20)]:
            self.deselect()
            self.m.click(kx + dx, ky + dy)
            if self.labels.title(self.look(0.4)) == "stockpile":
                self.deselect()
                self.log(event="stockpile", at=[kx + dx, ky + dy])
                return (kx + dx, ky + dy)
        self.deselect()
        self.log(event="stockpile_not_found")
        return (kx + STOCKPILE_OFFSET[0], ky + STOCKPILE_OFFSET[1])

    # measured (run 7 end): the next stockpile tile went in at +140,+31 from the first one's click
    # point; (156,0) and (78,48) were refused. Variants around it, chained from every tile.
    STOCK_STEPS = [(140, 31), (140, 15), (150, 45), (125, 40), (70, 80), (0, 100), (-70, 80)]

    def wood_cap(self):
        """Measured: 1 tile held 192 wood, 2 tiles 288, 4 tiles 576 (~144 a tile)."""
        return max(192, 144 * self.stockpiles)

    def build_stockpile(self):
        """Another stockpile tile next to the existing ones (each holds 192 wood)."""
        tiles = [self.stockpile] + getattr(self, "stock_new", [])
        tried = getattr(self, "stock_tried", set())
        for bx, by in reversed(tiles):
            for dx, dy in self.STOCK_STEPS:
                x, y = bx + dx, by + dy
                if (x, y) in tried or not (40 < x < 980 and 40 < y < 600) or (x > 790 and y > 520):
                    continue
                if any(abs(x - tx) < 60 and abs(y - ty) < 40 for tx, ty in tiles):
                    continue
                tried.add((x, y))
                self.stock_tried = tried
                if self.try_place("stockpile", x, y):
                    self.stock_new = getattr(self, "stock_new", []) + [(x, y)]
                    self.stockpiles += 1
                    self.log(event="built", building="stockpile", at=[x, y], offset=[dx, dy])
                    return True
                if len(tried) % 4 == 0:
                    break            # a few tries per month; the rest next month
        self.log(event="build_failed", building="stockpile")
        return False

    # ---------------------------------------------------------------- running the town
    def state(self):
        s = self.book()
        # a walker in front of the building opens his own panel instead: retry a little aside
        aside = [(0, 0), (12, -8), "unstick", (0, 0), (-12, 8)]
        for a in aside:
            if a == "unstick":
                self.unstick(); continue
            g = read_granary(self.m, (self.granary[0] + a[0], self.granary[1] + a[1]), self.digits)
            if g.get("food") is not None:
                break
        for a in aside:
            if a == "unstick":
                self.unstick(); continue
            st = read_stockpile(self.m, (self.stockpile[0] + a[0], self.stockpile[1] + a[1]), self.digits)
            if st.get("wood") is not None:
                break
        s.update(g)
        s["wood"] = st.get("wood")
        return s

    def step(self, s):
        """One decision per month, from what the screen says."""
        wood = s.get("wood")
        if wood is None:
            wood = 999   # unreadable: try anyway, a placement we can't afford just won't stick
        people, housing = s.get("people") or 0, s.get("housing") or 0
        food, months = s.get("food"), s.get("months")
        orchards = self.counts.get("apple_farm", 0)
        cutters = self.counts.get("woodcutter", 0)
        # the stockpile is full when wood stops changing (caps measured 192, 288, 576: not a
        # clean per-tile number, so watch it instead of predicting it)
        if s.get("wood") is not None and getattr(self, "wood_month", None) != self.month:
            self.wood_month = self.month          # step() runs twice a month: one sample each
            self.wood_seen = (getattr(self, "wood_seen", []) + [s["wood"]])[-3:]
        seen = getattr(self, "wood_seen", [])
        wood_full = len(seen) >= 2 and seen[-1] == seen[-2] and seen[-1] >= 150
        # 1. food first: enough orchards for the people we have and expect soon
        want_orchards = max(2, -(-(min(housing, self.jobs + 24) + 4) // 12))
        food_short = orchards < want_orchards or (months is not None and months < 3)
        if wood >= 5 and food_short and self.month >= getattr(self, "no_farm_until", 0):
            if self.build("apple_farm", self.farm_candidates(), half=(170, 85), tries=3):
                return "orchard"
            if self.farm_away():
                return "orchard_away"
            self.no_farm_until = self.month + 3   # nowhere for now: don't spend every month looking
        # 2. wood income
        if wood >= 3 and (cutters < 2 or (wood < 30 and cutters < 1 + people // 10)):
            if self.build("woodcutter", self.wood_candidates()):
                return "woodcutter"
        # 3. people only come while idle < 24: when the campfire is nearly full, add a job
        #    (not while food is short: more people would only eat more)
        #    The first stockpile held at most 192 wood (run 4): once wood is near that, more
        #    woodcutters are useless, so the new job is an orchard (food for the newcomers).
        if people >= self.jobs + 24 - 2 and wood >= 5:
            if not wood_full and not food_short and cutters < 2 + people // 4:
                if self.build("woodcutter", self.wood_candidates()):
                    return "job"
            elif self.month >= getattr(self, "no_farm_until", 0):
                if self.build("apple_farm", self.farm_candidates(), half=(170, 85), tries=3) or self.farm_away():
                    return "job_orchard"
                self.no_farm_until = self.month + 3
        # 4. storage: a full stockpile stops the woodcutters
        if wood_full and self.stockpiles < 8:
            if self.build_stockpile():
                return "stockpile"
        # 5. gold buys jobs that need no oasis: a chapel (1 priest, +religion)
        gold = s.get("gold") or 0
        chapels = self.counts.get("chapel", 0)
        if people >= self.jobs + 22 and gold >= 350 + 300 * chapels and chapels < 3:
            if self.build("chapel", self.ground_candidates(self.keep), half=(60, 45)):
                return "chapel"
        # 6. housing when nearly full
        if wood >= 6 and housing - people <= 4:
            if self.build("hovel", self.ground_candidates(self.keep), half=(45, 35)):
                return "hovel"
        return "wait"

    def opening(self):
        for name in ["apple_farm", "apple_farm"]:
            self.build(name, self.farm_candidates(), half=(170, 85))
        for _ in range(2):
            self.build("woodcutter", self.wood_candidates())
        self.build("hovel", self.ground_candidates(self.keep), half=(45, 35))

    def run(self, months, restart=True):
        focus_game()
        if restart:
            self.restart()
        self.found_town()
        self.opening()
        mc = MonthCounter()
        mc.update(self.look(0.1))
        for i in range(months):
            self.month = i
            self.kill.check()
            focus_game()       # run 10 lost map clicks for its last 10 months; keep the game in front
            s = self.state()
            action = self.step(s)
            if action != "wait":
                s2 = self.state()
                action += "+" + self.step(s2)
            policy = self.steward(s)
            if policy:
                action += "+" + policy
            self.log(event="month", n=i, action=action, jobs=self.jobs, tax=getattr(self, "tax", None),
                     rations=getattr(self, "rations", None), **s)
            start = mc.months
            t0 = time.time()
            while mc.months == start and time.time() - t0 < MONTH_S * 1.5:
                self.wait(1.5)
                mc.update(screen.grab())


def changed(a, b, cx, cy, r=50):
    x1, y1, x2, y2 = max(0, cx - r), max(0, cy - r), cx + r, min(620, cy + r)
    d = np.abs(a[y1:y2, x1:x2].astype(int) - b[y1:y2, x1:x2].astype(int)).sum(axis=2)
    return float((d > 60).mean())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--months", type=int, default=36)
    ap.add_argument("--no-restart", action="store_true")
    args = ap.parse_args()
    out = ROOT / "runs" / f"econ-{datetime.now():%Y%m%d-%H%M%S}.jsonl"
    bot = Bot(out)
    try:
        bot.run(args.months, restart=not args.no_restart)
    except KeyboardInterrupt:
        print("stopped (F12)")
    finally:
        bot.deselect()
        print("log:", out)


if __name__ == "__main__":
    main()
