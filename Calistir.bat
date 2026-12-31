@echo off
setlocal

set "TARGET=%~dp0visualizer-engine\target\windows-portable\Baslat.bat"

if not exist "%TARGET%" (
    echo Derlenmis uygulama bulunamadi. Once derleme betigini calistirin.
    pause
    exit /b 1
)

call "%TARGET%" %*
exit /b %ERRORLEVEL%
