@echo off
rem The console: the training figures, the replays, and every game window live when asked.
rem Build:  cd console  &&  cargo build --release --target x86_64-pc-windows-msvc
set CONSOLE=%~dp0..\console\target\x86_64-pc-windows-msvc\release\shc-console.exe
rem This PC's settings (the repository's local.env; tools\setup.sh writes it): a variable already set wins.
if exist "%~dp0..\local.env" for /f "usebackq eol=# tokens=1,* delims==" %%a in ("%~dp0..\local.env") do if not defined %%a set "%%a=%%b"
start "" "%CONSOLE%" %*
