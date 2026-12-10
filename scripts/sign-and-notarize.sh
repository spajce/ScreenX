#!/usr/bin/env bash
# Signs a release build with the Developer ID identity, notarizes it, and
# staples the tickets so the app opens without Gatekeeper warnings.
#
# Prerequisites:
#   - Developer ID Application certificate in the login keychain
#   - notarytool credentials stored under NOTARY_PROFILE:
#       xcrun notarytool store-credentials screenx-notary \
#         --apple-id "you@example.com" --team-id 6TYBPXL347 --password "app-specific-password"
#
# Usage:
#   APPLE_SIGNING_IDENTITY="Developer ID Application: Name (TEAMID)" \
#   NOTARY_PROFILE=screenx-notary ./scripts/sign-and-notarize.sh [ScreenX.app]
#
# The script is idempotent: it re-signs bundles that were already ad-hoc signed.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="${1:-$ROOT/target/release/bundle/macos/ScreenX.app}"
IDENTITY="${APPLE_SIGNING_IDENTITY:-}"
PROFILE="${NOTARY_PROFILE:-screenx-notary}"
FFMPEG="$APP/Contents/Resources/ffmpeg/ffmpeg"
OUT="$ROOT/target/release/bundle/macos"
DMG="$OUT/$(basename "$APP" .app).dmg"
ZIP="$OUT/$(basename "$APP" .app).zip"

fail() {
  echo "error: $*" >&2
  exit 1
}

[[ -n "$IDENTITY" ]] || fail "APPLE_SIGNING_IDENTITY is not set"
[[ -d "$APP" ]] || fail "app bundle not found at $APP (run: pnpm tauri build --bundles app)"
[[ -f "$FFMPEG" ]] || fail "bundled FFmpeg missing at $FFMPEG (run scripts/bundle-ffmpeg.sh first)"

echo "==> Signing nested binaries"
codesign --force --options runtime --timestamp --sign "$IDENTITY" "$FFMPEG"

echo "==> Signing app bundle"
# Sign inner to outer; --force replaces the linker's ad-hoc signature.
codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP"

echo "==> Verifying signature"
codesign --verify --deep --strict --verbose=2 "$APP"
codesign -dv --verbose=4 "$APP" 2>&1 | grep -E "Identifier|Authority|TeamIdentifier|Signature" || true

echo "==> Building zip for notarization"
ditto -c -k --keepParent "$APP" "$ZIP"

echo "==> Submitting app for notarization (profile: $PROFILE)"
xcrun notarytool submit "$ZIP" --keychain-profile "$PROFILE" --wait

echo "==> Stapling app ticket"
xcrun stapler staple "$APP"

echo "==> Building DMG"
if [[ -e "$DMG" ]]; then rm -f "$DMG"; fi
hdiutil create -volname "ScreenX" -srcfolder "$APP" -ov -format UDZO "$DMG"

echo "==> Signing DMG"
codesign --force --timestamp --sign "$IDENTITY" "$DMG"

echo "==> Submitting DMG for notarization"
xcrun notarytool submit "$DMG" --keychain-profile "$PROFILE" --wait

echo "==> Stapling DMG ticket"
xcrun stapler staple "$DMG"

echo "==> Final Gatekeeper checks"
spctl -a -vvv -t exec "$APP"
spctl -a -t open --context context:primary-signature "$DMG"
xcrun stapler validate "$APP"
xcrun stapler validate "$DMG"

echo "done: $DMG"