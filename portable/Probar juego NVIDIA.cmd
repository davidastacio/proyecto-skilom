@echo off
setlocal
cd /d "%~dp0"
if "%~1"=="" goto preguntar
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Skilom.ps1" -GameExe "%~1"
goto terminar
:preguntar
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Skilom.ps1"
:terminar
set "SKILOM_RESULT=%ERRORLEVEL%"
pause
exit /b %SKILOM_RESULT%
