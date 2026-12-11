@echo off
rem The console: the training figures, the replays, and every game window live when asked.
rem Build:  cd console  &&  cargo build --release --target x86_64-pc-windows-msvc
set CONSOLE=%~dp0..\console\target\x86_64-pc-windows-msvc\release\shc-console.exe
if exist "%~dp0local.cmd" call "%~dp0local.cmd"
start "" "%CONSOLE%" %*
