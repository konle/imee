# Fetch and verify the pinned official librime runtime for local builds.
# The binary is intentionally kept out of Git; see runtime/rime-runtime.json.
[CmdletBinding()]
param(
    [string]$Manifest = "",
    [string]$Version = "",
    [string]$Platform = "",
    [string]$CacheDir = "",
    [string]$DataDir = "",
    [string]$ArchivePath = "",
    [string]$Proxy = "",
    [switch]$Force
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Manifest) { $Manifest = Join-Path $root "runtime\rime-runtime.json" }
if (-not $DataDir) { $DataDir = Join-Path $root "runtime\rime-data" }

if (-not (Test-Path -LiteralPath $Manifest -PathType Leaf)) {
    throw "Rime runtime manifest not found: $Manifest"
}
if (-not (Test-Path -LiteralPath (Join-Path $DataDir "default.yaml") -PathType Leaf)) {
    throw "Shared Rime data directory is incomplete: $DataDir"
}
$manifestObj = Get-Content -LiteralPath $Manifest -Raw -Encoding UTF8 | ConvertFrom-Json
if (-not $Version) { $Version = [string]$manifestObj.selected_version }
$versionEntry = @($manifestObj.versions | Where-Object { [string]$_.version -eq $Version }) | Select-Object -First 1
if (-not $versionEntry) { throw "librime version '$Version' is not pinned in $Manifest" }

if (-not $Platform) {
    $onWindows = ($env:OS -eq "Windows_NT")
    if (-not $onWindows) {
        throw "This PowerShell preparer supports Windows only. On macOS run scripts/prepare-rime.sh."
    }
    if (-not [Environment]::Is64BitOperatingSystem) {
        throw "Only 64-bit Windows is supported by the pinned librime runtime."
    }
    $Platform = "windows-x64"
}
$platformEntry = @($versionEntry.platforms | Where-Object { [string]$_.id -eq $Platform }) | Select-Object -First 1
if (-not $platformEntry) {
    throw "Platform '$Platform' is not pinned for librime $Version"
}

if (-not $CacheDir) {
    $CacheDir = Join-Path $root (Join-Path "target\rime-runtime" (Join-Path $Version $Platform))
}
$CacheDir = [IO.Path]::GetFullPath($CacheDir)
$cacheParent = Split-Path -Parent $CacheDir
New-Item -ItemType Directory -Force -Path $cacheParent | Out-Null

$asset = [string]$platformEntry.asset
$url = [string]$platformEntry.url
$expectedSha = ([string]$platformEntry.sha256).ToLowerInvariant()
$archiveKind = [string]$platformEntry.archive
$libraryFrom = [string]$platformEntry.library_from
$libraryTo = [string]$platformEntry.library_to
$libraryDest = Join-Path $CacheDir $libraryTo
$dataDest = Join-Path $CacheDir "data"
$markerPath = Join-Path $CacheDir ".imee-rime-runtime"
$expectedMarker = @(
    "version=$Version"
    "platform=$Platform"
    "asset=$asset"
    "sha256=$expectedSha"
    "library_from=$libraryFrom"
    "library_to=$libraryTo"
) -join "`n"

$ready = $false
if (-not $Force -and (Test-Path -LiteralPath $markerPath -PathType Leaf) -and
    (Test-Path -LiteralPath $libraryDest) -and
    (Test-Path -LiteralPath (Join-Path $dataDest "default.yaml") -PathType Leaf)) {
    $actualMarker = (Get-Content -LiteralPath $markerPath -Raw -Encoding UTF8).Trim()
    if ($actualMarker -eq $expectedMarker) { $ready = $true }
}
if ($ready) {
    Write-Host "Using cached librime $Version ($Platform): $CacheDir"
    Write-Output $CacheDir
    return
}

