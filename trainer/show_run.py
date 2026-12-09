"""Print an economy-bot log (runs/econ-*.jsonl) as a short readable story.

    python3 show_run.py              # the newest log
    python3 show_run.py runs/econ-20261208-023905.jsonl
"""
import json
import sys
from pathlib import Path


def main():
    runs = Path(__file__).parent / "runs"
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else max(runs.glob("econ-*.jsonl"), key=lambda p: p.stat().st_mtime)
    print(path.name)
    for line in path.open():
        d = json.loads(line)
        t = d.pop("time", "")
        ev = d.pop("event")
        if ev == "month":
            print(f"{t} month {d['n']:2d}  {d['action']:28s} jobs {d['jobs']:2d}  popularity {d.get('popularity')}"
                  f"  people {d.get('people')}/{d.get('housing')}  food {d.get('food')} ({d.get('months')} mo)"
                  f"  wood {d.get('wood')}  gold {d.get('gold')}  tax {d.get('tax')} rations {d.get('rations')}")
        else:
            print(f"{t} {ev}: " + ", ".join(f"{k}={v}" for k, v in d.items()))


if __name__ == "__main__":
    main()
