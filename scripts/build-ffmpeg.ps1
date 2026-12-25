#!/usr/bin/env pwsh
# Build the LGPL FFmpeg the MP4 recorder uses on Windows.
#
# The app never links FFmpeg; it pipes raw frames into the executable. The build
# therefore only needs the CLI, the rawvideo demuxer, the DirectShow capture
# input, and the Media Foundation encoder. GPL components (libx264 et al) stay
# disabled so the sidecar can ship under LGPL 2.1.
#
# Usage: pwsh scripts/build-ffmpeg.ps1 [-Prefix <dir>] [-Msys2 <dir>] [-Version 7.1.1] [-SkipToolchain]
# Default prefix: %LOCALAPPDATA%\app.screenx.desktop\tools\ffmpeg
# Default MSYS2:  %LOCALAPPDATA%\screenx-toolchain\msys64 (CI: C:\msys64)

[CmdletBinding()]
param(
    [string]$Prefix = (Join-Path $env:LOCALAPPDATA "app.screenx.desktop\tools\ffmpeg"),
    [string]$Msys2 = (Join-Path $env:LOCALAPPDATA "screenx-toolchain\msys64"),
    [string]$Version = "7.1.1",
    [switch]$SkipToolchain
)

$ErrorActionPreference = "Stop"

function ConvertTo-PosixPath {
    param([Parameter(Mandatory = $true)][string]$Path)
    $normalized = $Path -replace "\\", "/"
    if ($normalized -match '^([A-Za-z]):(.*)$') {
        return "/" + $Matches[1].ToLowerInvariant() + $Matches[2]
    }
    return $normalized
}

$bash = Join-Path $Msys2 "usr\bin\bash.exe"
if (-not (Test-Path $bash)) {
    throw "MSYS2 not found at $Msys2. Download msys2-base-x86_64-latest.tar.xz from https://github.com/msys2/msys2-installer/releases, extract it there, or pass -Msys2 C:\msys64."
}

# The UCRT64 environment is the one that carries the mingw-w64 GCC, nasm, and make.
$env:MSYSTEM = "UCRT64"

function Invoke-Bash {
    param([Parameter(Mandatory = $true)][string]$Script)
    & $bash -lc $Script
    if ($LASTEXITCODE -ne 0) {
        throw "MSYS2 command failed with exit code $LASTEXITCODE"
    }
}

if (-not $SkipToolchain) {
    Write-Host "==> ensuring the UCRT64 toolchain"
    Invoke-Bash "pacman -S --noconfirm --needed mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-nasm make diffutils > /dev/null"
}

$srcRoot = Join-Path $env:TEMP "screenx-ffmpeg-src"
$tarball = Join-Path $env:TEMP "ffmpeg-$Version.tar.xz"
$source = Join-Path $srcRoot "ffmpeg-$Version"
$srcRootPosix = ConvertTo-PosixPath $srcRoot
$tarballPosix = ConvertTo-PosixPath $tarball
New-Item -ItemType Directory -Force -Path $srcRoot | Out-Null

if (-not (Test-Path $source)) {
    if (-not (Test-Path $tarball)) {
        Write-Host "==> downloading FFmpeg $Version"
        & curl.exe -fsSL --retry 3 -o $tarball "https://ffmpeg.org/releases/ffmpeg-$Version.tar.xz"
        if ($LASTEXITCODE -ne 0) { throw "could not download FFmpeg $Version" }
    }
    Write-Host "==> extracting FFmpeg $Version"
    # Windows' built-in bsdtar can stall for tens of minutes on the .tar.xz; MSYS2's GNU tar is fast.
    Invoke-Bash "tar -xJf '$tarballPosix' -C '$srcRootPosix'"
}

$sourcePosix = ConvertTo-PosixPath $source
$prefixPosix = ConvertTo-PosixPath $Prefix
$cores = [Environment]::ProcessorCount

Write-Host "==> configuring (LGPL, Media Foundation, DirectShow)"
$configureFlags = @(
    "--prefix='$prefixPosix'",
    "--target-os=mingw32",
    "--arch=x86_64",
    "--disable-gpl",
    "--disable-nonfree",
    "--disable-doc",
    "--disable-debug",
    "--disable-network",
    "--enable-avdevice",
    "--enable-mediafoundation",
    "--disable-postproc",
    "--disable-ffplay",
    # The sidecar ships as a single executable; mingw would otherwise leave
    # libiconv-2.dll and friends next to it and the bundle would not start.
    "--extra-ldflags=-static"
) -join " "
Invoke-Bash "cd '$sourcePosix' && ./configure $configureFlags > /tmp/screenx-ffmpeg-configure.log 2>&1 || { tail -20 /tmp/screenx-ffmpeg-configure.log; exit 1; }"

Write-Host "==> building with $cores jobs"
Invoke-Bash "cd '$sourcePosix' && make -j$cores > /tmp/screenx-ffmpeg-make.log 2>&1 || { tail -30 /tmp/screenx-ffmpeg-make.log; exit 1; }"

Write-Host "==> installing"
Invoke-Bash "cd '$sourcePosix' && make install > /tmp/screenx-ffmpeg-install.log 2>&1 || { tail -20 /tmp/screenx-ffmpeg-install.log; exit 1; }"

$ffmpeg = Join-Path $Prefix "bin\ffmpeg.exe"
if (-not (Test-Path $ffmpeg)) {
    throw "install finished without producing $ffmpeg"
}

Write-Host "==> verifying"
& $ffmpeg -hide_banner -version | Select-Object -First 1
$encoders = (& $ffmpeg -hide_banner -encoders 2>&1) -join "`n"
if ($encoders -notmatch "h264_mf|h264_nvenc|h264_vaapi") {
    throw "the build has no hardware H.264 encoder; h264_mf needs --enable-mediafoundation"
}
$devices = (& $ffmpeg -hide_banner -devices 2>&1) -join "`n"
if ($devices -notmatch "dshow") {
    throw "the build has no DirectShow input; the camera bubble needs it"
}

Write-Host ""
Write-Host "FFmpeg installed at $ffmpeg"
Write-Host "Point ScreenX at it with: `$env:SCREENX_FFMPEG='$ffmpeg'"
