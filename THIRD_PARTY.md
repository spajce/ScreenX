# Third-party notices

ScreenX is distributed under **MIT OR Apache-2.0**. This file records every third-party
component we ship or link against, with its license and the obligations we accept.

## Policy

1. A dependency may enter the build only if its license is on the allowlist in `deny.toml`:
   MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0 (unmodified),
   Apache-2.0 WITH LLVM-exception.
2. **Denied**: GPL-2.0, GPL-3.0, AGPL, SSPL, Commons-Clause, and any "source available" license.
3. **LGPL-2.1+ is permitted only for FFmpeg**, dynamically linked as a sidecar binary, never
   statically linked into our crates, with the notices and relink instructions in §4 below.
4. Fonts, icons, model weights, and sample media each need an entry — a repo-level license is
   not enough.
5. Adding a dependency requires: version, license, purpose, and the obligation it creates
   (attribution in-app? source offer? relink?). Update this file in the same PR.
6. `cargo deny check licenses` and `pnpm licenses list --json` run in CI against the allowlist.

## 1. Runtime (Rust)

Shipped in the current build (versions are pinned by `Cargo.lock`):

| Component                                | Version             | License                   | Obligation                                                                                                   |
| ---------------------------------------- | ------------------- | ------------------------- | ------------------------------------------------------------------------------------------------------------ |
| Tauri                                    | 2.13.0              | Apache-2.0 OR MIT         | attribution only                                                                                             |
| tauri-plugin-autostart                   | 2.7.0               | Apache-2.0 OR MIT         | attribution only; launch at login (auto-launch 0.6.1, MIT, on macOS)                                         |
| tauri-plugin-clipboard-manager           | 2.5.0               | Apache-2.0 OR MIT         | attribution only                                                                                             |
| tauri-plugin-dialog                      | 2.9.0               | Apache-2.0 OR MIT         | attribution only                                                                                             |
| tauri-plugin-fs (transitive via dialog)  | 2.8.0               | Apache-2.0 OR MIT         | attribution only                                                                                             |
| tauri-plugin-global-shortcut             | 2.4.1               | Apache-2.0 OR MIT         | attribution only                                                                                             |
| tauri-plugin-notification                | 2.8.1               | Apache-2.0 OR MIT         | attribution only                                                                                             |
| tauri-plugin-opener                      | 2.7.3               | Apache-2.0 OR MIT         | attribution only                                                                                             |
| tauri-plugin-single-instance             | 2.5.5               | Apache-2.0 OR MIT         | attribution only                                                                                             |
| xcap                                     | 0.9.11              | Apache-2.0                | attribution only                                                                                             |
| image                                    | 0.25.10             | MIT OR Apache-2.0         | attribution only                                                                                             |
| pinray                                   | 0.2.9               | MIT                       | attribution only; system audio through ScreenCaptureKit (macOS)                                              |
| FFmpeg                                   | 7.1.1 (LGPL build)  | LGPL-2.1-or-later         | sidecar executable only; H.264/HEVC encode and AAC remux; not distributed in the repo; build script + notice |
| gif                                      | 0.14.2              | MIT OR Apache-2.0         | attribution only                                                                                             |
| rxing                                    | 0.9.4               | Apache-2.0                | attribution only; QR encode/decode                                                                           |
| ocrs                                     | 0.14.0              | Apache-2.0                | attribution only; OCR inference via RTen                                                                     |
| rten                                     | 0.28.0              | Apache-2.0 OR MIT         | attribution only; ONNX inference runtime                                                                     |
| rten-tensor                              | 0.28.0              | Apache-2.0 OR MIT         | attribution only; tensor type shared with the rten engine                                                    |
| ureq / sha2                              | 2.12.1 / 0.10.9     | Apache-2.0 OR MIT         | attribution only; model download + digest verification                                                       |
| objc2 (macOS)                            | 0.6.5               | MIT                       | attribution only; Vision/Core Video interop and tray menu visibility                                         |
| objc2-foundation / objc2-core-graphics   | 0.3.2               | MIT                       | attribution only; tray menu notifications                                                                    |
| block2 (macOS)                           | 0.6.2               | MIT                       | attribution only; tray menu visibility observer                                                              |
| objc2-app-kit (macOS)                    | 0.3.2               | MIT                       | attribution only; native window level and tray menu item visibility                                          |
| objc2-core-video / objc2-vision (macOS)  | 0.3.2               | Zlib OR Apache-2.0 OR MIT | attribution only; on-device subject mask                                                                     |
| rusqlite (bundled SQLite 3.x)            | 0.43.0              | MIT                       | SQLite public-domain notice in About                                                                         |
| serde / serde_json                       | 1.x                 | Apache-2.0 OR MIT         | attribution only                                                                                             |
| chrono                                   | 0.4.45              | Apache-2.0 OR MIT         | attribution only                                                                                             |
| thiserror / tracing / tracing-subscriber | 2.x / 0.1.x / 0.3.x | Apache-2.0 OR MIT         | attribution only                                                                                             |
| @playwright/test (dev)                   | 1.65.2              | Apache-2.0                | not shipped                                                                                                  |

Planned (not yet linked; add the row when the dependency lands):
ez-ffmpeg 0.20.0 (Apache-2.0), imageproc 0.27.0, fast_image_resize 6.2.0, photon-rs 0.3.3
(Apache-2.0), outline-core 0.3.0 (MIT), tesseract 0.15.2 (MIT), arboard 3.7.0, enigo 0.6.1.

## 2. Runtime (JavaScript)

