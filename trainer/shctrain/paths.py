"""Where the trainer's data lives.

The code is in the repository (trainer/); the data (every run's games, 2 GB and
growing) is not, and stays in a folder of its own. That folder is named, in this order, by

  1 SHC_DATA: the environment variable, or the line in the repository's local.env
    (shcbot/local.py; tools/setup.sh writes it),
  2 the one line of the file trainer/data.path (the older way; not in git),
  3 the trainer's own folder, when it has a runs/ folder (the layout before the repository).

None of these: an error. A run is never started in a new, empty place by accident.
"""
import os

from shcbot.local import setting

TRAINER = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))


def data():
    d = setting("SHC_DATA")
    f = os.path.join(TRAINER, "data.path")
    if not d and os.path.exists(f):
        d = open(f).read().strip()
    if not d and os.path.isdir(os.path.join(TRAINER, "runs")):
        d = TRAINER
    if not d or not os.path.isdir(os.path.join(d, "runs")):
        raise SystemExit(f"the trainer's data folder is not set or has no runs/ in it ({d!r}): "
                         f"run tools/setup.sh, or put SHC_DATA=... in the repository's local.env")
    return d


DATA = data()
RUNS = os.path.join(DATA, "runs", "train")
