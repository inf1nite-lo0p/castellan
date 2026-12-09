"""Where the trainer's data lives.

The code is in the repository (shc-bridge/trainer); the data (every run's games, 2 GB and
growing) is not, and stays in a folder of its own. That folder is named, in this order, by

  1 the environment variable SHC_DATA,
  2 the one line of the file trainer/data.path (not in git: each machine has its own),
  3 the trainer's own folder, when it has a runs/ folder (the layout before the repository).

None of these: an error. A run is never started in a new, empty place by accident.
"""
import os

TRAINER = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))


def data():
    d = os.environ.get("SHC_DATA")
    f = os.path.join(TRAINER, "data.path")
    if not d and os.path.exists(f):
        d = open(f).read().strip()
    if not d and os.path.isdir(os.path.join(TRAINER, "runs")):
        d = TRAINER
    if not d or not os.path.isdir(os.path.join(d, "runs")):
        raise SystemExit(f"the trainer's data folder is not set or has no runs/ in it ({d!r}): "
                         f"put its path in {f} or in SHC_DATA")
    return d


DATA = data()
RUNS = os.path.join(DATA, "runs", "train")
