"""Teach the bot where things are on YOUR screen.

For each item: hover the mouse over it in the game and press F8. Press F12 to quit.
You can click normally in between (for example, open a category tab to reveal its buttons).

    python calibrate.py                      # record what the build order still needs
    python calibrate.py --redo               # record everything again
    python calibrate.py --only keep_center   # re-record specific points
"""
import argparse
import json
import queue
import sys
from pathlib import Path

from pynput import keyboard, mouse

from shcbot.win import focus_game, make_dpi_aware

ROOT = Path(__file__).parent
CAL_FILE = ROOT / "calibration.json"

HINTS = {
    "keep_center": "the MIDDLE of your keep on the map (do not move the camera after this!)",
    "neutral": "an empty part of the bottom stone panel where the cursor can rest",
    "cat_industry": "the INDUSTRY tab in the bottom panel (stockpile/woodcutter/quarry)",
    "cat_farm": "the FARM tab (apple/hunter/wheat/dairy)",
    "cat_town": "the TOWN tab (hovel/church/well)",
    "cat_castle": "the CASTLE tab",
    "cat_weapons": "the WEAPONS tab",
    "cat_food": "the FOOD PROCESSING tab (granary/bakery/mill)",
}


def needed_points(order_file):
    order = json.loads(Path(order_file).read_text())
    names = ["keep_center", "neutral"]
    for step in order["steps"]:
        for key in ("category", "button"):
            if step[key] not in names:
                names.append(step[key])
    return names


def hint(name):
    if name in HINTS:
        return HINTS[name]
    if name.startswith("btn_"):
        return f"the {name[4:].replace('_', ' ').upper()} building button (open its tab first)"
    return name


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--order", default=str(ROOT / "build_orders" / "basic_economy.json"))
    ap.add_argument("--redo", action="store_true")
    ap.add_argument("--only", nargs="*")
    args = ap.parse_args()

    make_dpi_aware()
    cal = json.loads(CAL_FILE.read_text()) if CAL_FILE.exists() else {}
    todo = args.only or [n for n in needed_points(args.order) if args.redo or n not in cal]
    if not todo:
        print("Everything is already calibrated. Use --redo to start over.")
        return

    events = queue.Queue()
    pointer = mouse.Controller()

    def on_press(key):
        if key == keyboard.Key.f8:
            events.put(("mark", pointer.position))
        elif key == keyboard.Key.f12:
            events.put(("quit", None))

    keyboard.Listener(on_press=on_press, daemon=True).start()
    focus_game()

    print(f"Calibrating {len(todo)} points. Hover + F8 to record, F12 to quit.\n")
    for name in todo:
        print(f"-> {name}: hover over {hint(name)}, then press F8")
        kind, pos = events.get()
        if kind == "quit":
            break
        cal[name] = [int(pos[0]), int(pos[1])]
        print(f"   saved {name} = {cal[name]}")
        CAL_FILE.write_text(json.dumps(cal, indent=2))

    print(f"\nSaved to {CAL_FILE}")


if __name__ == "__main__":
    sys.exit(main())
