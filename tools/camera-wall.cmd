@echo off
rem The camera wall: every game window live in one window, and the replays.
rem The Rust one (wall\) if it is built, else the older Python one (tools\camera_wall.py).
rem Build:  cd wall  &&  cargo build --release --target x86_64-pc-windows-msvc
set WALL=%~dp0..\wall\target\x86_64-pc-windows-msvc\release\shc-wall.exe
if exist "%WALL%" (
  start "" "%WALL%" %*
) else (
  start "" "C:\Users\Mohammad\AppData\Local\Programs\Python\Python312\pythonw.exe" "%~dp0camera_wall.py" %*
)