function Get-Sha256Lower([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

if ($ArchivePath) {
    $archiveFile = [IO.Path]::GetFullPath($ArchivePath)
    if (-not (Test-Path -LiteralPath $archiveFile -PathType Leaf)) {
        throw "Archive not found: $archiveFile"
    }
} else {
    $downloads = Join-Path $root "target\rime-runtime\downloads"
    New-Item -ItemType Directory -Force -Path $downloads | Out-Null
    $archiveFile = Join-Path $downloads $asset
    $needDownload = $true
    if ((Test-Path -LiteralPath $archiveFile -PathType Leaf) -and
        ((Get-Sha256Lower $archiveFile) -eq $expectedSha)) {
        $needDownload = $false
        Write-Host "Using cached archive: $archiveFile"
    }
    if ($needDownload) {
        $partial = "$archiveFile.partial"
        if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial -Force }
        Write-Host "Downloading $asset ..."
        $params = @{
            Uri = $url
            OutFile = $partial
            ErrorAction = "Stop"
        }
        if ($PSVersionTable.PSVersion.Major -lt 6) { $params.UseBasicParsing = $true }
        if ($Proxy) { $params.Proxy = $Proxy }
        Invoke-WebRequest @params
        Move-Item -LiteralPath $partial -Destination $archiveFile -Force
    }
}

if ($platformEntry.PSObject.Properties.Name -contains "size" -and $platformEntry.size) {
    $expectedSize = [int64]$platformEntry.size
    $actualSize = (Get-Item -LiteralPath $archiveFile).Length
    if ($actualSize -ne $expectedSize) {
        throw "Archive size mismatch for ${asset}: expected $expectedSize bytes, got $actualSize."
    }
}
$actualSha = Get-Sha256Lower $archiveFile
if ($actualSha -ne $expectedSha) {
    throw "SHA-256 mismatch for ${asset}: expected $expectedSha, got $actualSha."
}
Write-Host "Verified $asset ($expectedSha)"

$extractRoot = Join-Path $cacheParent (".rime-extract-" + [guid]::NewGuid().ToString("N"))
$stage = Join-Path $cacheParent (".rime-stage-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $extractRoot | Out-Null
try {
    $tar = Join-Path $env:SystemRoot "System32\tar.exe"
    if (-not (Test-Path -LiteralPath $tar -PathType Leaf)) {
        $tarCmd = Get-Command tar.exe -ErrorAction SilentlyContinue
        if ($tarCmd) { $tar = $tarCmd.Source }
    }
    switch ($archiveKind) {
        "7z" {
            if ($tar -and (Test-Path -LiteralPath $tar -PathType Leaf)) {
                & $tar -xf $archiveFile -C $extractRoot
                if ($LASTEXITCODE -ne 0) { throw "tar failed to extract $asset (exit $LASTEXITCODE)" }
            } else {
                $sevenZip = Get-Command 7z.exe -ErrorAction SilentlyContinue
                if (-not $sevenZip) {
                    throw "Neither Windows tar.exe nor 7z.exe is available to extract $asset."
                }
                & $sevenZip.Source x "-y" "-o$extractRoot" $archiveFile | Out-Null
                if ($LASTEXITCODE -ne 0) { throw "7z failed to extract $asset (exit $LASTEXITCODE)" }
            }
        }
        "tar.bz2" {
            if (-not $tar -or -not (Test-Path -LiteralPath $tar -PathType Leaf)) {
                throw "tar.exe is required to extract $asset."
            }
            & $tar -xf $archiveFile -C $extractRoot
            if ($LASTEXITCODE -ne 0) { throw "tar failed to extract $asset (exit $LASTEXITCODE)" }
        }
        default { throw "Unsupported archive kind '$archiveKind' for $asset." }
    }

    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    $sourceLibrary = Join-Path $extractRoot $libraryFrom
    $destLibrary = Join-Path $stage $libraryTo
    if (-not (Test-Path -LiteralPath $sourceLibrary)) {
        throw "Expected librime payload '$libraryFrom' is missing from $asset."
    }
    if (Test-Path -LiteralPath $sourceLibrary -PathType Container) {
        New-Item -ItemType Directory -Force -Path $destLibrary | Out-Null
        Copy-Item -Path (Join-Path $sourceLibrary "*") -Destination $destLibrary -Recurse -Force
    } else {
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destLibrary) | Out-Null
        Copy-Item -LiteralPath $sourceLibrary -Destination $destLibrary -Force
    }
    $versionInfo = Join-Path $extractRoot "version-info.txt"
    if (Test-Path -LiteralPath $versionInfo -PathType Leaf) {
        Copy-Item -LiteralPath $versionInfo -Destination (Join-Path $stage "version-info.txt") -Force
    }
    $stageData = Join-Path $stage "data"
    New-Item -ItemType Directory -Force -Path $stageData | Out-Null
    Copy-Item -Path (Join-Path $DataDir "*") -Destination $stageData -Recurse -Force
    [IO.File]::WriteAllText((Join-Path $stage ".imee-rime-runtime"), $expectedMarker + "`n", (New-Object Text.UTF8Encoding($false)))

    if (Test-Path -LiteralPath $CacheDir) { Remove-Item -LiteralPath $CacheDir -Recurse -Force }
    Move-Item -LiteralPath $stage -Destination $CacheDir
    Write-Host "Prepared librime $Version ($Platform): $CacheDir"
    Write-Output $CacheDir
} finally {
    if (Test-Path -LiteralPath $extractRoot) { Remove-Item -LiteralPath $extractRoot -Recurse -Force }
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
}
