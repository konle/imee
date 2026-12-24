@echo off
setlocal
rem One-command release build for Imee.
rem Usage: build.cmd [-SkipTests] [-RimeRuntimeDir <override-directory>]
rem By default the pinned official librime release is fetched and verified by scripts\prepare-rime.ps1.
set "SCRIPT=%~dp0scripts\build-release.ps1"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%SCRIPT%" %*
set "RC=%ERRORLEVEL%"
if not "%RC%"=="0" (
  echo.
  echo Imee release build failed with exit code %RC%.
  endlocal & exit /b %RC%
)
echo.
echo Release build finished. See the dist folder for Imee-Setup-*.exe and its SHA-256.
endlocal & exit /b 0
