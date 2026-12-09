@echo off
rem Keep shcman running: restart it if it exits (it exits with 3 when one is already running).
cd /d "%~dp0.."
rem 12 games for work on the fast threads 15 down to 4, and 1 kept for watching (the console's replay window) on a slow core.
rem (i9-12900K: threads 0-15 are fast, 16-23 slow: a game there takes about three times as long. 0-3 are left to the desktop.)
set SHCMAN_MAX_GAMES=13
set SHCMAN_CORES=15,14,13,12,11,10,9,8,7,6,5,4,16
set SHCMAN_RESERVE=1
:loop
"C:\Users\Mohammad\AppData\Local\Programs\Python\Python312\python.exe" tools\shcman.py >> "%TEMP%\shcman-console.log" 2>&1
if errorlevel 3 if not errorlevel 4 timeout /t 60 /nobreak >nul
timeout /t 5 /nobreak >nul
goto loop
