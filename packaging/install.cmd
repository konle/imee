@echo off
rem Double-click to install Imee. Windows will ask for administrator approval.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
if errorlevel 1 pause
