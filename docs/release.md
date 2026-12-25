# Release notes

Canonical procedures live in the `screenx-release` skill. This page is the short operator view.

## Versioning

`MAJOR.MINOR.PATCH`. Before 1.0 (0.x), minor bumps may break settings or document
formats; a migration is required for history and settings rather than a silent reset.

Update all of: `package.json`, `src-tauri/Cargo.toml` (`workspace.package.version`),
`src-tauri/tauri.conf.json` (`version`), and the changelog entry.

## Build

```bash
pnpm install --frozen-lockfile
pnpm lint && pnpm typecheck && pnpm test
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

pnpm tauri build                 # host OS bundle
pnpm tauri build --target universal-apple-darwin   # macOS universal
```

### Windows and Linux CI packages

`release.yml` is dispatched manually against an existing GitHub release. It checks out `source_ref`
(the release tag by default), checks that `v<version>` in `tauri.conf.json` and `package.json`
matches the release tag, builds the LGPL FFmpeg sidecar and native packages, verifies the packaged
sidecar and licenses, and writes SHA-256 files for every asset. With `publish` enabled, the Windows
and Linux assets are uploaded to that existing release:

```bash
gh workflow run release.yml --ref main \
  -f tag=v0.2.4-rc.1 -f source_ref=main -f publish=true
```

Pass `source_ref=main` when packaging fixes landed after the release tag was created; its version
must still match the tag. Add `-f linux_only=true` when Windows already succeeded and only the
Linux package needs a retry. Windows produces an NSIS `.exe` and an `.msi`, and Linux produces `.deb`,
`.rpm`, and `.AppImage` on Ubuntu 24.04 (glibc 2.39 baseline). These packages are currently
unsigned: Windows SmartScreen warns until a trusted Authenticode certificate is configured, and
the Linux packages need repository-level signing before distribution. macOS stays on the local
Developer ID signing and notarization path below; the CI workflow intentionally does not upload an
unsigned macOS build over the notarized one.

MSI requires a purely numeric ProductVersion, so for a prerelease the workflow writes a numeric
version below the final release into a temporary config override (`0.2.4-rc.1` becomes
`0.2.3.1`); the NSIS executable keeps the full `0.2.4-rc.1` app version. Prerelease suffixes must
end in a numeric identifier (`rc.1`); stable versions use their own version for the MSI.

## Artifacts per OS

| OS | Artifacts |
|---|---|
| macOS | `ScreenX.app`, `.dmg`, update tarball; universal (aarch64 + x86_64), min 13.0 |
| Windows | NSIS `.exe`, MSI; x86_64 |
| Linux | `.deb`, `.rpm`, AppImage; x86_64 |

