@echo off
setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo [build] cargo not found. Install Rust from https://rustup.rs first.
  exit /b 1
)

echo [build] 1/4 building payload ...
cargo build --release -p familynext-payload
if errorlevel 1 exit /b 1

echo [build] 2/4 staging payload for embedding ...
if not exist "crates\loader\payload" mkdir "crates\loader\payload"
copy /y "target\release\FamilyNext.dll" "crates\loader\payload\FamilyNext.dll" >nul
if errorlevel 1 exit /b 1

echo [build] 3/4 building loader ...
cargo build --release -p familynext
if errorlevel 1 exit /b 1

if not exist dist mkdir dist
copy /y "target\release\FamilyNext.exe" "dist\FamilyNext.exe" >nul
if errorlevel 1 exit /b 1

echo [build] 4/4 verifying ...
powershell -NoProfile -ExecutionPolicy Bypass -File "scripts\verify.ps1" -Exe "dist\FamilyNext.exe" -Dll "crates\loader\payload\FamilyNext.dll"
if errorlevel 1 exit /b 1

echo [build] done: dist\FamilyNext.exe, dist\FamilyNext.dll
endlocal
