---
name: screenx-release
description: Use when building, packaging, signing, notarizing, versioning, or shipping ScreenX — CI pipelines, FFmpeg sidecar bundling, update manifests, release checklists, artifact size budgets, or diagnosing notarization, TCC, and updater signature failures.
---

# Build and release

Three platforms, one artifact story: signed installer, sidecar FFmpeg, models fetched on demand,
signed update manifest.

## Versioning and channels

- Semver; prototype `0.1.x`, beta `0.9.x`, first stable `1.0.0`. Pre-release suffix `-beta.N`.
- Single source of truth: `src-tauri/tauri.conf.json` version + `package.json` version + tag
  `vX.Y.Z`; a CI job fails if they disagree.
- Channels: `stable` only for the prototype. Update manifest per channel at
  `https://releases.<domain>/<channel>/latest.json`.
- Changelog from conventional commits (`chore(release): vX.Y.Z`), human summary at the top.

## Artifacts

| Platform | Targets | Notes |
|---|---|---|
| macOS | `universal-apple-darwin` → `.dmg` + `.app.tar.gz` | notarized + stapled; min 13.0 |
| Windows | `x86_64-pc-windows-msvc` → NSIS `.exe` (and MSI if needed) | Authenticode; WebView2 bootstrapper |
| Linux | `x86_64-unknown-linux-gnu` → `.deb`, `.rpm`, `.AppImage` | glibc 2.39+; AppImage gets the updater |

Bundled: app + icons + `tessdata_best/eng` subset + `ffmpeg` sidecar (per target dir
`src-tauri/binaries/<target>/ffmpeg[.exe]`). Not bundled: segmentation weights (downloaded), other
language packs, crash symbols (uploaded separately).

Budgets: installer ≤ 35 MB (without FFmpeg ~25 MB, with FFmpeg ~45 MB — measure and report both);
first-run cold start ≤ 1.2 s.

## FFmpeg sidecar (LGPL)

```bash
./configure --disable-gpl --disable-nonfree --disable-libx264 --disable-doc \
            --enable-shared --prefix=/opt/ffmpeg-lgpl
```

- Ship the binary + its shared libs in `licenses/ffmpeg/`; the app invokes it with an explicit
  path (never the user's PATH).
- No `libx264`, no `--enable-gpl`, no nonfree. H.264 via platform encoders or `mpeg4` fallback.
- Include `COPYING.LGPLv2.1`, FFmpeg's notice, our build config, and relink instructions
  (`docs/ffmpeg.md`). This is a release blocker, not a nice-to-have.
- Verify with `ffmpeg -version` in the shipped artifact and a smoke encode in the release checklist.

## Signing

**macOS**

```bash
codesign --deep --force --options runtime --timestamp \
  --entitlements Entitlements.plist --sign "Developer ID Application: …" ScreenX.app
xcrun notarytool submit ScreenX.dmg --keychain-profile screenx --wait
xcrun stapler staple ScreenX.dmg
spctl -a -vvv -t install ScreenX.dmg
```

Entitlements for P0: none beyond hardened runtime defaults (screen capture is TCC, not an
entitlement). Add `com.apple.security.device.audio-input` only when mic capture ships (P1).

**Windows**: Authenticode sign the exe/installer (EV or Azure Trusted Signing); timestamp.
Sign the NSIS uninstaller too. Verify with `signtool verify /pa`.

**Updater**: `tauri signer sign` for the update artifact; the public key is embedded in
`tauri.conf.json`. A mismatch is the #1 update failure — test `n-1 → n` explicitly.

## CI matrix

| Job | Runner | Gates |
|---|---|---|
| lint/test (fast) | ubuntu-24.04 | fmt, clippy -D warnings, nextest, eslint, tsc, vitest |
| build (per OS) | macos-14, windows-2022, ubuntu-24.04 | tauri build, artifact size, `cargo deny`, license scan |
| e2e | ubuntu-24.04 | playwright + IPC mock |
| native smoke | macos-14, windows-2022 | launch, capture, clipboard, encode 3 s |
| release | on tag | sign, notarize, publish, update manifest |

Nightly: Wayland Tier-2 smoke under `weston`, `cargo bench` regression (> 20 % fails), soak.

## Release checklist

- [ ] Version bumped in `tauri.conf.json`, `package.json`, `Cargo.toml`; tag matches.
- [ ] `cargo deny check` clean; `pnpm licenses` against allowlist; `THIRD_PARTY.md` updated.
- [ ] No devtools, no dev-only flags, log level `info`, crash reporter local-only.
- [ ] Sidecar FFmpeg present, LGPL notices installed, `ffmpeg -version` verified in the artifact.
- [ ] Clean VM install on each OS; first-run permissions flow; capture → copy → paste.
- [ ] Editor export round-trip; redaction OCR test on a real screenshot.
- [ ] Record 30 s with audio; plays in QuickTime/Media Player/VLC; trim works.
- [ ] OCR, QR, background removal with a cold model cache (download path) and warm cache.
- [ ] Update from previous version: install, launch, capture works, no TCC re-prompt on macOS.
- [ ] Artifact size + first-run time within budget; no smart-screen quarantine surprises.
- [ ] Release notes; rollback plan (previous manifest) ready.

## Failure playbook

| Symptom | Likely cause | Fix |
|---|---|---|
| Notarization "invalid signature" | binary modified after signing (sidecar, model) | sign nested binaries first, then the app; never edit after `codesign` |
| Gatekeeper blocks on launch | not stapled / quarantine | `stapler staple`, verify on a clean VM |
| Screen Recording toggle missing after update | TCC keyed to bundle id, but unsigned dev builds differ | sign with a stable team id; re-grant after rebuild; document for devs |
| Update installs but app crashes | sidecar missing or wrong arch | bundle per-target sidecars; smoke test the installed app |
| `pnpm tauri build` missing WebView2 | runtime not installed | ship bootstrapper, document the dependency |
| Linux AppImage fails on older distro | glibc 2.39 baseline | state the baseline; consider `--universal` later |
| Hotkey works in dev, not in release | key owned by another app / focus differences | test the signed artifact, not the dev binary |

## Rollback

Keep the previous two artifacts + manifests. To roll back: re-publish the old `latest.json`,
publish a `-recover.N` build if the old artifact cannot be reinstalled cleanly, and post a note in
the release channel. Never yank an artifact without a replacement manifest.
