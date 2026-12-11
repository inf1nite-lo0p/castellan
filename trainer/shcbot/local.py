"""This PC's settings: where the game is, where the data goes, which Python runs the manager.

One file at the repository's root, `local.env` (not in git; `tools/setup.sh` writes it, and
`local.example.env` shows every setting). A line is NAME=value; `#` starts a comment. A variable
of the same name in the environment wins over the file, so one run can differ without an edit.

Standard library only: the game manager (Windows Python) and the trainer (WSL) both read it.
"""
from pathlib import Path
import os

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
FILE = os.path.join(ROOT, "local.env")
REPO = Path(ROOT)          # the same, as a Path

# Every setting there is: its name and what it is. (A name not listed here is a mistake.)
SETTINGS = {
    "SHC_GAME_DIR": "the folder Stronghold Crusader 1.1 is installed in (a Windows path)",
    "SHC_DATA": "the data folder as the trainer sees it (in WSL: a Linux path); runs go in its runs/train",
    "SHC_RUNS": "that data folder's runs\\train as Windows sees it (a \\\\wsl.localhost path), for the console",
    "SHCMAN_QUEUE": "the game manager's request folder as the trainer sees it (in WSL: /mnt/c/.../Temp/shcman)",
    "PYTHON": "the Windows Python that runs the game manager",
    "SHCMAN_MAX_GAMES": "how many game windows may run at once (default 12, never more than cores)",
    "SHCMAN_CORES": "which CPU threads the games are pinned to, one each: 14,12,10 or 16-23 (default: all)",
    "SHCMAN_RESERVE": "how many of those windows are kept for watching, not training (default 1)",
}


def read(path=FILE):
    """The file's settings as a dict (empty when there is no file)."""
    out = {}
    try:
        lines = open(path, encoding="utf-8").read().splitlines()
    except OSError:
        return out
    for line in lines:
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        name, value = line.split("=", 1)
        out[name.strip()] = value.strip()
    return out


def setting(name, default=None):
    """One setting: the environment's, else the file's, else `default`."""
    if name not in SETTINGS:
        raise KeyError(f"{name!r} is not a setting (shcbot/local.py lists them)")
    return os.environ.get(name) or read().get(name) or default


def need(name):
    """A setting that must be there: an error that says how to set it when it is not."""
    v = setting(name)
    if not v:
        raise SystemExit(f"{name} is not set: {SETTINGS[name]}. Run tools/setup.sh, or put a line "
                         f"{name}=... in {FILE} (see local.example.env)")
    return v


# --- paths on the other side (WSL <-> Windows), for scripts that start Windows programs ---

def wsl(path):
    """A Windows path as WSL sees it: C:\\x\\y -> /mnt/c/x/y (anything else is returned as it is)."""
    p = str(path)
    if len(p) > 2 and p[1] == ":" and p[2] in "\\/":
        return "/mnt/" + p[0].lower() + p[2:].replace("\\", "/")
    return p


def win(path):
    """A WSL path as Windows sees it: /mnt/c/x/y -> C:\\x\\y; other Linux paths through `wslpath -w`."""
    p = str(path)
    if p.startswith("/mnt/") and len(p) > 6 and p[6] == "/":
        return p[5].upper() + ":" + p[6:].replace("/", "\\")
    if p.startswith("/"):
        import subprocess
        return subprocess.run(["wslpath", "-w", p], capture_output=True, text=True).stdout.strip() or p
    return p


def data():
    """The data folder (SHC_DATA)."""
    return Path(need("SHC_DATA"))


def win_temp():
    """Windows' temp folder as WSL sees it: where the manager's queue folder is."""
    return Path(need("SHCMAN_QUEUE")).parent


def win_python():
    """The Windows Python (PYTHON), as a path WSL can start."""
    return wsl(need("PYTHON"))
