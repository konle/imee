# Build a self-contained Windows x64 preview of the Rune UI without touching
# the stable egui artifacts in dist\.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-rune-preview.ps1
#   ... [-SkipTests] [-Offline]
[CmdletBinding()]
param(
    [string]$PreviewVersion = "",
    [switch]$SkipTests,
    [switch]$Offline
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

$cargoArgs = @()
if ($Offline) { $cargoArgs += "--offline" }
$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw "Could not read the workspace version" }
if (-not $PreviewVersion) { $PreviewVersion = "$version-rune.1" }
Write-Host "Building Imee $version Rune preview $PreviewVersion (release) ..."
cargo build --workspace --release @cargoArgs
if ($LASTEXITCODE -ne 0) { throw "release cargo build failed" }

$installedTargets = @(rustup target list --installed)
if ($installedTargets -notcontains "i686-pc-windows-msvc") {
    rustup target add i686-pc-windows-msvc | Out-Null
}
cargo build -p imee-tsf --target i686-pc-windows-msvc --release @cargoArgs
if ($LASTEXITCODE -ne 0) { throw "x86 TSF companion build failed" }

if (-not $SkipTests) {
    cargo test -p imee-gui -p imee-ai-host @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "Rune UI/AI tests failed" }
}

$target = Join-Path $root "target\release"
$output = Join-Path $root "dist\rune-preview"
$stage = Join-Path $output "Imee-Rune-Preview"
$baseName = "Imee-Rune-Preview-$PreviewVersion-win-x64"
$zip = Join-Path $output "$baseName.zip"
$setup = Join-Path $output "$baseName-Setup.exe"
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $output | Out-Null
New-Item -ItemType Directory -Force -Path $stage | Out-Null

foreach ($name in @("imee.exe", "imee-tray.exe", "imee-ui-host.exe", "imee-voice-worker.exe", "imee-ai-host.exe", "imee-cli.exe", "imee-engine.exe", "imee_tsf.dll")) {
    Copy-Item -LiteralPath (Join-Path $target $name) -Destination $stage -Force
}
$tsfVersion = $version.Replace('.', '_')
$x86TsfName = "imee_tsf_${tsfVersion}_x86.dll"
Copy-Item -LiteralPath (Join-Path $root "target\i686-pc-windows-msvc\release\imee_tsf.dll") -Destination (Join-Path $stage $x86TsfName) -Force
$runtimeData = Join-Path $root "runtime\rime-data"
$prepare = Join-Path $PSScriptRoot "prepare-rime.ps1"
$prepared = & $prepare -DataDir $runtimeData
$runtimeDir = [string](@($prepared) | Select-Object -Last 1)
$runtimeDir = $runtimeDir.Trim()
if (-not $runtimeDir) { throw "prepare-rime.ps1 did not return a runtime directory" }
Copy-Item -LiteralPath (Join-Path $runtimeDir "rime.dll") -Destination (Join-Path $stage "rime.dll") -Force
Copy-Item -LiteralPath $runtimeData -Destination (Join-Path $stage "data") -Recurse -Force
foreach ($name in @("install.ps1", "install.cmd", "uninstall.ps1", "uninstall.cmd")) {
    Copy-Item -LiteralPath (Join-Path $root "packaging\$name") -Destination $stage -Force
}
foreach ($name in @("README.md", "LICENSE", "THIRD_PARTY_NOTICES.md")) {
    Copy-Item -LiteralPath (Join-Path $root $name) -Destination $stage -Force
}
if (Test-Path -LiteralPath (Join-Path $root "runtime\WEASEL-LICENSE.txt")) {
    Copy-Item -LiteralPath (Join-Path $root "runtime\WEASEL-LICENSE.txt") -Destination (Join-Path $stage "WEASEL-LICENSE.txt") -Force
}

$commit = (git rev-parse --short HEAD).Trim()
$marker = @(
    "Imee Rune Preview $PreviewVersion"
    "Workspace version: $version"
    "Channel: Rune UI preview (feat/rune-ui)"
    "Commit: $commit"
    "UI runtime: anomalyco/rune @ 080b6271e3f0d3e15b2d7c0a718265217a6a8084"
    "Settings binary: imee.exe (Rune)"
    "AI host binary: imee-ai-host.exe (Rune)"
    ""
    "This preview replaces the egui settings window and AI panel with Rune."
    "The Rime engine, TSF bridge, tray, voice worker and candidate windows are unchanged."
    "Installing over an existing Imee upgrades that installation in place."
    "Use the stable installer to roll back. Do not run preview and installed copies side by side."
)
$marker | Set-Content -LiteralPath (Join-Path $stage "RUNE-PREVIEW.txt") -Encoding utf8

if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
if (Test-Path -LiteralPath $setup) { Remove-Item -LiteralPath $setup -Force }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip -CompressionLevel Optimal
if (-not (Test-Path -LiteralPath $zip)) { throw "portable archive was not created" }

# Keep the production installer untouched; compile a preview copy with a clear
# channel badge and the portable zip embedded under the same resource name.
$buildScratch = Join-Path $root "target\rune-preview-build"
New-Item -ItemType Directory -Force -Path $buildScratch | Out-Null
$setupSource = Join-Path $buildScratch "ImeeSetup.RunePreview.cs"
$source = [IO.File]::ReadAllText((Join-Path $root "packaging\ImeeSetup.cs"))
$badge = "RUNE PREVIEW  " + [char]0x00B7 + "  v$version"
$source = [regex]::Replace($source, 'WINDOWS x64  [^"]*v0\.14\.2', $badge, 1)
if ($source -notmatch 'RUNE PREVIEW') { throw "Could not apply the preview badge" }
[IO.File]::WriteAllText($setupSource, $source, (New-Object Text.UTF8Encoding($false)))

$csc = Join-Path $env:SystemRoot "Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path -LiteralPath $csc)) { throw "The Windows x64 .NET Framework C# compiler was not found at $csc" }
$setupArgs = @(
    "/nologo", "/target:winexe", "/platform:x64", "/optimize+", "/codepage:65001",
    "/win32manifest:$root\packaging\setup.manifest",
    "/resource:$zip,ImeePayload.zip",
    "/reference:System.dll", "/reference:System.Core.dll",
    "/reference:System.Windows.Forms.dll", "/reference:System.Drawing.dll",
    "/reference:System.IO.Compression.dll", "/reference:System.IO.Compression.FileSystem.dll",
    "/out:$setup", $setupSource
)
Write-Host "Compiling Rune preview installer ..."
& $csc @setupArgs
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $setup)) { throw "preview installer compilation failed" }

foreach ($artifact in @($zip, $setup)) {
    $hash = (Get-FileHash -LiteralPath $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $([IO.Path]::GetFileName($artifact))" | Set-Content -LiteralPath "$artifact.sha256" -Encoding ascii
    Write-Host ("Built {0} ({1:N1} MiB)" -f $artifact, ((Get-Item -LiteralPath $artifact).Length / 1MB))
    Write-Host "SHA256 $hash"
}
