@echo off
rem Keep shcman running: restart it if it exits (it exits with 3 when one is already running).
cd /d "%~dp0.."
rem How many games run at once and on which cores is this PC's own business: SHCMAN_MAX_GAMES,
rem SHCMAN_CORES and SHCMAN_RESERVE in local.env (tools\shcman.py explains them; it has defaults).
rem This PC's settings (the repository's local.env; tools\setup.sh writes it): a variable already set wins.
if exist "%~dp0..\local.env" for /f "usebackq eol=# tokens=1,* delims==" %%a in ("%~dp0..\local.env") do if not defined %%a set "%%a=%%b"
if not defined PYTHON set PYTHON=python
:loop
"%PYTHON%" tools\shcman.py >> "%TEMP%\shcman-console.log" 2>&1
if errorlevel 3 if not errorlevel 4 timeout /t 60 /nobreak >nul
timeout /t 5 /nobreak >nul
goto loop
