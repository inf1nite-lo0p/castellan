@echo off
rem Keep shcman running: restart it if it exits (it exits with 3 when one is already running).
cd /d "%~dp0.."
rem 8 games for work, each on its own fast core (the even threads 14 down to 0), and 1 kept for watching (the console's replay window) on a slow core.
rem (i9-12900K: threads 0-15 are the 8 fast cores, two threads each; 16-23 are slow: a game there takes about three times as long.
rem Two games on the two threads of one fast core share it, so each runs at a little over half speed: one game a core.
rem The odd threads and the slow cores are left to the desktop and the trainer; the games run below normal priority.)
set SHCMAN_MAX_GAMES=9
set SHCMAN_CORES=14,12,10,8,6,4,2,0,16
set SHCMAN_RESERVE=1
rem This PC's own settings (not in git; see tools\local.example.cmd): where the game is, which Python.
if exist "%~dp0local.cmd" call "%~dp0local.cmd"
if not defined PYTHON set PYTHON=python
:loop
"%PYTHON%" tools\shcman.py >> "%TEMP%\shcman-console.log" 2>&1
if errorlevel 3 if not errorlevel 4 timeout /t 60 /nobreak >nul
timeout /t 5 /nobreak >nul
goto loop
