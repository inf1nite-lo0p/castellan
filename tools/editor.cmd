@echo off
rem The plan editor (console\src\bin\editor.rs): edit a game's plan while it plays, beside a game window.
rem   editor.cmd PLAN.json PID
start "" "%~dp0..\console\target\x86_64-pc-windows-msvc\release\editor.exe" %1 --pid %2
