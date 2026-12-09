# After a restart of the PC

Everything below is run from WSL unless it says Windows.

1. Start the game manager (Windows; it keeps itself running):
   `powershell.exe -NoProfile -Command "Start-Process cmd.exe -ArgumentList '/c','C:\Users\Mohammad\dev\shc-bridge\tools\shcman-loop.cmd' -WindowStyle Minimized"`
   Check: `cd trainer && python3 -c "from shcbot import man; print(man.call('ping', 10))"`
2. Open game windows (12 on the fast threads 15..4; a 13th slot, on a slow core, is kept for watching a replay):
   `python3 -c "from shcbot import man; print(man.call('launch 12', 900))"`
   Check with `man.call('games')` that their cores are 4..15.
3. Load the agent into each window: `tools/deploy-agent.sh PID...` (pids from `man.call('games')`).
   The agent is built with `cargo.exe build --release --target-dir target-dev`.
4. Tests: `cd trainer && python3 -m unittest discover -s tests -t .`
5. Rehearsal with the long run's exact settings; start the run only on PASS:
   `python3 -m shctrain.preflight --pids P1 ... P8 -- --near-all 40 --needs-market --no-waits --no-twins`
6. The long run (a run keeps its settings in runs/train/NAME/settings.json; a resume uses them):
   `nohup python3 -m shctrain.search econ4 --pids ... --seed 4 --near-all 40 --needs-market --no-waits --no-twins >> "$(cat data.path)/runs/train/econ4.log" 2>&1 &`
   Later: the same with `--resume`.
7. Beside it: `"$(cat data.path)/.venv-store/bin/python" -m shctrain.store convert econ4 --watch` and
   `python3 ../tools/insights.py econ4 --every 120`.
8. The console: `tools\console.cmd` (Windows).
