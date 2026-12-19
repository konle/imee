@echo off
rem Double-click to remove Imee. User data is kept unless -RemoveUserData is passed.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0uninstall.ps1" %*
pause
