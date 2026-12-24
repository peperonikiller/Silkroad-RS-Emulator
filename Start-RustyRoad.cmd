@echo off
setlocal
cd /d "%~dp0" || exit /b 1
title RustyRoad - Local Server
py -3 -c "import tomllib" >nul 2>&1
if not errorlevel 1 (
    py -3 -u tools\start_local.py %*
    goto finish
)
python -c "import tomllib" >nul 2>&1
if errorlevel 1 (
    echo Install Python 3.11 or newer with the Python launcher or add it to PATH.
    pause
    exit /b 1
)
python -u tools\start_local.py %*
:finish
if errorlevel 1 (
    echo Setup stopped. Read the message above before trying again.
    pause
    exit /b 1
)
