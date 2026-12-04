@echo off
chcp 65001 >nul
cd /d "%~dp0"
set "PS=pwsh"
where pwsh >nul 2>nul || set "PS=powershell"
%PS% -NoProfile -ExecutionPolicy Bypass -File "scripts\build-release.ps1"
if errorlevel 1 pause
