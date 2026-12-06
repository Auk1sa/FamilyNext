@echo off
setlocal
cd /d "%~dp0"

where py >nul 2>nul
if errorlevel 1 (
    echo Python launcher "py" was not found. Install Python 3.11 x64 first.
    exit /b 1
)

py -3.11 -c "import PIL, ziglang" >nul 2>nul
if errorlevel 1 (
    echo Installing build dependencies...
    py -3.11 -m pip install -r requirements.txt
    if errorlevel 1 exit /b 1
)

py -3.11 scripts\build_native.py
if errorlevel 1 exit /b 1
py -3.11 tests\verify_build.py
if errorlevel 1 exit /b 1

echo.
echo Build completed: dist\FamilyNext.exe
pause
