#!/usr/bin/env bash
# Stages the LGPL FFmpeg build into the app bundle. Run by `tauri build`
# (beforeBuildCommand); skipped with a warning when no build is present, so
# development builds still work with SCREENX_FFMPEG or the cache path.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SOURCE="${FFMPEG_PREFIX:-$HOME/Library/Caches/app.screenx.desktop/tools/ffmpeg}"
DEST="$ROOT/src-tauri/resources/ffmpeg"

if [[ ! -x "$SOURCE/bin/ffmpeg" ]]; then
  echo "bundle-ffmpeg: no ffmpeg at $SOURCE/bin/ffmpeg; skipping sidecar" >&2
  mkdir -p "$DEST"
  exit 0
fi

mkdir -p "$DEST"
# The repository keeps this directory with a keep file so tauri-build can
# resolve the macOS resource list before a build has been staged.
rm -f "$DEST/.gitkeep"
install -m 755 "$SOURCE/bin/ffmpeg" "$DEST/ffmpeg"

license=""
for candidate in "$SOURCE/COPYING.LGPLv2.1" "$ROOT/vendor/ffmpeg/COPYING.LGPLv2.1"; do
  if [[ -f "$candidate" ]]; then
    license="$candidate"
    break
  fi
done
if [[ -n "$license" ]]; then
  install -m 644 "$license" "$DEST/COPYING.LGPLv2.1"
fi

cat > "$DEST/NOTICE.txt" <<'NOTICE'
This bundle includes an FFmpeg binary built with --disable-gpl
(LGPL-2.1-or-later) to encode H.264 through the platform hardware encoder.
The corresponding source is available at https://ffmpeg.org/releases/
(tag n7.1.1) and the build flags are documented in docs/release.md.
NOTICE

echo "bundle-ffmpeg: staged $(du -h "$DEST/ffmpeg" | cut -f1) into $DEST"
