# Headless/scripted installation fallback. Most users should double-click the
# graphical Imee-Setup executable instead. Registers the TSF text service
# system-wide and enables it for the signed-in user (administrator required).
[CmdletBinding()]
param(
    [string]$WanxiangPath = "",
    [string]$InstallDir = "$env:ProgramFiles\Imee",
    [switch]$SkipEngineStart,
    [switch]$NoGui
)
$ErrorActionPreference = "Stop"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
$isAdmin = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "Imee needs administrator approval once to register a system text service."
    $quotedScript = '"' + $PSCommandPath + '"'
    $arguments = "-NoProfile -ExecutionPolicy Bypass -File $quotedScript"
    if ($WanxiangPath) { $arguments += ' -WanxiangPath "' + ($WanxiangPath -replace '"', '') + '"' }
    if ($SkipEngineStart) { $arguments += " -SkipEngineStart" }
    if ($NoGui) { $arguments += " -NoGui" }
    try {
        $elevated = Start-Process -FilePath "powershell.exe" -Verb RunAs -ArgumentList $arguments -PassThru -Wait
        exit $elevated.ExitCode
    } catch {
        Write-Error "Administrator approval was cancelled or unavailable. No changes were made."
        exit 1223
    }
}

$SourceDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$required = @("imee.exe", "imee-cli.exe", "imee-engine.exe", "imee_tsf.dll", "rime.dll")
foreach ($name in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $SourceDir $name))) {
        throw "The package is incomplete: $name is missing from $SourceDir"
    }
}
if (-not (Test-Path -LiteralPath (Join-Path $SourceDir "data\default.yaml"))) {
    throw "The package is incomplete: data\default.yaml (Rime shared presets) is missing."
}

Write-Host "Installing Imee to $InstallDir ..."
$resolvedSource = (Resolve-Path -LiteralPath $SourceDir).Path.TrimEnd('\')
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$resolvedTarget = (Resolve-Path -LiteralPath $InstallDir).Path.TrimEnd('\')
if ($resolvedSource -ne $resolvedTarget) {
    $items = @("imee.exe", "imee-cli.exe", "imee-engine.exe", "imee-voice-worker.exe", "imee-ai-host.exe", "imee-tray.exe", "imee-ui-host.exe", "imee_tsf.dll", "rime.dll", "data", "packaging", "uninstall.ps1", "install.ps1", "THIRD_PARTY_NOTICES.md", "README.md")
    foreach ($item in $items) {
        $from = Join-Path $SourceDir $item
        if (Test-Path -LiteralPath $from) {
            Copy-Item -LiteralPath $from -Destination $InstallDir -Recurse -Force
        }
    }
    # The 32-bit TSF payload carries the release version in its filename. Copy
    # the real payload file instead of hardcoding a version here; imee-cli
    # derives the matching System32/SysWOW64 names from its own build version.
    Get-ChildItem -LiteralPath $SourceDir -Filter "imee_tsf_*_x86.dll" -File -ErrorAction SilentlyContinue | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $InstallDir -Force
    }
}

# Make sure an engine running from an older folder is stopped before the DLL is replaced.
$cli = Join-Path $InstallDir "imee-cli.exe"
$dll = Join-Path $InstallDir "imee_tsf.dll"
if (Test-Path -LiteralPath $cli) {
    & $cli stop | Out-Null
}

Write-Host "Registering the Imee Text Services Framework component ..."
& $cli register-tsf --dll $dll
if ($LASTEXITCODE -ne 0) { throw "TSF registration failed (exit $LASTEXITCODE)." }

# Start the out-of-process Rime engine at sign-in. All linguistic state stays in imee-engine.exe,
# never inside applications hosting imee_tsf.dll.
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
if (-not (Test-Path -LiteralPath $runKey)) { New-Item -Path $runKey -Force | Out-Null }
$engine = Join-Path $InstallDir "imee-engine.exe"
$homeDir = Join-Path $env:LOCALAPPDATA "Imee"
Set-ItemProperty -Path $runKey -Name "ImeeEngine" -Value ('"' + $engine + '" --home "' + $homeDir + '"')
$tray = Join-Path $InstallDir "imee-tray.exe"
$uiHost = Join-Path $InstallDir "imee-ui-host.exe"
if (Test-Path -LiteralPath $uiHost) {
    Set-ItemProperty -Path $runKey -Name "ImeeUiHost" -Value ('"' + $uiHost + '" --broker --home "' + $homeDir + '"')
}
if (Test-Path -LiteralPath $tray) {
    Set-ItemProperty -Path $runKey -Name "ImeeTray" -Value ('"' + $tray + '" --home "' + $homeDir + '"')
    Start-Process -FilePath $tray -ArgumentList @("--home", $homeDir) -ErrorAction SilentlyContinue
}

if ($WanxiangPath) {
    Write-Host "Deploying Wanxiang from $WanxiangPath (first build can take about a minute) ..."
    & $cli deploy --wanxiang $WanxiangPath --no-start
    if ($LASTEXITCODE -ne 0) { throw "Imee deployment failed. See $homeDir\logs." }
} else {
    Write-Host "No Wanxiang path was supplied. Open Imee settings to choose your lexicon folder and deploy."
}

if (-not $SkipEngineStart) {
    Write-Host "Starting the Rime engine ..."
    # Start through Explorer so the long-lived engine runs with the interactive
    # user's normal (medium) integrity, never with this elevated installer token.
    Start-Process -FilePath "explorer.exe" -ArgumentList ('"' + $engine + '"')
    Start-Sleep -Seconds 2
    & $cli status | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "The engine is not confirmed yet. Switch to Imee with Win+Space or open Imee settings to check status."
    }
}

Write-Host ""
Write-Host "Imee is installed. Press Win+Space to select 'Imee' in the input method list."
Write-Host "Inside Imee, press Ctrl+grave to open the Wanxiang status menu."
Write-Host "The Wanxiang source folder was not modified. Imee data lives in $homeDir."
if (-not $NoGui) {
    Start-Process -FilePath (Join-Path $InstallDir "imee.exe")
}
