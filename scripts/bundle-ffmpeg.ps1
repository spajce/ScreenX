# Stages an LGPL FFmpeg build into the Windows app bundle. Run by `tauri build`
# (beforeBuildCommand); skipped with a warning when no build is present, so
# development builds still work with SCREENX_FFMPEG or the cache path.
#
# The build must be x64, LGPL (no --enable-gpl, no libx264) and expose
# bin/ffmpeg.exe. Point FFMPEG_PREFIX at it, or drop it in the app cache:
#   %LOCALAPPDATA%\app.screenx.desktop\tools\ffmpeg
param(
    [string]$Prefix = $env:FFMPEG_PREFIX
)

$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$Source = if ($Prefix) { $Prefix } else { Join-Path $env:LOCALAPPDATA 'app.screenx.desktop\tools\ffmpeg' }
$Dest = Join-Path $Root 'src-tauri\resources\ffmpeg'
$Binary = Join-Path $Source 'bin\ffmpeg.exe'

New-Item -ItemType Directory -Force -Path $Dest | Out-Null

if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
    Write-Warning "bundle-ffmpeg: no ffmpeg.exe at $Binary; skipping sidecar"
    exit 0
}

Copy-Item -LiteralPath $Binary -Destination (Join-Path $Dest 'ffmpeg.exe') -Force

$license = $null
foreach ($candidate in @(
    (Join-Path $Source 'COPYING.LGPLv2.1'),
    (Join-Path $Root 'vendor\ffmpeg\COPYING.LGPLv2.1')
)) {
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        $license = $candidate
        break
    }
}
if ($license) {
    Copy-Item -LiteralPath $license -Destination (Join-Path $Dest 'COPYING.LGPLv2.1') -Force
}

$notice = @'
This bundle includes an FFmpeg binary built with --disable-gpl
(LGPL-2.1-or-later) to encode H.264 through the platform hardware encoder.
The corresponding source is available at https://ffmpeg.org/releases/
(tag n7.1.1) and the build flags are documented in docs/release.md.
'@
Set-Content -LiteralPath (Join-Path $Dest 'NOTICE.txt') -Value $notice

# The repository keeps this directory with a keep file so tauri-build can
# resolve the resource list before a build has been staged.
Remove-Item -LiteralPath (Join-Path $Dest '.gitkeep') -Force -ErrorAction SilentlyContinue

$size = [math]::Round((Get-Item -LiteralPath (Join-Path $Dest 'ffmpeg.exe')).Length / 1MB, 1)
Write-Host "bundle-ffmpeg: staged ${size}MB into $Dest"
