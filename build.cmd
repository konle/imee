@echo off
setlocal
rem One-command release build for Imee.
rem Usage: build.cmd [-RimeRuntimeDir "C:\Program Files\Rime\weasel-0.17.4"] [-SkipTests]
rem Optional: set IMEE_RIME_RUNTIME_DIR to point at the installed Weasel folder.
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
