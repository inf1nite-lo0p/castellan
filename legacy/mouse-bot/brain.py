"""The bot's first brain: keep the people happy and earn gold, like a steward.

Every tick it reads popularity and gold, looks up *why* popularity is moving in the book,
checks taxes and rations, then makes at most one change:

  popularity falling or low  -> lower taxes; if food is the problem, better rations
  popularity high and steady -> raise taxes one step (but never above "average")

    python brain.py              # observe + act, every 20 s
    python brain.py --dry-run    # observe and say what it would do, change nothing
    python brain.py --ticks 5    # stop after 5 ticks

Camera must stay where calibrate put it (keep and granary positions). F12 stops it.
"""
import argparse
import json
import time
from datetime import datetime
from pathlib import Path

import pydirectinput

from shcbot.game import Game, GameMismatch
from shcbot.labels import FULL_RATIONS, NO_TAXES, RATION_NAMES, TAX_NAMES
from shcbot.mouse import Mouse
from shcbot.win import KillSwitch, focus_game, make_dpi_aware

ROOT = Path(__file__).parent
MAX_TAX = 5           # "average": higher taxes cost more popularity than they are worth early on
HAPPY = 80            # raise taxes only above this popularity
COMFORT = 75          # a falling popularity is only fixed below this
WORRIED = 60          # below this, act even if this month looks fine


def decide(state):
    """Return (action, argument, reason). Pure function: easy to test and to change.

    A slow fall while popularity is high is fine (that is the price of taxes). It acts on a
    fall only once popularity drops below COMFORT, so it doesn't flip-flop every tick.
    """
    pop, reasons, tax, rations = state["popularity"], state["reasons"], state["tax"], state["rations"]
    falling = reasons["coming_month"] < 0
    low = state["popularity_red"] or (pop is not None and pop < WORRIED)
    uncomfortable = low or (falling and (pop is None or pop < COMFORT))

    if uncomfortable:
        if reasons["food"] < 0 and rations < FULL_RATIONS:
            return "rations", rations + 1, "food is hurting popularity"
        if tax > NO_TAXES:
            return "tax", tax - 1, "popularity is dropping and taxes are on"
        if low and tax > 0 and (state["gold"] or 0) > 1000:
            return "tax", tax - 1, "popularity is low: pay a bribe"
        if reasons["crowding"] < 0:
            return None, None, "crowding hurts: needs hovels (not automated yet)"
        return None, None, "popularity is dropping for a reason I can't fix yet"

    if pop is not None and pop >= HAPPY and not falling and tax < MAX_TAX:
        return "tax", tax + 1, f"popularity {pop} is high: earn some gold"
    if falling:
        return None, None, f"slowly dropping but still {pop}: fine for now"
    return None, None, "all good"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--ticks", type=int, default=0, help="stop after this many ticks (0 = forever)")
    ap.add_argument("--every", type=float, default=20.0, help="seconds between ticks")
    args = ap.parse_args()

    make_dpi_aware()
    cal = json.loads((ROOT / "calibration.json").read_text())
    missing = [k for k in ("keep", "granary") if k not in cal]
    if missing:
        raise SystemExit(f"calibration.json needs {missing}: python calibrate.py --only {' '.join(missing)}")

    log_path = ROOT / "runs" / f"brain-{datetime.now():%Y%m%d-%H%M%S}.jsonl"
    log_path.parent.mkdir(exist_ok=True)
    kill = KillSwitch()
    game = Game(Mouse(kill, speed=2.0), cal)
    focus_game()
    print(f"Brain is live{' (dry run)' if args.dry_run else ''}. F12 = stop. Log: {log_path}")

    tick = 0
    try:
        while not args.ticks or tick < args.ticks:
            tick += 1
            kill.check()
            state = game.corner()
            state["reasons"] = game.reasons()
            state["tax"] = game.tax()
            state["rations"] = game.rations()
            game.deselect()
            action, arg, why = decide(state)

            hurting = [k for k, v in state["reasons"].items() if v < 0 and k != "coming_month"]
            print(f"[{datetime.now():%H:%M:%S}] popularity {state['popularity']} gold {state['gold']} | "
                  f"tax '{TAX_NAMES[state['tax']]}' rations '{RATION_NAMES[state['rations']]}' | "
                  f"next month {'+' if state['reasons']['coming_month'] > 0 else '-' if state['reasons']['coming_month'] < 0 else '0'}"
                  f"{' | hurting: ' + ', '.join(hurting) if hurting else ''}")
            if action and not args.dry_run:
                before, after = game.set_tax(arg) if action == "tax" else game.set_rations(arg)
                names = TAX_NAMES if action == "tax" else RATION_NAMES
                print(f"   -> {action}: '{names[before]}' -> '{names[after]}' ({why})")
            else:
                print(f"   -> {'would do: ' + action + ' -> ' + (TAX_NAMES if action == 'tax' else RATION_NAMES)[arg] if action else 'no change'} ({why})")

            with open(log_path, "a") as f:
                f.write(json.dumps({"t": datetime.now().isoformat(timespec="seconds"), **state,
                                    "action": action, "arg": arg, "why": why,
                                    "dry_run": args.dry_run}) + "\n")
            for _ in range(int(args.every * 10)):  # wait, but stay responsive to F12
                kill.check()
                time.sleep(0.1)
    except GameMismatch as e:
        print(f"STOPPED: {e}")
    except (KeyboardInterrupt, pydirectinput.FailSafeException):
        print("Stopped.")


if __name__ == "__main__":
    main()
