#!/bin/bash
# setup.sh: write this PC's settings (local.env) and check that everything needed is there.
#
#   tools/setup.sh --game "C:\Games\Stronghold Crusader" [--data ~/castellan-data]
#   tools/setup.sh --check          # only the checks, with what is already in local.env
#   tools/setup.sh --install-map    # also copy the map (maps/) into the game's maps folder
#
# Run it in WSL, from anywhere. It finds the rest itself: the Windows temp folder (the game
# manager's queue), a Windows Python, and how Windows sees the data folder. Nothing is installed
# and nothing outside local.env and the data folder is written. Run it again at any time.
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
ENV="$HERE/local.env"
GAME="" DATA="" CHECK=0 INSTALL_MAP=0
while [ $# -gt 0 ]; do
  case "$1" in
    --game) GAME="$2"; shift 2 ;;
    --data) DATA="$2"; shift 2 ;;
    --check) CHECK=1; shift ;;
    --install-map) INSTALL_MAP=1; CHECK=1; shift ;;
    -h|--help) sed -n 2,11p "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown argument: $1 (see --help)"; exit 2 ;;
  esac
done
get() { [ -f "$ENV" ] && grep -m1 "^$1=" "$ENV" | cut -d= -f2-; }
win() { cmd.exe /c "$1" 2>/dev/null | tr -d '\r' | tail -1; }

if [ $CHECK -eq 0 ]; then
  [ -n "$GAME" ] || GAME="$(get SHC_GAME_DIR)"
  [ -n "$GAME" ] || { echo "Say where the game is: tools/setup.sh --game \"C:\\path\\to\\Stronghold Crusader\""; exit 2; }
  [ -n "$DATA" ] || DATA="$(get SHC_DATA)"
  [ -n "$DATA" ] || DATA="$HOME/castellan-data"
  DATA="$(realpath -m "$DATA")"
  mkdir -p "$DATA/runs/train"
  TEMP_WIN="$(win 'echo %TEMP%')"
  QUEUE="$(wslpath "$TEMP_WIN" 2>/dev/null)/shcman"
  PY="$(get PYTHON)"; [ -n "$PY" ] || PY="$(win 'where python' | head -1)"; [ -n "$PY" ] || PY=python
  RUNS="$(wslpath -w "$DATA/runs/train" 2>/dev/null)"
  KEEP="$( [ -f "$ENV" ] && grep -E '^(# ?)?SHCMAN_(MAX_GAMES|CORES|RESERVE)=' "$ENV" )"
  {
    echo "# This PC's settings (not in git). Written by tools/setup.sh; see local.example.env."
    echo "SHC_GAME_DIR=$GAME"
    echo "SHC_DATA=$DATA"
    echo "SHC_RUNS=$RUNS"
    echo "SHCMAN_QUEUE=$QUEUE"
    echo "PYTHON=$PY"
    [ -n "$KEEP" ] && echo "$KEEP"
  } > "$ENV"
  echo "wrote $ENV:"; sed 's/^/    /' "$ENV"; echo
fi

ok=0; bad=0
say() { if [ "$1" = ok ]; then ok=$((ok+1)); echo "  ok    $2"; else bad=$((bad+1)); echo "  MISSING  $2"; [ -n "${3:-}" ] && echo "           -> $3"; fi; }
have() { [ "$1" ] && say ok "$2" || say no "$2" "${3:-}"; }
echo "Checks:"
G="$(get SHC_GAME_DIR)"; GW="$(wslpath "$G" 2>/dev/null)"
have "$([ -f "$GW/Stronghold Crusader.exe" ] && echo 1)" "the game: $G" "SHC_GAME_DIR must be the folder that holds 'Stronghold Crusader.exe' (version 1.1)"
MAP="aw lub watchers.map"
if [ "$INSTALL_MAP" = 1 ] && [ -d "$GW/maps" ] && [ ! -f "$GW/maps/$MAP" ]; then cp "$HERE/maps/$MAP" "$GW/maps/" && echo "  copied the map into the game's maps folder"; fi
have "$([ -f "$GW/maps/$MAP" ] && echo 1)" "the map is in the game's maps folder" "tools/setup.sh --install-map   (copies maps/$MAP there)"
D="$(get SHC_DATA)"
have "$([ -d "$D/runs/train" ] && echo 1)" "the data folder: $D" "tools/setup.sh --data FOLDER makes it"
CARGO="$(command -v cargo.exe || echo "$(wslpath "$(win 'echo %USERPROFILE%')" 2>/dev/null)/.cargo/bin/cargo.exe")"
have "$([ -x "$CARGO" ] && echo 1)" "Rust on Windows (cargo.exe)" "install from https://rustup.rs on Windows"
RUSTUP="$(dirname "$CARGO")/rustup.exe"
have "$("$RUSTUP" target list --installed 2>/dev/null | grep -c i686-pc-windows-msvc | grep -v '^0$')" "the 32-bit Windows target (the game is 32-bit)" "rustup target add i686-pc-windows-msvc"
have "$([ -f "$HERE/target/i686-pc-windows-msvc/release/shc_agent.dll" ] && echo 1)" "the bridge is built" "tools/build-agent.sh"
have "$([ -f "$HERE/console/target/x86_64-pc-windows-msvc/release/shc-console.exe" ] && echo 1)" "the console is built" "cd console && cargo.exe build --release --target x86_64-pc-windows-msvc"
P="$(get PYTHON)"; PW="$(wslpath "$P" 2>/dev/null)"
have "$( { [ -x "$PW" ] || win 'where python' | grep -qi python; } && echo 1)" "a Windows Python for the game manager: $P" "install Python 3.10+ on Windows, then set PYTHON in local.env"
have "$(python3 -c 'import torch, numpy' 2>/dev/null && echo 1)" "PyTorch and NumPy in this shell's python3" "python3 -m venv .venv && . .venv/bin/activate && pip install -r trainer/requirements.txt"
have "$(cd "$HERE/trainer" && python3 -c 'from shcbot import man; import sys; sys.exit(0 if man.up() else 1)' 2>/dev/null && echo 1)" "the game manager is running" "on Windows: tools\\shcman-loop.cmd (leave its window open)"
echo; echo "$ok ok, $bad missing."
[ $bad -eq 0 ] && echo "Ready. Next: tools/windows.sh open 2, then see docs/getting-started.md."
exit $([ $bad -eq 0 ] && echo 0 || echo 1)
