#!/bin/bash
# build-agent.sh: build the agent twice, into both places it is loaded from.
#   target/      what the manager loads into a window it opens itself (the console's replay window)
#   target-dev/  what tools/deploy-agent.sh loads into the training windows
# Building only one leaves the other with an old agent: replays then get stuck in the lobby.
# (Run from WSL: cargo.exe is the Windows one; found on PATH, else in the Windows user's .cargo.)
cd "$(dirname "$0")/.." && { command -v cargo.exe >/dev/null || export PATH="$PATH:$(wslpath "$(cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')")/.cargo/bin"; }
cargo.exe build --release --target-dir target-dev 2>&1 | tail -1 && cargo.exe build --release 2>&1 | tail -1
ls -la --time-style='+%m-%d %H:%M' target/i686-pc-windows-msvc/release/shc_agent.dll target-dev/i686-pc-windows-msvc/release/shc_agent.dll | awk '{print $6, $7, $8}'