FFmpeg ships as an LGPL sidecar (PLAN.md §11). macOS stages it into `Contents/Resources/ffmpeg/`
and Linux stages it into the same resource directory through `scripts/bundle-ffmpeg.sh` (wired
through `src-tauri/tauri.macos.conf.json` and `tauri.linux.conf.json`); Windows stages
`ffmpeg/ffmpeg.exe` beside the executable through `scripts/bundle-ffmpeg.ps1` (wired through
`tauri.windows.conf.json`). The scripts run from `beforeBuildCommand` and are skipped with a warning
when no build is present. Build the binary from source with `scripts/build-ffmpeg.sh <prefix>` on
macOS/Linux, or `pwsh scripts/build-ffmpeg.ps1 [-Prefix <dir>]` on Windows. The macOS configure uses
VideoToolbox, AudioToolbox, and the AVFoundation input. Linux needs `libva-dev`, `libdrm-dev`, and
`pkg-config`, configures `--enable-vaapi --enable-libdrm --enable-indev=v4l2`, and refuses to report
success unless `-encoders` lists `h264_vaapi` and `-devices` lists `v4l2`. The Windows script
bootstraps the UCRT64 toolchain through MSYS2 (pass `-Msys2 C:\msys64 -SkipToolchain` where MSYS2 is already
installed), configures `--target-os=mingw32 --disable-gpl --disable-nonfree --enable-avdevice
--enable-mediafoundation`, and links with `--extra-ldflags=-static` so the sidecar is one executable
without mingw DLLs beside it. The build verifies `-encoders` lists `h264_mf` and `-devices` lists
`dshow` before it reports success. Verify `ffmpeg`, `COPYING.LGPLv2.1`, and `NOTICE.txt` exist in the
bundle before shipping (the staged directory is gitignored, so a clean checkout must build or
download FFmpeg first). The app resolves the executable from `SCREENX_FFMPEG`, then the app-cache
tools path, then the bundle, and probes `ffmpeg -encoders` once to pick the platform encoder
(`h264_videotoolbox`, `h264_mf`, `h264_vaapi`/`h264_nvenc`) with `mpeg4` as the fallback; after a
toolchain change, run `ffprobe` on the first clip to confirm the picture is H.264 and not the
fallback. The build must include that encoder and the native `aac` encoder used to mux the
system-audio WAV; both are LGPL-compatible in our configuration (`--disable-gpl --disable-nonfree`).
On macOS, sign the sidecar with the same Developer ID and hardened runtime, and keep
`com.apple.security.device.audio-input` off (we capture system audio through ScreenCaptureKit, not the
microphone). The camera bubble also runs inside that child, so macOS attributes the camera TCC prompt
to FFmpeg, not to ScreenX; deny it and recordings continue without a bubble. Include `--enable-avdevice
--enable-indev=avfoundation` in the build or the camera option fails at runtime (on mingw `dshow` is
enabled by default, and `--enable-dshow` is not a configure option). On Windows, sign `ffmpeg.exe`
with the same Authenticode certificate so SmartScreen does not flag the sidecar; signing does not
change its license.

## Signing

- macOS: Developer ID Application, hardened runtime, notarize with `notarytool`, staple the
  ticket; verify `spctl --assess --type execute`.
- Windows: Azure Trusted Signing (or an EV certificate), timestamp every binary including the
  bundled `ffmpeg.exe`.
- Linux: sign packages/repo metadata; publish checksums.

Secrets live only in CI; never in the repository or the app.

### macOS signing and notarization

One-time setup on a machine that will sign:

```bash
# Developer ID Application certificate must be installed in the login keychain.
security find-identity -v -p codesigning

# Store notarization credentials in the keychain (app-specific password).
xcrun notarytool store-credentials screenx-notary \
  --apple-id "you@example.com" --team-id 6TYBPXL347 --password "<app-specific-password>"
```

Sign, notarize, and staple a build:

```bash
pnpm tauri build --bundles app
APPLE_SIGNING_IDENTITY="Developer ID Application: <Name> (6TYBPXL347)" \
NOTARY_PROFILE=screenx-notary \
./scripts/sign-and-notarize.sh
```

The script signs the bundled FFmpeg first, then the app with hardened runtime and a secure
timestamp, verifies the sealed bundle, builds and signs the DMG, notarizes both the zipped app and
the DMG, staples each ticket, and finishes with `spctl` and `stapler validate`. It aborts on the
first failure, so a nonzero exit means nothing was shipped.

Notarization is asynchronous; `notarytool submit --wait` can take minutes. A rejection is reported
with a submission id; fetch the reasons with `xcrun notarytool log <id> --keychain-profile screenx-notary`.

## Checklist

- [ ] QA matrix (`docs/qa.md`) passed on all three OSes
- [ ] Version bumped in all four files; changelog written
- [ ] `THIRD_PARTY.md` current; `deny.toml` check green; license files in the bundle
- [ ] Artifact size within budget (PLAN.md §7)
- [ ] Notarization/signing verified on a clean machine
- [ ] Update manifest published and a previous version was upgraded successfully
- [ ] Rollback path recorded (previous artifacts remain downloadable)

## Failure playbook

| Symptom | First check |
|---|---|
| Notarization rejected | `codesign --verify --deep --strict`; unsigned nested binary or missing entitlement |
| App crashes at launch on another Mac | Hardened-runtime JIT/WebView entitlement; min OS version |
| Hotkeys dead after upgrade | Shortcut conflict detection log; user re-grant after OS update |
| Updater fails signature check | Public key mismatch between manifest and build; never bypass |
