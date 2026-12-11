#!/bin/bash
# windows.sh: the game windows the manager runs.
#
#   tools/windows.sh open 8        # start 8 games (each gets the bridge agent); prints their pids
#   tools/windows.sh list          # the games running now
#   tools/windows.sh pids          # only the pids, on one line (for --pids)
#   tools/windows.sh close all     # close them all (or: close PID)
#
# Needs the game manager running on Windows (tools\shcman-loop.cmd). Run from WSL.
cd "$(dirname "$0")/../trainer" || exit 1
case "${1:-list}" in
  open)  python3 - "${2:-1}" <<'PY'
import sys
from shcbot import man
r = man.call(f"launch {int(sys.argv[1])}", 900)
if not r.get("ok"):
    sys.exit(f"could not open: {r.get('error', r)}")
print("opened:", " ".join(str(g.get("pid", g)) if isinstance(g, dict) else str(g) for g in r["launched"]))
PY
  ;;
  list)  python3 -c "
from shcbot import man
gs = man.call('games', 20).get('games', [])
print(f'{len(gs)} game(s) running')
for g in gs: print('  pid', g.get('pid'), ' core', g.get('core'), ' agent', g.get('agent'), ' ', g.get('role') or '')" ;;
  pids)  python3 -c "
from shcbot import man
print(' '.join(str(g['pid']) for g in man.call('games', 20).get('games', [])))" ;;
  close) python3 -c "
import sys
from shcbot import man
print(man.call('kill ' + sys.argv[1], 60))" "${2:?close all, or close PID}" ;;
  *) sed -n 2,9p "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
