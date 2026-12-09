@echo off
rem Keep shcman running: restart it if it exits (it exits with 3 when one is already running).
cd /d "%~dp0.."
rem 17 games on cores 23 down to 7: 16 for work and 1 kept for watching (the console's replay window).
set SHCMAN_MAX_GAMES=17
set SHCMAN_CORES=23,22,21,20,19,18,17,16,15,14,13,12,11,10,9,8,7
set SHCMAN_RESERVE=1
:loop
"C:\Users\Mohammad\AppData\Local\Programs\Python\Python312\python.exe" tools\shcman.py >> "%TEMP%\shcman-console.log" 2>&1
if errorlevel 3 if not errorlevel 4 timeout /t 60 /nobreak >nul
timeout /t 5 /nobreak >nul
goto loop
