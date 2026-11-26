@echo off
setlocal
cd /d "%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Preparar FSR.ps1"
set "SKILOM_RESULT=%ERRORLEVEL%"
pause
exit /b %SKILOM_RESULT%