| Component                                              | License           | Obligation                   |
| ------------------------------------------------------ | ----------------- | ---------------------------- |
| React, React DOM                                       | MIT               | attribution only             |
| Vite, TypeScript, Vitest, Playwright                   | MIT / Apache-2.0  | attribution only             |
| Tailwind CSS                                           | MIT               | attribution only             |
| Konva 10.13.0, react-konva 19.3.2                      | MIT               | attribution only             |
| @tauri-apps/plugin-dialog 2.9.0                        | MIT OR Apache-2.0 | file picker for image insert |
| Radix UI primitives                                    | MIT               | attribution only (planned)   |
| lucide-react                                           | ISC               | keep copyright notice        |
| clsx                                                   | MIT               | attribution only             |
| @tanstack/react-virtual                                | MIT               | attribution only (planned)   |
| @fontsource/inter, @fontsource-variable/jetbrains-mono | OFL-1.1           | ship `OFL.txt`               |

## 3. Fonts and assets

| Asset                                             | License                           | Notes                                                                                                               |
| ------------------------------------------------- | --------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| Inter (unmodified WOFF2)                          | OFL-1.1                           | ship `OFL.txt`; do not subset or rename — the reserved font name forbids modified distributions under the same name |
| JetBrains Mono (unmodified WOFF2)                 | OFL-1.1                           | ship `OFL.txt`; same reserved-name rule                                                                             |
| Tray action glyphs (`src-tauri/icons/tray/*.png`) | ISC; Feather-derived portions MIT | rasterized from `lucide-react` icon geometry; notice and license shipped in `src-tauri/icons/tray/LICENSE.txt`      |
| App icon and illustrations                        | original, © ScreenX contributors  | MIT OR Apache-2.0                                                                                                   |

## 4. FFmpeg (LGPL sidecar)

- Built by us from the FFmpeg n7.1.1 source tar: `./configure --prefix=... --disable-gpl
--disable-nonfree --disable-doc --disable-debug --disable-network --enable-avdevice
--enable-indev=avfoundation --disable-postproc --disable-ffplay --enable-videotoolbox
--enable-audiotoolbox`, then `make && make install`. Framework autodetection must stay on
  (no `--disable-autodetect`) or `avfoundation` silently disappears. `scripts/build-ffmpeg.sh`
  reproduces the build into the app cache (`tools/ffmpeg/bin/ffmpeg`). The camera bubble runs inside
  this child process; it is not linked into the app.
- Linux uses the same LGPL flags plus `--enable-vaapi --enable-libdrm --enable-indev=v4l2` through
  `scripts/build-ffmpeg.sh`, which verifies `h264_vaapi` and the V4L2 input. It requires the libva
  and libdrm development headers (`libva-dev`, `libdrm-dev`, `pkg-config`). The resulting sidecar
  links the system libva and libdrm shared libraries dynamically; the `.deb` (`libva2`, `libdrm2`)
  and `.rpm` (`libva`, `libdrm`) declare those runtime package dependencies, and the AppImage
  bundles its discovered libraries. Windows uses `scripts/build-ffmpeg.ps1`, configured
  with `--disable-gpl --disable-nonfree --enable-avdevice --enable-mediafoundation` and static
  mingw linking, and verifies `h264_mf` and DirectShow.
- At runtime, `screenx-record` invokes the executable through a pipe and never links its libraries.
  Resolution order: `SCREENX_FFMPEG`, the app cache build, then the bundle resource directory
  (`Contents/Resources/ffmpeg/ffmpeg` on macOS, `ffmpeg/ffmpeg.exe` beside `ScreenX.exe` on Windows).
- `scripts/bundle-ffmpeg.sh` (run by `tauri build`) stages the executable plus
  `COPYING.LGPLv2.1` and `NOTICE.txt` into the macOS `Contents/Resources/ffmpeg/` and the Linux
  resource directory; the LGPL text is also tracked at `vendor/ffmpeg/COPYING.LGPLv2.1` so the
  bundle always carries a notice.
- Windows does the same through `scripts/bundle-ffmpeg.ps1`, run from `beforeBuildCommand` in
  `src-tauri/tauri.windows.conf.json`. It copies `ffmpeg.exe` from `FFMPEG_PREFIX` or
  `%LOCALAPPDATA%\app.screenx.desktop\tools\ffmpeg\bin`; the same config maps `resources/ffmpeg`
  to `ffmpeg/` inside the installed app. The build must be x64 and LGPL (no `--enable-gpl`,
  no `libx264`); `h264_mf` ships with FFmpeg itself.
- Source offer and relink instructions: the NOTICE names the exact release tag and build flags;
  `scripts/build-ffmpeg.sh` reproduces the binary from source.
- H.264 encoding uses platform hardware encoders (`h264_videotoolbox`, `h264_mf`, `h264_vaapi`,
  `h264_nvenc`) or `mpeg4` fallback — never GPL `libx264`. The encoder is probed from
  `ffmpeg -encoders` at first recording, so a build missing one codec still records.

## 5. Models and data

| Model                                                     | Source license                  | Distribution decision                                      |
| --------------------------------------------------------- | ------------------------------- | ---------------------------------------------------------- |
| U²-Net-p subject matte (`u2netp.onnx`, 4.6 MB, non-macOS) | Apache-2.0 (U²-Net, Xuebin Qin) | download on first use with a pinned SHA-256, never bundled |
| tesseract `tessdata_best` `eng` (and optional languages)  | Apache-2.0 (verify per file)    | bundled subset, license file included                      |
| ocrs models                                               | verify at adoption              | bundled or downloaded per size                             |

## 6. Attribution surface

In-app **About → Licenses** renders the generated list (`licenses/generated.json`) with package
name, version, license, and copyright text. A build fails if the file is stale relative to the
lockfiles.

> Rows marked _planned_ are design targets, not linked code. Verify the license again when the
> dependency is actually added (PLAN.md §9), and update this file in the same commit.
