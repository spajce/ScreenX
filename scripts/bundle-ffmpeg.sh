#!/usr/bin/env bash
# Stages the LGPL FFmpeg build into the app bundle. Run by `tauri build`
# (beforeBuildCommand); skipped with a warning when no build is present, so
# development builds still work with SCREENX_FFMPEG or the cache path.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ -n "${FFMPEG_PREFIX:-}" ]]; then
  SOURCE="$FFMPEG_PREFIX"
elif [[ "$(uname -s)" == "Darwin" ]]; then
  SOURCE="$HOME/Library/Caches/app.screenx.desktop/tools/ffmpeg"
else
  SOURCE="${XDG_CACHE_HOME:-$HOME/.cache}/app.screenx.desktop/tools/ffmpeg"
fi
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
# The app cache can point back at the staged sidecar (for example after a
# developer runs the bundle script once and the cache is symlinked to it).
# install(1) fails with "same file" in that case, so compare the resolved
# paths and leave the already-correct binary in place.
source_bin="$(cd "$(dirname "$SOURCE/bin/ffmpeg")" && pwd -P)/$(basename "$SOURCE/bin/ffmpeg")"
if [[ -e "$DEST/ffmpeg" && "$source_bin" -ef "$DEST/ffmpeg" ]]; then
  echo "bundle-ffmpeg: sidecar already staged at $DEST/ffmpeg"
else
  install -m 755 "$SOURCE/bin/ffmpeg" "$DEST/ffmpeg"
fi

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
