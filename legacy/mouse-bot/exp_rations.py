"""Experiment: how rations change food use and popularity.

    python exp_rations.py GRANARY_X GRANARY_Y [months_per_phase]

Phases: full, half, extra, then back to full. In each phase the granary is read about every
13 s; the log goes to runs/exp-rations-<time>.jsonl and a summary per phase is printed.
"""
import json
import sys
import time
from datetime import datetime

from shcbot import screen
from shcbot.digits import DigitReader
from shcbot.labels import RATION_BOWLS, LabelReader
from shcbot.mouse import Mouse
from shcbot.win import KillSwitch, focus_game, make_dpi_aware
from watch import ROOT, MonthCounter, read_book, read_granary

MONTH_S = 26.2


def set_rations(mouse, gxy, level, labels, tries=3):
    got = None
    for _ in range(tries):
        mouse.move(40, 700); mouse.right_click(); mouse.right_click()
        mouse.click(*gxy)
        mouse.move(40, 700)
        time.sleep(0.5)
        if labels.title(screen.grab()) != "granary":
            continue  # a peasant walked in front of the granary: try again
        mouse.click(*RATION_BOWLS[level])
        mouse.move(40, 700)
        time.sleep(0.5)
        got = labels.ration_level(screen.grab())
        if got == level:
            break
    mouse.right_click(); mouse.right_click()
    if got != level:
        raise SystemExit(f"wanted rations {level}, granary shows {got}")


def main():
    gxy = (int(sys.argv[1]), int(sys.argv[2]))
    months = float(sys.argv[3]) if len(sys.argv) > 3 else 4
    make_dpi_aware()
    kill = KillSwitch()
    mouse = Mouse(kill, speed=2.5)
    focus_game()
    reader, labels = DigitReader(), LabelReader()
    out = ROOT / "runs" / f"exp-rations-{datetime.now():%H%M%S}.jsonl"
    with out.open("w") as f:
        for name, level in [("full", 2), ("half", 1), ("extra", 3), ("full", 2)]:
            set_rations(mouse, gxy, level, labels)
            counter = MonthCounter()
            t0 = time.time()
            rows = []
            while time.time() - t0 < months * MONTH_S:
                kill.check()
                row = {"phase": name, "t": round(time.time() - t0, 1)}
                row["month"] = counter.update(screen.grab())
                row.update(read_book(screen.grab(), reader))
                row.update(read_granary(mouse, gxy, reader))
                rows.append(row)
                f.write(json.dumps(row) + "\n"); f.flush()
                time.sleep(12)
            food = [r["food"] for r in rows if r.get("food") is not None]
            pop = [r["popularity"] for r in rows if r.get("popularity") is not None]
            print(f"{name:5s}: food {food[0] if food else None} -> {food[-1] if food else None}, "
                  f"popularity {pop[0] if pop else None} -> {pop[-1] if pop else None}, "
                  f"people {rows[-1].get('people')}, samples food {food}", flush=True)
    print("log:", out)


if __name__ == "__main__":
    main()
