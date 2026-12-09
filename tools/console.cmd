@echo off
rem The console: the training figures, the replays, and every game window live when asked.
rem The Rust one (console\) if it is built, else the older Python one (tools\console_legacy.py).
rem Build:  cd console  &&  cargo build --release --target x86_64-pc-windows-msvc
set CONSOLE=%~dp0..\console\target\x86_64-pc-windows-msvc\release\shc-console.exe
if exist "%CONSOLE%" (
  start "" "%CONSOLE%" %*
) else (
  start "" "C:\Users\Mohammad\AppData\Local\Programs\Python\Python312\pythonw.exe" "%~dp0console_legacy.py" %*
)
