#!/usr/bin/env bash
# Build the LGPL FFmpeg used by the MP4 recorder.
#
# The app never links FFmpeg; it pipes raw frames into the executable. The build
# therefore only needs the CLI, the rawvideo demuxer, and platform hardware
# encoders. GPL components (libx264 et al) stay disabled.
#
# Usage: ./scripts/build-ffmpeg.sh [prefix]
# Default prefix: ~/Library/Caches/app.screenx.desktop/tools/ffmpeg (macOS),
#                 ~/.cache/app.screenx.desktop/tools/ffmpeg (Linux).

set -euo pipefail

VERSION="7.1.1"
TAG="n${VERSION}"
SRC_DIR="${TMPDIR:-/tmp}/screenx-ffmpeg-src"

if [[ $# -ge 1 ]]; then
  PREFIX="$1"
elif [[ "$(uname -s)" == "Darwin" ]]; then
  PREFIX="${HOME}/Library/Caches/app.screenx.desktop/tools/ffmpeg"
else
  PREFIX="${XDG_CACHE_HOME:-${HOME}/.cache}/app.screenx.desktop/tools/ffmpeg"
fi

mkdir -p "${SRC_DIR}"
cd "${SRC_DIR}"

if [[ ! -d "FFmpeg-${TAG}" ]]; then
  echo "==> downloading FFmpeg ${TAG}"
  url="https://codeload.github.com/FFmpeg/FFmpeg/tar.gz/refs/tags/${TAG}"
  if ! curl -fL --retry 3 --retry-delay 2 -o "ffmpeg-${TAG}.tar.gz" "${url}"; then
    curl -fL --retry 3 -o "ffmpeg-${TAG}.tar.gz" "https://ffmpeg.org/releases/ffmpeg-${VERSION}.tar.xz"
    tar xf "ffmpeg-${TAG}.tar.gz" 2>/dev/null || tar xJf "ffmpeg-${TAG}.tar.gz"
  else
    tar xzf "ffmpeg-${TAG}.tar.gz"
  fi
fi

cd "FFmpeg-${TAG}"

echo "==> configuring (LGPL, VideoToolbox)"
./configure \
  --prefix="${PREFIX}" \
  --disable-gpl \
  --disable-nonfree \
  --disable-doc \
  --disable-debug \
  --disable-network \
  --disable-avdevice \
  --disable-postproc \
  --disable-ffplay \
  --disable-autodetect \
  --enable-videotoolbox \
  --enable-audiotoolbox

echo "==> building"
make -j"$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
make install

echo "==> verifying encoders"
"${PREFIX}/bin/ffmpeg" -hide_banner -version | head -n 1
"${PREFIX}/bin/ffmpeg" -hide_banner -encoders 2>/dev/null | grep -E "h264_videotoolbox|h264_nvenc|h264_vaapi|h264_mf" || {
  echo "error: no hardware H.264 encoder found in this build" >&2
  exit 1
}

echo
echo "FFmpeg installed at ${PREFIX}/bin/ffmpeg"
echo "Point ScreenX at it with: export SCREENX_FFMPEG=${PREFIX}/bin/ffmpeg"
