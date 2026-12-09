#!/bin/bash
# deploy-agent.sh PID...: load the built agent (target-dev) into game windows.
# Unloads the old one first and waits until it is gone. Prints the pid and three checks (all True
# on a current agent). Run from WSL; interrupts whatever the window is playing.
HERE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$HERE/trainer"
for pid in "$@"; do
python3 - "$pid" <<'PY'
import sys, time
from shcbot import man
pid=sys.argv[1]
for _ in range(10):
    try:
        man.call(f'agent {pid} unload',20)
    except Exception:
        pass
    man.call(f'release {pid}',20)
    time.sleep(0.7)
    try:
        if not man.call(f'agent {pid} ping',5).get('ok'): break
    except Exception: break
PY
(cd "$HERE"; n=0; until ./target-dev/i686-pc-windows-msvc/release/shc.exe --game $pid inject --dll "$(wslpath -w "$HERE/target-dev/i686-pc-windows-msvc/release/shc_agent.dll")" >/dev/null 2>&1 || [ $n -gt 15 ]; do n=$((n+1)); sleep 1; done)
python3 -c "
from shcbot import man
h=str(man.call('agent $pid help',30)); print($pid,'steady' in h, 'near' in h, 'rule ' in h)"
done
