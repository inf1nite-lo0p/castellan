#!/bin/bash
# deploy-policy.sh PID...: load the agent built into target-policy/ (the policy-mode branch) into game windows.
# Unloads the old one first and waits until it is gone. Prints the pid and the checks (all True
# on a current agent): `steady` answers {'steady': ..., 'books': True} (books are emptied when a
# game starts, the default), and the help knows `near` and `rule`. Run from WSL; interrupts whatever the window is playing.
HERE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$HERE/trainer"
# (A copy is loaded, so the build can be redone while a window holds the agent.)
mkdir -p "$HERE/policy-runs/dll"
DLL="$HERE/policy-runs/dll/shc_agent-$(date +%s%N).dll"
cp "$HERE/target-policy/i686-pc-windows-msvc/release/shc_agent.dll" "$DLL"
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
(cd "$HERE"; n=0; until ./target-policy/i686-pc-windows-msvc/release/shc.exe --game $pid inject --dll "$(wslpath -w "$DLL")" >/dev/null 2>&1 || [ $n -gt 15 ]; do n=$((n+1)); sleep 1; done)
python3 -c "
from shcbot import man
h=str(man.call('agent $pid help',30)); st=man.call('agent $pid steady',30)
print($pid, st.get('ok') is True and 'steady' in st and st.get('books') is True, 'near' in h, 'rule ' in h, 'policy watch' in h)"
done
