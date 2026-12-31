@echo off
setlocal

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0visualizer-engine\Package-Windows.ps1" %*
set "EXIT_CODE=%ERRORLEVEL%"

if not "%EXIT_CODE%"=="0" (
    echo.
    echo Derleme basarisiz oldu. Cikis kodu: %EXIT_CODE%
    pause
)

exit /b %EXIT_CODE%
