@echo off
chcp 65001 >nul
cd /d "%~dp0"
pwsh -NoProfile -ExecutionPolicy Bypass -File "scripts\build-release.ps1"
if errorlevel 1 pause
