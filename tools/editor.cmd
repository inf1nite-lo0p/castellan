@echo off
rem The plan editor (console\src\bin\editor.rs): edit a game's plan while it plays, beside a game window.
rem   editor.cmd PLAN.json PID [SHADOW_PID]
rem SHADOW_PID: a second game window, for the Look ahead button (the plan played to its end there).
rem This PC's settings (the repository's local.env; tools\setup.sh writes it): a variable already set wins.
if exist "%~dp0..\local.env" for /f "usebackq eol=# tokens=1,* delims==" %%a in ("%~dp0..\local.env") do if not defined %%a set "%%a=%%b"
set "SHADOW="
if not "%~3"=="" set "SHADOW=--shadow %~3"
start "" "%~dp0..\console\target\x86_64-pc-windows-msvc\release\editor.exe" %1 --pid %2 %SHADOW%
