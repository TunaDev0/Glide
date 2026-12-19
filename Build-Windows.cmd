@echo off
setlocal
cd /d "%~dp0"
call npm install || goto fail
call npm run tauri -- build --bundles nsis || goto fail
start "" explorer.exe "%CD%\target\release\bundle\nsis"
exit /b 0
:fail
echo Build failed. See docs\BUILD-WINDOWS.md
pause
exit /b 1
