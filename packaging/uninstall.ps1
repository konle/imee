# Uninstall Imee. Preserves the original Wanxiang folder and, by default,
# Imee's user data (settings, learned user dictionaries, logs).
# Run the uninstall.cmd placed inside the directory where Imee was installed.
[CmdletBinding()]
param(
    [string]$InstallDir = "",
    [switch]$RemoveUserData
)
$ErrorActionPreference = "Stop"
if (-not $InstallDir) {
    if ($PSScriptRoot) { $InstallDir = $PSScriptRoot } else { $InstallDir = "$env:ProgramFiles\Imee" }
}
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $quotedScript = '"' + $PSCommandPath + '"'
    $arguments = "-NoProfile -ExecutionPolicy Bypass -File $quotedScript -InstallDir `"$InstallDir`""
    if ($RemoveUserData) { $arguments += " -RemoveUserData" }
    $elevated = Start-Process -FilePath "powershell.exe" -Verb RunAs -ArgumentList $arguments -PassThru -Wait
    exit $elevated.ExitCode
}

$target = [IO.Path]::GetFullPath($InstallDir).TrimEnd('\')
$cli = Join-Path $target "imee-cli.exe"
if (Test-Path -LiteralPath $cli) {
    & $cli stop | Out-Null
    & $cli unregister-tsf | Out-Null
}
if (Test-Path -LiteralPath (Join-Path $target "imee-engine.exe")) {
    # Stop only an engine loaded from this exact installation directory.
    Get-Process imee-engine -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            if ([String]::Equals([IO.Path]::GetFullPath($_.Path), [IO.Path]::GetFullPath((Join-Path $target "imee-engine.exe")), [StringComparison]::OrdinalIgnoreCase)) {
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            }
        } catch { }
    }
}
if (Test-Path -LiteralPath (Join-Path $target "imee-tray.exe")) {
    Get-Process imee-tray -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            if ([String]::Equals([IO.Path]::GetFullPath($_.Path), [IO.Path]::GetFullPath((Join-Path $target "imee-tray.exe")), [StringComparison]::OrdinalIgnoreCase)) {
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            }
        } catch { }
    }
}
if (Test-Path -LiteralPath (Join-Path $target "imee-ui-host.exe")) {
    # Candidate-window helpers are disposable child processes of TSF hosts.
    Get-Process imee-ui-host -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            if ([String]::Equals([IO.Path]::GetFullPath($_.Path), [IO.Path]::GetFullPath((Join-Path $target "imee-ui-host.exe")), [StringComparison]::OrdinalIgnoreCase)) {
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            }
        } catch { }
    }
}
if (Test-Path -LiteralPath (Join-Path $target "imee-voice-worker.exe")) {
    Get-Process imee-voice-worker -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            if ([String]::Equals([IO.Path]::GetFullPath($_.Path), [IO.Path]::GetFullPath((Join-Path $target "imee-voice-worker.exe")), [StringComparison]::OrdinalIgnoreCase)) {
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
}
if (Test-Path -LiteralPath (Join-Path $target "imee-ai-host.exe")) {
    Get-Process imee-ai-host -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            if ([String]::Equals([IO.Path]::GetFullPath($_.Path), [IO.Path]::GetFullPath((Join-Path $target "imee-ai-host.exe")), [StringComparison]::OrdinalIgnoreCase)) {
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
}
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "ImeeEngine" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "ImeeTray" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "ImeeVoice" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "ImeeAi" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "ImeeUiHost" -ErrorAction SilentlyContinue

$root = [IO.Path]::GetPathRoot($target).TrimEnd('\')
$windows = [IO.Path]::GetFullPath($env:SystemRoot).TrimEnd('\')
if (-not $target -or $target -eq $root -or [String]::Equals($target, $windows, [StringComparison]::OrdinalIgnoreCase) -or $target.StartsWith($windows + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw "Refusing to remove a protected directory: $target"
}
if (-not (Test-Path -LiteralPath (Join-Path $target "imee_tsf.dll")) -and -not (Test-Path -LiteralPath (Join-Path $target "imee.exe"))) {
    throw "The target does not look like an Imee installation directory: $target"
}
# Run the actual removal from a short-lived helper so this script is no longer
# being read from the directory it removes.
$helper = Join-Path $env:TEMP ("imee-uninstall-{0}.ps1" -f [Guid]::NewGuid().ToString("N"))
@"
Start-Sleep -Milliseconds 500
Remove-Item -LiteralPath '$($target.Replace("'", "''"))' -Recurse -Force -ErrorAction Stop
"@ | Set-Content -LiteralPath $helper -Encoding ascii
Start-Process -FilePath "powershell.exe" -ArgumentList "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$helper`"" -WindowStyle Hidden
if ($RemoveUserData) {
    $homeDir = Join-Path $env:LOCALAPPDATA "Imee"
    if (Test-Path -LiteralPath $homeDir) {
        Remove-Item -LiteralPath $homeDir -Recurse -Force
        Write-Host "Removed Imee user data at $homeDir"
    }
}
Write-Host "Imee has been unregistered and its program folder is being removed: $target"
Write-Host "Your Wanxiang directory was never modified."
