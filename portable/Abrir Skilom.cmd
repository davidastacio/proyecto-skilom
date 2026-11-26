@echo off
setlocal
cd /d "%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Skilom.ps1" -Check
set "SKILOM_RESULT=%ERRORLEVEL%"
if /i not "%~1"=="--sin-pausa" pause
exit /b %SKILOM_RESULT%
