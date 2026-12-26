# ScreenX — Product & Engineering Plan

|                        |                                                                                  |
| ---------------------- | -------------------------------------------------------------------------------- |
| **Status**             | Draft for build kickoff                                                          |
| **Revision**           | r1 · 2026-12-10                                                                  |
| **Product**            | ScreenX — screenshot, screen recording, and annotation for macOS, Windows, Linux |
| **Repo**               | `unknown1/Repos/ScreenX` (empty at plan time)                                    |
| **License (our code)** | MIT OR Apache-2.0                                                                |
| **Release target**     | Milestone M5 (see §9)                                                            |
| **Primary risk**       | Wayland window placement + cross-platform capture reliability                    |

---

## 0. TL;DR

Build a **keyboard-first, local-first screen capture utility** on **Tauri v2 + React + Rust**:

- **Capture**: global hotkey → instant frozen-frame overlay → region / window / monitor / fullscreen / last-region → copy, save, annotate, pin, OCR, QR.
- **Annotate**: canvas editor with shapes, arrows, text, step numbers, blur/pixelate redaction, magnifier, crop. Copy is one keystroke; save is lossless.
- **Record**: region/monitor/window → MP4 (H.264, system audio) or GIF, with pause and trim.
- **Tools**: background removal, OCR, QR generate/scan, color picker, resize/convert/thumbnail.
- **Local-first**: no account, no telemetry by default, no network calls except model download, update checks, and user-configured uploads.

The capture fast path is the product. Everything else is a tool around it. Ship the fast path first (thin vertical slice), then the editor, then recording.

Deliberate tooling calls (details in §3.4): **pinray** for recording capture, **xcap** for stills, **RTen + U²-Net-p** for background removal off macOS with Vision's foreground mask on macOS (not keying, not outline-core), **rxing** for QR (not zxing-cpp), **tesseract** behind a native feature with **ocrs** as pure-Rust fallback, **ez-ffmpeg** for encoding with a sidecar FFmpeg build.

---

## 1. Product

### 1.1 One-liner

> Screenshot, annotate, record, and share — in under two seconds, on every desktop you use.

### 1.2 Who it is for

| Persona      | Job to be done                                       | What must be instant            |
| ------------ | ---------------------------------------------------- | ------------------------------- |
| Developer    | Capture an error, annotate it, paste into a PR/issue | Hotkey → clipboard              |
| Designer     | Capture a region, mark up, save PNG                  | Region → editor → save          |
| Support / QA | Capture a window, redact secrets, attach             | Redaction that actually redacts |
| Writer / PM  | Capture, OCR text, reuse copy                        | OCR copy                        |
| Everyone     | Short clip of a UI bug                               | Record region → stop → save     |

### 1.3 Principles

1. **The hotkey is the product.** Any measurable delay between hotkey and visible feedback is a bug.
2. **Never block on the network or on a dialog.** Every destructive-looking decision has a fast default and an undo.
3. **Do the common thing on release.** Copy-on-release, save-on-⌘S, Enter-to-commit.
4. **Keyboard-first, mouse-optional.** Every capture and editor action has a shortcut; the mouse is an accelerator.
5. **Local-first and quiet.** No accounts, no telemetry, no "sign in to annotate", no unrequested network I/O.
6. **Fidelity over cleverness.** WYSIWYG exports at source resolution, deterministic redaction, no silent downscaling.
7. **Parity, not novelty.** On all three platforms the same gesture yields the same result; platform chrome (permissions, packaging) is the only difference.

### 1.4 Non-goals (v0.1)

- Cloud accounts, team workspaces, link sharing service.
- Mobile, web app, browser extension.
- Full video NLE (keyframes, tracks, transitions). Trim + pause + format convert only.
- Plugin SDK / scripting API. (Design the action pipeline so this is addable later.)
- Scrolling capture, auto-capture, mouse highlighter, ruler, comparer, splitter, folder indexing, remote storage browser, clipboard manager — **deferred, not deleted** (§2, P2).
- Upload providers beyond "custom HTTP/S3-compatible" (P2).

### 1.5 Definition of "release complete"

- [ ] Installs and runs on macOS 13+, Windows 10 1903+, Ubuntu 24.04 (X11 + GNOME Wayland degraded mode).
- [ ] Region → copy → paste works in a browser, Slack, VS Code, Figma, and Terminal.
- [ ] Region → annotate → save produces a byte-stable PNG at source resolution with correct DPI metadata.
- [ ] Window capture of a normal app window and a browser window.
- [ ] Record 30 s of a region with system audio; output plays in QuickTime, Media Player, and VLC.
- [ ] GIF capture ≤ 10 s at 15 fps.
- [ ] OCR copies selectable text from a screenshot with ≤ 2 % character error on 12 pt UI text.
- [ ] Background removal produces a transparent PNG.
- [ ] History persists across launches, searchable, re-openable in editor.
- [ ] No crash in a 100-capture soak test; no leaked overlay windows or hotkey registrations.
- [ ] No GPL/AGPL code linked; `cargo deny` and `pnpm licenses` clean.

---

## 2. Scope

### 2.1 Priority ladder

**P0 — first-release scope (must ship):**

| Area          | P0 capabilities                                                                                                                                                                                                                                                                            |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Capture       | Global hotkeys; region (drag + resize + nudge); window (hover pick); monitor; fullscreen; last region; frozen-frame overlay per monitor; magnifier + dimension/color HUD; window-edge and monitor-edge snapping; multi-monitor correctness; cancel (Esc / right-click)                     |
| After capture | Copy image; copy file path; save (auto path + template); annotate; pin; OCR-copy; QR scan; open in editor; reveal in folder; toast with actions                                                                                                                                            |
| Editor        | Crop; rectangle; ellipse; line; arrow; pen; highlighter; text; step numbers; blur; pixelate; magnifier; image insert (sticker/logo); select/move/resize/rotate; z-order; align/snap guides; undo/redo (≥ 100 steps); zoom/pan; copy, save, export (PNG/JPEG/WebP); paste-image-in; discard |
| Pins          | Borderless always-on-top pinned images; move, scroll-zoom, opacity, copy, close                                                                                                                                                                                                            |
| History       | SQLite index; thumbnails; search (metadata + OCR text, FTS5); preview; re-copy; open in editor; delete; retention settings                                                                                                                                                                 |
| Recording     | Region/monitor/window → MP4 (H.264) with system audio; pause/resume; stop; preview + trim; save/copy; GIF mode                                                                                                                                                                             |
| Tools         | Background remover; OCR (region + window); QR generate + scan; color picker                                                                                                                                                                                                                |
| Image basics  | Resize, format convert, thumbnailer (right-click / toolbox)                                                                                                                                                                                                                                |
| Shell         | Tray; settings; hotkey config with conflict detection; permission onboarding; single instance; launch at login; light/dark theme; i18n-ready strings (en only shipped)                                                                                                                     |

**P1 — immediately after v0.1:**

- Non-destructive re-edit from history (sidecar `.screenx.json`).
- Upload: custom HTTP, S3-compatible (user-supplied keys), copy-URL after upload.
- After-capture action pipeline (chain tasks per capture type).
- Recording: mic mixing, click highlight, cursor smoothing, WebM, MP4→GIF.
- Scrolling capture (vertical + horizontal).
- Auto-capture on interval / on screen change.
- Editor: speech balloon, spotlight, clone stamp, cursor insert, emoji, effects (photon pipelines), layer panel.
- Wayland global shortcuts via `org.freedesktop.portal.GlobalShortcuts`; XDG screenshot portal path.
- Toolbox window: watermark, combiner, beautifier, comparer, splitter, hash checker, metadata viewer.

**P2 — later / maybe never:**

- Video trimmer/player/converter suite, GIF maker beyond recording, remote storage browser, folder indexer, network/monitor views, ruler, mouse highlighter, inspect window, clipboard manager, custom uploader marketplace.
- Cloud sync, web viewer, mobile companion, plugin SDK.

### 2.2 The cut line

If the schedule compresses, cut in this order: GIF mode → background remover → image basics → history search (keep history) → pins → recording. **Never cut**: capture correctness, copy path, redaction correctness, save fidelity.

---

## 3. Stack

### 3.1 UI shell decision

| Criterion (1–5)                                 | Tauri v2 | egui | iced | Slint | Flutter | Electron |
| ----------------------------------------------- | -------- | ---- | ---- | ----- | ------- | -------- |
| Startup to tray                                 | 4        | 5    | 5    | 5     | 3       | 2        |
| Installer/binary size                           | 4        | 5    | 5    | 5     | 3       | 1        |
| Native text/IME/a11y                            | 4        | 2    | 2    | 3     | 3       | 4        |
| Custom visuals (capture overlay, canvas editor) | 5        | 3    | 3    | 3     | 5       | 5        |
| Ecosystem for editors/canvas/design systems     | 5        | 2    | 2    | 2     | 4       | 5        |
| Headless/automation + Rust core reuse           | 5        | 5    | 5    | 4     | 2       | 4        |
| Team velocity (React/TS)                        | 5        | 2    | 2    | 3     | 3       | 5        |

**Decision: Tauri v2.** The decisive factor is the _overlay + canvas editor_: a screenshot tool lives or dies on pixel-perfect custom UI, per-monitor overlays, and a Konva-style editor. Tauri gives native webviews with small binaries and a Rust core that owns capture, encoding, and permissions. egui/iced would win on startup and binary size but cost months on text editing, IME, accessibility, and canvas ergonomics.

Costs we accept: per-OS WebView variance (test per platform, §8), IPC payload discipline (§4.7), and the OS WebView dependency (WKWebView / WebView2 / WebKitGTK — all present on supported OS versions).

### 3.2 Frontend

| Concern      | Choice                                                                                 | Why                                                                                                  |
| ------------ | -------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| Framework    | React 19 + TypeScript 5.9 (strict)                                                     | Largest ecosystem for editor/canvas UI; team velocity                                                |
| Build        | Vite 7                                                                                 | Fast HMR; Tauri's default                                                                            |
| Styling      | Tailwind CSS 4 + CSS design tokens                                                     | Token-driven theming (§5.14); no runtime CSS-in-JS cost                                              |
| Canvas       | Konva 10 + react-konva 19                                                              | Scene graph, hit detection, transforms, layer caching — the right primitive for an annotation editor |
| State        | zustand 5 (+ immer for doc mutations)                                                  | Tiny, no provider tree, works well with canvas refs                                                  |
| Primitives   | Radix UI (dialog, menu, tooltip, popover, tabs, switch, slider, select)                | Accessible by default; shadcn-style local components we own                                          |
| Icons        | lucide-react                                                                           | Consistent 1.5 px stroke set                                                                         |
| Virtual list | @tanstack/react-virtual                                                                | History grid with thousands of items                                                                 |
| Tests        | vitest 5 + Testing Library; Playwright 1.65 with an IPC mock                           | Unit + browser-level UI tests without a native shell                                                 |
| Fonts        | Bundle the projects' unmodified WOFF2 files: Inter (UI) + JetBrains Mono (numeric HUD) | Deterministic text rendering; no subsetting (OFL reserved names), ship `OFL.txt`                     |

Not chosen: Svelte (fine, smaller ecosystem for canvas/editor components), vanilla TS (too much UI plumbing), Electron (binary/memory cost).

### 3.3 Rust workspace crates

| Crate                                                                                 | Version     | License        | Purpose                                     | Risk                                       |
| ------------------------------------------------------------------------------------- | ----------- | -------------- | ------------------------------------------- | ------------------------------------------ |
| `tauri`                                                                               | 2.13.0      | Apache-2.0/MIT | Shell, windows, IPC, tray                   | MSRV 1.92                                  |
| `tauri-plugin-global-shortcut`                                                        | 2.4.1       | Apache-2.0/MIT | Hotkeys                                     | No Wayland portal support                  |
| `tauri-plugin-clipboard-manager`                                                      | 2.5.0       | Apache-2.0/MIT | Copy image/file/text                        | Linux clipboard quirks                     |
| `tauri-plugin-notification`                                                           | 2.8.1       | Apache-2.0/MIT | Background-complete notices                 | —                                          |
| `tauri-plugin-single-instance`                                                        | 2.5.5       | Apache-2.0/MIT | One instance, forward second launch         | —                                          |
| `tauri-plugin-store`                                                                  | 2.5.1       | Apache-2.0/MIT | Settings persistence (or our JSON)          | —                                          |
| `tauri-plugin-dialog`                                                                 | 2.9.0       | Apache-2.0/MIT | Save/open dialogs                           | —                                          |
| `tauri-plugin-opener`                                                                 | 2.7.3       | Apache-2.0/MIT | Reveal in folder, open URL                  | —                                          |
| `tauri-plugin-updater`                                                                | 2.14.1      | Apache-2.0/MIT | Updates                                     | Needs signing keys                         |
| `tauri-plugin-window-state`                                                           | 2.5.1       | Apache-2.0/MIT | Restore window geometry                     | —                                          |
| `xcap`                                                                                | 0.9.11      | Apache-2.0     | Still capture (monitors, windows)           | Weak Wayland                               |
| `pinray`                                                                              | 0.2.9       | MIT            | Video/audio frame capture                   | VFR, no mic, young project                 |
| `image`                                                                               | 0.25.10     | Apache-2.0/MIT | Decode/encode, buffers                      | Duplicate-version guard                    |
| `imageproc`                                                                           | 0.27.0      | MIT            | Geometry, filters, template matching (P1)   | —                                          |
| `fast_image_resize`                                                                   | 6.2.0       | MIT            | High-quality resize                         | —                                          |
| `photon-rs`                                                                           | 0.3.3       | Apache-2.0     | Photo effects (P1), utility filters         | Low activity; bridge via raw buffers       |
| `outline-core`                                                                        | 0.3.0       | MIT            | Background removal + matting (rejected)     | Pulls ort/ndarray; replaced by rten + u2netp |
| `tesseract`                                                                           | 0.15.2      | MIT            | OCR (native libtesseract)                   | Native dep per-OS; fail-closed             |
| `ocrs`                                                                                | 0.14.0      | Apache-2.0     | Pure-Rust OCR fallback                      | Lower accuracy on dense UI                 |
| `rten-tensor`                                                                         | 0.28.0      | Apache-2.0 OR MIT | Tensor type shared with the rten engine  | —                                          |
| `rxing`                                                                               | 0.9.4       | Apache-2.0     | QR read/write                               | —                                          |
| `zxing-cpp`                                                                           | 0.5.5       | Apache-2.0     | Optional higher-accuracy scanner (feature)  | C++ build; off by default                  |
| `ez-ffmpeg`                                                                           | 0.20.0      | Apache-2.0     | Encoding pipeline to FFmpeg                 | System FFmpeg 7.1–9.x; LGPL build required |
| `rusqlite`                                                                            | 0.43.0      | MIT            | History DB (+ bundled SQLite, FTS5)         | —                                          |
| `gif`                                                                                 | 0.14.2      | MIT/Apache-2.0 | GIF encode                                  | Palette quality                            |
| `arboard`                                                                             | 3.7.0       | Apache-2.0/MIT | Clipboard fallback (Linux image flush)      | —                                          |
| `enigo`                                                                               | 0.6.1       | MIT            | Scroll capture synthetic input (P1)         | Needs Accessibility on macOS               |
| `tiny-skia` + `cosmic-text`                                                           | 0.12 / 0.19 | BSD-3 / MIT    | Deterministic Rust renderer (stretch, §4.6) | Big lift; gated                            |
| `tokio`, `serde`, `serde_json`, `thiserror`, `tracing`, `parking_lot`, `uuid`, `time` | latest      | permissive     | Plumbing                                    | —                                          |

Version pinning: exact versions in `Cargo.toml`, `Cargo.lock` committed. Toolchain pinned in `rust-toolchain.toml` (1.92).

### 3.4 Tool-by-tool verdicts (the five prescribed libraries)

#### pinray 0.2.9 — **use for all video/GIF capture**

Verdict: **adopt.** It is the only maintained Rust crate that gives cross-platform _frame+audio streaming_ with a usable API, and it is exactly capture-only, which is what we want. We own the encoder anyway.

What we get: screen-capture backends per OS, `CaptureEvent::{Video, Audio, Gap, End}`, pre-capture `enumerate_sources()` with thumbnails for source picking, region/window/monitor targets, cursor modes, pause via `state()`, and a cheap `to_tight_bytes()` frame conversion.

Constraints we must design around (verified in its docs):

- **No encoder.** We feed frames to FFmpeg ourselves.
- **VFR.** `frame_rate` is a maximum; frames arrive with `stream_time_ns`. The encoder must pad/duplicate to CFR and tolerate `Gap`.
- **System-mix audio only.** Microphone capture is unimplemented (`Unsupported`). v0.1 ships system audio; mic is P1 via `cpal` + mixing.
- **Wayland ignores `crop_rect`.** Crop in our pipeline, never rely on the backend.
- **Linux build deps**: PipeWire dev headers + clang (documented in onboarding/CI).
- macOS needs ScreenCaptureKit permissions; Windows uses DXGI/WGC.

Mitigation: wrap pinray behind our own `Capturer` trait (`start/stop/pause`, `next_frame`, `next_audio`) so a bad pinray release can be swapped without touching the recorder. Track upstream issues for mic (`#34`) and Wayland crop (`#30`).

#### photon_rs 0.3.3 — **use narrowly, not as the imaging backbone**

Verdict: **adopt for effects only** (brightness/contrast/saturation, grayscale/threshold, duotone, small blurs), and only in P1 image tools. Not for resize quality, not for redaction, not for compositing.

Why not as the backbone: it is a convenience wrapper over `image` with a small maintainer surface (last release 2025-05) and it re-exports its own `Image`/`PhotonImage` types, which invites duplicate `image` crate versions. Our imaging backbone is `image` + `imageproc` + `fast_image_resize`, with a **raw RGBA buffer boundary** (`&[u8]` + width/height) between them and photon so version drift cannot leak types.

Redaction (blur/pixelate) never uses photon: it is implemented explicitly in `screenx-annotate` so the radius is defined in output pixels, is irreversible by construction, and is reproducible (§4.6).

#### Background removal — **recommend `outline-core`** (over `keying`)

Both are MIT and both wrap ONNX segmentation; the differences decide it:

|                      | outline-core 0.3.0              | keying 0.1.2                         |
| -------------------- | ------------------------------- | ------------------------------------ |
| Models               | U²-Net, BiRefNet, silueta       | isnet-general-use (+ variants)       |
| Smallest model       | ~43 MB (silueta)                | ~176 MB (isnet)                      |
| Mask post-processing | threshold, blur, matte          | closed-form matting, `alpha_matting` |
| Extra capability     | VTracer vectorize, WASM backend | —                                    |
| Activity             | active (2026)                   | latest release Sep 2026              |
| Model delivery       | `fetch-model` CLI → local cache | model passed in by path              |

**Decision: `outline-core` with the silueta model as default**, exposed as "Remove background" in the editor. Rationale: 43 MB download vs 176 MB (first-run UX), built-in mask controls (threshold + edge blur) which is what actually makes cutouts look acceptable, and one dependency that also gives us a future "copy as SVG" path.

**Superseded at M4 (2026-12-13):** outline-core 0.3 pulls `ort` (or a second rten 0.27) plus `imageproc`/`ndarray` for the same job the RTen engine already does for OCR. Background removal now runs U²-Net-p directly through `rten` (`screenx-vision::segment`, 4.6 MB weights, pinned SHA-256) off macOS, and Vision's foreground mask on macOS. The guardrails below are unchanged and live in `screenx-vision::models`.

Guardrails: vendor the model download behind our own `screenx-vision::models` manager (download once, verify SHA-256, store in appdata, expose progress/cancel, work fully offline after first fetch). Keep `keying` as an optional feature behind the same trait so we can A/B quality without changing the UI. Verify and record each model's license in `THIRD_PARTY.md` before shipping.

#### tesseract 0.15.2 — **adopt behind an OCR trait, with `ocrs` fallback**

Verdict: **adopt tesseract as the primary OCR engine**, because it is the only option with mature layout/PSM control and per-language packs, and it is Apache-2.0 end to end. But it needs a native library + tessdata on every OS, which is a real distribution cost.

Plan:

- `OcrEngine` trait with `tesseract` (default, bundled libtesseract + `eng` fast model in the installer) and `ocrs` (pure Rust, compiled in, no system deps) implementations.
- Auto-preprocessing before recognition (2× upscale, grayscale, contrast normalize, deskew optional) — this is where most accuracy is won.
- Region OCR UI: draw rect over any image → text panel → copy.
- Accuracy gate: 12 pt UI text, ≤ 2 % CER on our fixture set; if tesseract fails the gate on Linux/Windows builds, ship `ocrs` as default there and tesseract as opt-in.
- Never OCR silently on capture; only on explicit action (P0), or via configured after-capture action (P1).

#### zxing-cpp 0.5.5 — **do not adopt as default; use `rxing` 0.9.4**

Verdict: **rxing for QR decode/encode in P0**, `zxing-cpp` behind an optional feature for hard scans.

Why: `zxing-cpp` is the accuracy king but is a C++ wrapper requiring CMake + bindgen on every platform — a build-farm and support burden for a feature that is 95 % of the time a plain QR code. `rxing` is the pure-Rust port, Apache-2.0, actively maintained, has both reader and writer (QR _generation_ comes free for the "QR from clipboard" tool), and compiles everywhere with zero system deps. If field reports show missed scans (damaged/angled codes), enable the `zxing-cpp` feature on desktop builds and keep rxing as fallback.

#### ez-ffmpeg 0.20.0 — **adopt, but treat FFmpeg as a sidecar**

Verdict: **adopt ez-ffmpeg for the encode pipeline**, with two hard rules:

1. **Dev**: use the platform's FFmpeg (brew / vcpkg / apt) but pin to 7.x — the crate requires 7.1–9.x, and Ubuntu 24.04 ships 6.x, so Linux dev/CI uses a pinned static build.
2. **Release**: ship a **sidecar FFmpeg binary built `--disable-gpl --disable-nonfree`** (no libx264; use platform hardware encoders: `h264_videotoolbox`, `h264_mf`, `h264_vaapi`/`h264_nvenc`), always invoked as a separate process rather than linked into the app, with LGPL notices and relink instructions. Build it with `scripts/build-ffmpeg.sh` (macOS/Linux) or `scripts/build-ffmpeg.ps1` (Windows, mingw-w64 UCRT64 with Media Foundation and `--extra-ldflags=-static` so the sidecar is a single executable). Never `static` feature in shipped builds without a legal review.

Why ez-ffmpeg vs raw `ffmpeg-next`: it gives an opinionated, low-boilerplate pipeline API over the same FFmpeg libs, plus progress hooks we need for the recorder HUD. Its `static` feature is tempting for reproducibility but complicates LGPL compliance; keep it for internal CI experiments only.

Fallback plan if the FFmpeg dependency becomes untenable: `openh264` (BSD, patent-licensed binaries) + `mp4` muxing for MP4, and keep GIF in pure Rust. Documented as Plan B, not built now.

### 3.5 Toolchain pins

| Tool                | Version                                                                                                                                             | Notes                                       |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| Rust                | 1.92.x                                                                                                                                              | `rust-toolchain.toml`; Tauri MSRV           |
| Node                | 22 LTS (or 24)                                                                                                                                      | Repo currently has v26; pin LTS in `.nvmrc` |
| pnpm                | 10                                                                                                                                                  | `packageManager` field + corepack           |
| Tauri CLI           | 2.13.0                                                                                                                                              | `@tauri-apps/cli`                           |
| FFmpeg              | 7.1.x                                                                                                                                               | Sidecar for release, pinned static for dev  |
| Platform build deps | macOS: Xcode CLT; Windows: MSVC 2022 + WebView2; Linux: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libpipewire-0.3-dev`, `clang`, `libtesseract-dev` | Documented in `README` quickstart           |

Bootstrap order (machine currently lacks Rust/pnpm/Homebrew): rustup → pnpm via corepack → Homebrew (or direct installers) → FFmpeg 7 → Tauri prerequisites per OS.

---

## 4. Architecture

### 4.1 Layout

```
ScreenX/
├── .agents/skills -> ../.skills        # discovery symlink for agents
├── .skills/                            # source of truth for agent workflows
│   ├── screenx-app/SKILL.md
│   ├── screenx-capture/SKILL.md
│   ├── screenx-editor/SKILL.md
│   ├── screenx-ui/SKILL.md
│   ├── screenx-tauri/SKILL.md
│   ├── screenx-recording/SKILL.md
│   ├── screenx-tools/SKILL.md
│   └── screenx-release/SKILL.md
├── PLAN.md  README.md  AGENTS.md  THIRD_PARTY.md
├── package.json  pnpm-workspace.yaml  tsconfig.json  vite.config.ts
├── rust-toolchain.toml
├── crates/
│   ├── screenx-core/        # geometry, ids, settings model, paths, errors
│   ├── screenx-capture/     # xcap stills, overlay orchestration, monitor model
│   ├── screenx-annotate/    # annotation doc, effect pass, export compositor
│   ├── screenx-record/      # pinray session, CFR adapter, ffmpeg encode, gif
│   ├── screenx-vision/      # ocr, qr, bg-removal, color sampling, model cache
│   └── screenx-store/       # sqlite history, assets, drafts, retention
├── src-tauri/
│   ├── Cargo.toml  tauri.conf.json  capabilities/
│   ├── src/main.rs  lib.rs  commands/  windows/  tray.rs  hotkeys.rs  permissions.rs  state.rs
│   ├── icons/
│   └── resources/models/    # shipped model manifest; weights fetched at runtime
├── src/
│   ├── app/                 # bootstrap, providers, routes
│   ├── features/capture/    # overlay UI, selection model, loupe, HUD
│   ├── features/editor/     # canvas, tools, inspector, export
│   ├── features/history/
│   ├── features/recorder/
│   ├── features/pin/
│   ├── features/tools/      # ocr, qr, color picker, bg remover, basics
│   ├── features/settings/    # settings page, hotkey field
│   ├── features/onboarding/  # first-run card
│   ├── components/ui/       # owned primitives (button, dialog, toast, kbd…)
│   ├── lib/                 # ipc, bindings, geometry, hotkeys, format, theme
│   └── styles/              # tokens.css, base.css
├── tests/e2e/               # playwright + ipc mock
├── scripts/                 # link-skills.mjs, gen-icons, fetch-models, release
└── docs/                    # ADRs, QA checklists, platform notes
```

Rationale for the multi-crate split: the capture/annotate/record/vision logic is reusable by a future CLI or headless renderer; it also keeps Tauri out of the algorithms so they can be unit-tested without a webview.

### 4.2 Threading model

| Thread / context                     | Owns                                  | Rules                                                                |
| ------------------------------------ | ------------------------------------- | -------------------------------------------------------------------- |
| Tauri main thread                    | window creation/move/show, tray, menu | Never block; no image decode, no FFmpeg                              |
| WebView (per window)                 | UI only                               | Renders ≤ 1 image; no capture work                                   |
| `capture-pool` (rayon, N = monitors) | parallel monitor grabs                | Physical pixels; returns `RasterImage`                               |
| `record-ns` (dedicated)              | pinray video callback                 | Push frames to bounded channel; drop policy = backpressure/duplicate |
| `audio-ns`                           | pinray audio callback                 | Timestamped PCM into ring buffer                                     |
| `encode` (1 worker)                  | FFmpeg stdin + pacing                 | Owns CFR conversion; never touches UI                                |
| `vision-pool` (2 workers)            | OCR/QR/segmentation                   | Cancellable jobs                                                     |
| `store` (1 worker)                   | SQLite writes, thumbs, retention      | Serialized writes; WAL mode                                          |

Rule: **no `std::sync::Mutex` held across `.await`**, no FFmpeg calls on the main thread, no unbounded channels between capture and encode.

### 4.3 Still-capture sequence

```
hotkey
  │  (registered global shortcut)
  ▼
ScreenCaptureService::begin(mode)
  ├─ prewarm overlay windows already hidden (created at startup / monitor change)
  ├─ parallel grab: capture-pool × monitors → RasterImage (physical px)
  ├─ build MonitorModel (bounds, scale_factor, work_area, id)
  ▼
Overlay window per monitor (label overlay-<id>)
  ├─ loads snapshot via asset protocol (not base64)
  ├─ user drags selection (CSS px) → physical rect; snapping; loupe samples snapshot
  ├─ Enter/copy  →  commit(rect, mode)
  └─ Esc/right-click → cancel (hide overlays, release buffers)
  ▼
CommitPipeline (background)
  ├─ crop from the *already-captured* snapshot  (never re-capture)
  ├─ optional: cursor composite (if enabled and captured)
  ├─ write asset file (png) + hash + thumb
  ├─ history.insert(kind=image)
  ├─ action per settings: clipboard | save | editor | pin | ocr | qr
  └─ toast {thumb, dims, actions}
```

Timing budget: hotkey→painted ≤ 120 ms p95 (§7). Two non-negotiable rules: **the overlay shows a frozen frame** (never live video), and **commit crops the existing snapshot** (re-capture causes flicker, permission prompts, and races).

### 4.4 Recording sequence

```
RecordingService::start(SourcePicker selection)
  ├─ pinray CaptureSession::builder()
  │    .capture_source(...)      region/window/monitor
  │    .capture_cursor(...)
  │    .audio(AudioCapture::SystemMix)      // mic = P1
  │    .frame_rate(30).build().start()
  ├─ source picker closes; 2 px capture border + HUD (timer, pause, stop)
  │
  ├─ video callback → Frame{bytes:BGRA, stride, ts_ns, seq} → bounded(8) → encode
  ├─ audio callback → Pcm{bytes, ts_ns}                     → ring buffer
  ├─ Gap event     → encoder duplicates last frame to keep CFR
  │
  ▼ encode thread (ez-ffmpeg)
  ├─ stride-aware tight conversion → RGBA
  ├─ crop/scale/pad to even dimensions (h264 requirement)
  ├─ stdin rawvideo @ fps → libav encoder (hw accel preferred)
  ├─ audio: resample to AAC, offset by first video ts, drop/adjust drift > 40 ms
  └─ mux MP4 (faststart)
  ▼
stop → flush → preview window (player, trim in/out, save/copy/convert-to-gif)
```

Pause: keep the session alive, stop feeding encode, and record a pause interval so timestamps stay monotonic. GIF: bypass FFmpeg, sample at target fps, build palette (median-cut + optional dither) with `gif`, cap 10 s / 800 px by default.

### 4.5 Annotation document

```jsonc
{
  "version": 1,
  "source": { "assetId": "cap_01J...", "width": 3024, "height": 1964 },
  "crop": { "x": 0, "y": 0, "w": 3024, "h": 1964 },
  "bands": {
    "effects": [
      {
        "id": "e1",
        "type": "blur",
        "rect": { "x": 120, "y": 80, "w": 420, "h": 96 },
        "radius": 18,
      },
    ],
    "annotations": [
      {
        "id": "a1",
        "type": "arrow",
        "z": 10,
        "style": { "stroke": "#FF3B30", "width": 8, "opacity": 1 },
        "from": { "x": 560, "y": 128 },
        "to": { "x": 900, "y": 128 },
      },
      {
        "id": "a2",
        "type": "text",
        "z": 20,
        "at": { "x": 130, "y": 210 },
        "text": "Click here",
        "font": { "family": "Inter", "size": 36, "weight": 600 },
        "color": "#FFFFFF",
        "align": "left",
        "background": { "color": "#E5484D", "padding": 10 },
      },
    ],
  },
}
```

Invariants:

- Coordinates are **physical source pixels**, origin top-left, independent of zoom.
- Two fixed bands: `effects` always render below `annotations`. Effects are destructive-by-design (blur, pixelate); annotations are vectors.
- All colors `#RRGGBB` or `#RRGGBBAA`; widths/radii in source pixels (UI shows a 1×-equivalent hint at 100 %).
- Node ids are stable; `z` orders within band; ties resolve by array order.
- The doc is fully serializable and is the unit of undo (snapshot of doc + selection), not of pixels.
- No node may reference a file outside the app data dir.

### 4.6 Export pipeline (the "effect pass" rule)

The canvas is the _preview_; export is a deterministic composite:

```
1. base = decode(asset)                          (original, untransformed)
2. base = apply_effects(base, doc.effects)       (Rust: blur = separable Gaussian with
                                                  radius in source px; pixelate = block
                                                  average with integer block size)
3. annotations = canvas.toBlobPNG(transparent)   (vectors/text only, same source px)
4. out = composite(base, annotations)
5. out = crop(out, doc.crop)
6. encode(out, format, quality) + DPI/ICC metadata
7. write asset + history row + hash + thumb
```

Why: canvas filters (`ctx.filter`, CSS blur) differ between WKWebView, WebView2, and WebKitGTK (antibandwidth, color management, edge clamping), and a "blur redaction" whose strength varies by platform is a security bug. Effects therefore execute in Rust on the source pixels and are verified by golden tests. Preview approximates them (canvas filter) and is explicitly allowed to differ by a small epsilon; the export is the truth.

Consequences to honor: the canvas must know the export scale to draw annotations at the right size; text is rendered by the canvas (so font subsetting/embedding matters); a future deterministic Rust renderer (§stretch) would replace step 3 for CLI/CI parity.

**Stretch (gated, not P0):** `screenx-annotate` grows a `tiny-skia` + `cosmic-text` renderer used by tests and a `--headless` CLI, giving pixel-identical output across OSes. Only pursue if cross-platform golden drift becomes a support problem.

### 4.7 Windows and webviews

| Window       | Label                                 | Created                                                           | Notes                                                                                                            |
| ------------ | ------------------------------------- | ----------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| Overlay      | `overlay-<monitorId>`                 | prewarmed hidden at startup; recreated on monitor topology change | one per monitor; `always_on_top`, `skip_taskbar`, `decorations:false`, `focus:true`, `visible_on_all_workspaces` |
| Editor       | `editor`                              | lazily, kept alive                                                | 1280×800 default, resizable, hidden on close                                                                     |
| History      | `history`                             | lazily                                                            | 1200×760                                                                                                         |
| Pin          | `pin-<id>`                            | on pin                                                            | `always_on_top`, `decorations:false`, `resizable`, no shadow                                                     |
| Recorder HUD | `rec-hud`                             | on record start                                                   | small, click-through except its own controls                                                                     |
| Preview      | `rec-preview`                         | on stop                                                           | player + trim                                                                                                    |
| Settings     | `settings`                            | lazily                                                            | 900×680                                                                                                          |
| Toast        | in the main webview / OS notification | —                                                                 | never steals focus                                                                                               |
| Tray         | native `TrayIcon`                     | startup                                                           | left click = capture menu                                                                                        |

Rules: all windows created from Rust (never `WebviewWindowBuilder` in JS at startup); overlay windows are `focus:true` but restore focus to the previously active app after cancel/commit; pin windows never appear in the taskbar; editor/history/settings are single-instance (reuse labels).

### 4.8 IPC contract

- **Naming**: `<domain>_<verb>` — `capture_begin`, `editor_export`, `history_query`, `rec_start`, `tool_ocr`, `win_close`.
- **Errors**: every command returns `Result<T, AppError>`; `AppError { code: "CAPTURE_PERMISSION_DENIED", message: String, detail?: String, retriable: bool }`. UI maps codes to copy; never surfaces raw Rust strings.
- **DTOs**: serde `camelCase`, TS types in `src/lib/bindings.ts` generated by a script (`specta` optional) and reviewed in diffs; no `any` in app code.
- **Binary rule**: nothing binary > 8 MB crosses IPC inline. Images travel via the `asset:` protocol (`convertFileSrc`); export writes to a temp file and returns the path. Small PNGs (< 8 MB) may return as `tauri::ipc::Response` bytes for clipboard convenience.
- **Progress**: long jobs return a `jobId` immediately and emit `job://<id>` events (`{phase, current, total}`), with `job_cancel(id)`.
- **Events**: `capture://committed`, `record://state`, `monitors://changed`, `permissions://changed`, `theme://changed`.
- **Capabilities**: minimal allowlist per window (`main` gets fs/dialog/clipboard/notification/updater; `overlay-*` gets clipboard only; `pin-*` gets none). No `shell` plugin, no remote origins in CSP.
- **CSP**: `default-src 'self'; img-src 'self' asset: http://asset.localhost data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost`.

### 4.9 Storage

App data root (Tauri `appDataDir`):

- macOS `~/Library/Application Support/app.screenx.desktop/`
- Windows `%APPDATA%\app.screenx.desktop\`
- Linux `$XDG_DATA_HOME/app.screenx.desktop/`

```
appdata/
├── captures/2026/12/ScreenX_2026-12-10_14-32-05.png
├── thumbs/ab/ab12cd….webp
├── drafts/<captureId>.screenx.json
├── models/manifest.json + weights
├── logs/screenx.log(.1..n)
└── screenx.db  screenx.db-wal
```

Default save dir: `Pictures/ScreenX` (XDG pictures dir on Linux). Filename template supports tokens: `{date} {time} {mode} {app} {title} {index}` with sanitization and collision suffixing.

SQLite (WAL, FTS5):

```sql
CREATE TABLE capture (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, created_at INTEGER NOT NULL,
  path TEXT NOT NULL, thumb_path TEXT, width INTEGER, height INTEGER,
  duration_ms INTEGER, mode TEXT, app_name TEXT, window_title TEXT,
  text TEXT, pinned INTEGER NOT NULL DEFAULT 0, deleted INTEGER NOT NULL DEFAULT 0,
  hash TEXT, bytes INTEGER
);
CREATE VIRTUAL TABLE capture_fts USING fts5(text, content='capture', content_rowid='rowid');
CREATE TABLE asset (id TEXT PRIMARY KEY, capture_id TEXT REFERENCES capture(id), role TEXT, path TEXT, bytes INTEGER);
CREATE INDEX capture_created ON capture(created_at DESC);
```

Settings are a single JSON document (`settings.json`, schema-versioned, atomic write via temp+rename) mirrored into `store` only for window state. Drafts autosave every 2 s while the editor is dirty and on close; the editor restores the newest draft for a capture.

### 4.10 Capture state machine

```
Idle ──hotkey──▶ Snapshotting ──ok──▶ Selecting ⇄ Adjusting
  │                   │                  │            │
  │                   └─error──▶ Error(Toast)          ├─Enter/copy──▶ Committing ──▶ Idle(+toast)
  │                                                  ├─A──▶ Annotating (editor)
  │                                                  ├─P──▶ Pinning
  │                                                  └─Esc/right-click──▶ Cancelling ──▶ Idle
  └──record hotkey──▶ Recording ⇄ Paused ──stop──▶ Preview ──save──▶ Idle
```

Every transition emits `capture://phase` for debugging overlays. Illegal transitions are rejected in Rust, not in the UI.

### 4.11 Errors, logging, crash safety

- `tracing` with per-job spans (`capture`, `encode`, `ocr`), JSON log in release, pretty in dev; rolling 5 MB × 3 files. Redact file paths with home dir; never log image bytes or OCR output (privacy).
- Permission failures are first-class: `CAPTURE_PERMISSION_DENIED` opens the permission wizard directly.
- Crash safety: asset temp files are written to `.tmp` then renamed; DB writes are transactional; drafts marked dirty survive kill -9.
- Panic hook: write a crash report (no screenshot content) and show a restart toast.

---

## 5. UX specification

### 5.1 Interaction principles

1. **One gesture to done.** Hotkey → drag → release → copied. No dialogs in the fast path.
2. **Show state, not chrome.** The overlay is the screen; the HUD is thin and monospace and never covers the selection.
3. **Reversible until committed.** Esc, right-click, and ⌘Z always mean "undo the last step", never "lose the capture".
4. **Legible at 100 %.** HUD text ≥ 11 px, 4.5:1 contrast; selection handles have both fill and shadow so they read on any content.
5. **Never jump the pointer.** After capture, focus returns to the app the user was in.
6. **Keyboard completes everything.** Every toolbar action is reachable by Tab and has a shortcut.
7. **Quiet success.** A toast, not a modal; auto-dismiss, but pause on hover/focus.
8. **Explain failure with a fix.** "Screen Recording is off. Open Settings → Privacy → Screen Recording" with a button, not "error 0x1".
9. **Consistent across OS.** Same shortcuts modulo platform modifiers; same tool order; same copy.
10. **Respect the platform.** ⌘Q quits, ⌘W closes the focused window, Esc cancels dialogs, right-click opens context menus.

### 5.2 Fast path (target: 3 actions, 1.5 s)

| t         | Event              | Visible feedback                                 |
| --------- | ------------------ | ------------------------------------------------ |
| 0 ms      | Hotkey             | none                                             |
| ≤ 60 ms   | Snapshots captured | none (no shutter sound yet)                      |
| ≤ 120 ms  | Overlay painted    | dim + crosshair + HUD                            |
| user      | Drag               | selection hole, handles, W×H, loupe, snapping    |
| release   | Commit starts      | selection border pulses once (120 ms)            |
| +≤ 250 ms | Clipboard written  | toast "Copied · 1440 × 900 · PNG" + thumb, 3.5 s |
| Enter     | same as release    | —                                                |

If any stage exceeds budget twice consecutively, log a `SLOW_CAPTURE` span and (dev builds) show a perf chip.

### 5.3 Region overlay

```
┌─────────────────────────────────────────────── screen ─┐
│░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░│
│░░░┌──────────────────────────────┐░░░░░░░░░░░░░░░░░░░░░░░│
│░░░│                              │░░░░┌──────────────┐░░░│
│░░░│      (undimmed selection)    │░░░░│ 148 × 100    │░░░│
│░░░│                              │░░░░│ ×6   loupe   │░░░│
│░░░└──────────────────────────────┘░░░░└──────────────┘░░░│
│░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ 1440 × 900  #1E1E1E  │
│░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ ⌁ 800 × 450 @2x      │
└──────────────────────────────────────────────────────────┘
```

- **Dim**: `rgba(0,0,0,0.45)` over all monitors; selection is a hole with 1.5 px accent border.
- **Handles**: 9 (corners + edges), 8 px hit area, 3 px visible, white fill, `0 1px 3px rgba(0,0,0,.5)`.
- **Loupe**: 148×100, 6× (auto 8× on displays > 2x scale), placed 24 px from cursor, flips to the opposite side within 120 px of an edge; 1 px crosshair; caption `X, Y` + hex swatch + `#RRGGBB`.
- **HUD chip**: bottom-right of the selection (inside if space allows): `W × H` in mono, then `@Nx` backing scale; turns accent when the rect is snapped.
- **Snapping**: window frames (from `xcap::Window` bounds), monitor edges, monitor centers, and the previous selection; threshold 6 px; hold `Shift` to disable; `Alt` while dragging centers the rect.
- **Nudge**: arrows move 1 px, `Shift+arrows` 10 px; `⌘/Ctrl+arrows` resize.
- **Mode switching while open**: `1` region · `2` window · `3` monitor · `4` fullscreen · `5` last region. Switching to window mode shows hover outlines and click-to-pick.
- **Cancel**: `Esc` or right-click; overlays hide and the previous app regains focus.
- **Multi-monitor**: one overlay per monitor, selection is confined to one monitor (cross-monitor rects are a P1 experiment); monitor id shown in the HUD on hover.
- **Color sampling**: `C` copies the pixel under the cursor and keeps the overlay open.
- **Annotate before commit**: `A` (or the toolbar's Annotate button) turns the selection into an annotation surface — rect, arrow, pen, highlighter, text, step number, blur, pixelate, six swatches, and undo-last. It shares the editor document model, so the preview is live and blur/pixelate are applied by the Rust effect pass on commit. `Enter` commits the annotated pixels, `Esc` leaves annotation mode without discarding, and `E` commits and opens the full editor.
- **Accessibility**: overlay is keyboard-usable (Tab to toolbar, arrows to size, Enter to confirm); a `?` overlay lists keys.

### 5.4 Post-capture quick bar

Appears anchored to the selection's bottom-right on the _capture monitor_, then collapses into the toast:

```
[ ⧉ Copy ] [ 💾 Save ] [ ✎ Annotate ] [ 📌 Pin ] [ 🔤 OCR ] [ ▦ QR ] [ … ]
     ⏎         ⌘S           A              P            O          Q
```

Behavior: `Enter` copies (default), `S` saves, `A` annotates the selection before commit (or toggles annotation mode), `E` opens the full editor, `P` pins, `O` runs OCR and copies text, `Q` scans for QR; `…` opens the full action menu (open folder, copy path, upload when enabled, delete). Actions auto-run on release per settings (`afterCapture: ["copy"]`).

Toast (3.5 s, hover pauses): 64 px thumb, `Copied · 1440 × 900 · PNG`, actions `Annotate`, `Show`, `×`. Bottom-right of the active monitor, 16 px inset. Never steals focus.

### 5.5 Editor

```
┌─ toolbar (48) ──────────────────────────────────────────────────────────┐
│ ⌫  ⌦  │ ↶ ↷ │ 100% ▾ │         Drag to select                  │ ✓ Done │
├─ tool rail (56) ─┬──────────────────────────────────────┬─ inspector (280) ─┤
│  ◇ select        │                                      │  Arrow            │
│  ▭ rect          │        ┌────────────────────┐        │  ─────────────    │
│  ◯ ellipse       │        │                    │        │  Color  [■■■■]    │
│  ╱ line          │        │   annotated image  │        │  Width  ──●── 8    │
│  ↗ arrow         │        │      (canvas)      │        │  Style  ──●──      │
│  ✎ pen           │        │                    │        │  Shadow  [toggle] │
│  ▤ highlight     │        └────────────────────┘        │  [ Delete ]       │
│  T text          │                                      │                   │
│  ① step          │                                      │                   │
│  ▨ blur  ▩ pixel │                                      │                   │
│  🔍 magnify      │                                      │                   │
│  ✂ crop          │                                      │                   │
│  🖼 insert       │                                      │                   │
├──────────────────┴──────────────────────────────────────┴───────────────────┤
│ ⌘Z undo  ⌘⇧Z redo │ zoom − 100% +  fit │     [Copy] [Save] [Export ▾]     │
└─────────────────────────────────────────────────────────────────────────────┘
```

Tools (P0), with shortcuts and behavior:

| Tool         | Key | Behavior                                                                           |
| ------------ | --- | ---------------------------------------------------------------------------------- |
| Select       | `V` | click, shift-click multi-select, marquee, move, 8-handle resize, rotate with `Alt` |
| Rectangle    | `R` | drag; `Shift` square; fill or stroke; corner radius 0–24                           |
| Ellipse      | `O` | drag; `Shift` circle                                                               |
| Line         | `L` | drag; `Shift` 45° increments                                                       |
| Arrow        | `A` | head auto-sizes with width; `Shift` constrains                                     |
| Pen          | `P` | freehand; smoothing on; width/color                                                |
| Highlighter  | `H` | translucent wide stroke, multiply blend                                            |
| Text         | `T` | click to place, type inline; font size/weight, background pill, auto-width         |
| Step number  | `N` | auto-incrementing badge; `⌥` starts from 1                                         |
| Blur         | `B` | drag rect; radius 4–40 (source px); effect-band                                    |
| Pixelate     | `X` | drag rect; block size 4–48; effect-band                                            |
| Magnify      | `M` | drag rect; circular or square lens, 1.5–4×, draws from source                      |
| Crop         | `C` | draggable crop rect + rule-of-thirds; `Enter` apply, `Esc` revert                  |
| Insert image | `I` | file picker or paste; drag/resize; used for logos/stickers/cursor                  |

Editor rules:

- **Zoom**: 25–400 %, `0` fit, `1` 100 %; `⌘/Ctrl + scroll` zoom at pointer; space-drag or middle-drag pan; `⌘0` fit.
- **Selection**: inspector only shows properties applicable to the selection; multi-select shows shared props.
- **Snapping**: 6 px to other nodes' edges/centers and to the canvas center; guides drawn in accent 60 %.
- **Undo**: 200-step cap, coalesced during drags (one step per gesture), survives tool switches, does not survive app quit (drafts do).
- **Text**: renders with bundled Inter so output is consistent; inline editing uses a real textarea overlay; `Esc` exits editing without deleting.
- **Redaction honesty**: the blur/pixelate preview has a badge "applied on export"; the export is rasterized and irreversible; "copy" of a doc with effects always runs the effect pass (never copies the unredacted preview).
- **Drafting**: autosave to `drafts/` every 2 s; reopening a history item with a draft prompts "Resume editing".
- **Discard**: closing with unsaved annotations shows a single inline confirm in the toolbar (no modal), `Discard`/`Keep editing`.
- **Paste**: `⌘V` with an image on the clipboard replaces the canvas content (new undo step) or inserts an image node if something is selected.
- **Accessibility**: every tool focusable, inspector fields labeled, canvas has an accessible object list fallback for keyboard users.

### 5.6 Recorder

```
Source picker (not a modal):                      While recording:
┌──────────────────────────────────┐              ┌─ 1280×720 · 00:42 · 30 fps ─┐
│ (live thumbnails)                │              │  ⏸ Pause      ⏹ Stop      │
│ [Region] [Window ▾] [Monitor ▾]  │              └────────────────────────────┘
│ audio ✓   fps 30   cursor ✓      │                 (top-center, 2 px accent
│ GIF mode ▢   countdown 3s ▾      │                  border around the region)
│              [ Start ]           │
└──────────────────────────────────┘
```

- Start: `⌃⌥⌘R` (or tray). 3 s countdown (configurable 0/3/5) with a small centered number.
- `Record` in the title bar opens the region flow; tray and hotkey paths share it. Every
  entry point checks Screen Recording first and raises the macOS prompt or an actionable
  error, instead of opening a recorder that cannot capture.
- During: thin accent outline (not a dimmed overlay), HUD with elapsed/state, pause and stop; everything else click-through.
- Stop: preview window with native-video element, scrubber, `Trim in/out`, `Save`, `Copy file`, `Convert to GIF`, `Reveal`.
- Failure: if audio device disappears or encoder dies, keep the video, mark "no audio", and offer save.
- Naming: `Recording_2026-12-10_14-32-05.mp4` in the same save dir, history row `kind=video`.
- Budget: 1080p30 ≤ 12 % CPU on an M1/8-core reference; drop frames rather than drift timestamps.

### 5.7 History

```
┌ ScreenX ───────────────────────────────────────────────────────────────┐
│ [🔍 Search captures, OCR text…]      [All ▾] [Today ▾]     [⚙] [New]  │
├────────────────────────────────────────────────────────────────────────┤
│ ▸ Today                                                                │
│   ▢ ▢ ▢ ▢ ▢ ▢        ← 240 px thumbs, 4:3 tile, 16 px gap             │
│   Caption on hover: mode · 1440×900 · 14:32                            │
│ ▸ Yesterday                                                            │
│   ▢ ▢ ▢                                                               │
├────────────────────────────────────────────────────────────────────────┤
│ 128 captures · 1.4 GB                                    [Retention…]  │
└────────────────────────────────────────────────────────────────────────┘
```

- Hover: `Copy`, `Annotate`, `Pin`, `Reveal`, `Delete`; right-click: full menu including `Copy OCR text`, `Rescan QR`, `Remove background`.
- Click: preview modal (arrow keys navigate, `⌘C` copies, `A` opens editor, `⌫` deletes with undo toast).
- Search: debounced 150 ms, matches app name, window title, filename, and OCR text (FTS5 `MATCH`), with query highlighting.
- Filters: kind (All/Image/Video/Text), date (Today/7d/30d/All), pinned.
- Retention: keep last N days / max GB / never; background vacuum + thumb GC.
- Empty state: a `Take your first capture` button with the current hotkey.

### 5.8 Pins

Floating copy above all windows (optional "always on top" per pin). Drag to move; `⌘/Ctrl + scroll` zoom 25–400 %; double-click resets 100 %; right-click: `Copy`, `Save as…`, `Opacity 100/80/60 %`, `Always on top`, `Close`; `Esc` closes the focused pin; `⇧⌘P` toggles all pins' visibility. Pins are not persisted by default (setting: restore pins on launch).

### 5.9 Tray and hotkeys

Tray menu, grouped with separators: `Open ScreenX` · `Capture Area · Capture Window · Capture Monitor · Capture Full Screen · Capture Last Area` · `Record Area · Record Window · Record Monitor` · `Recognize Text/QR` submenu (`Read Text from Latest Image`, `Scan QR Code from Latest Image`) · `Open Latest Capture` · `Recent Captures` (the 5 most recent, with 36 px thumbnails and a kind + age label such as `Screenshot · 2 min ago`) · `History` · `Launch at Startup` (checked from the real OS state) · `Settings` · `Quit ScreenX`.
The menu is rebuilt when it opens, so recents, the startup check, and shortcut labels stay current. Capture Area and Record Area show their configured global shortcuts. Tray destinations bring the main window forward: a recent row opens that capture, History and Open Latest Capture manage focus like the title bar, and the Tools entries open the Tools page, scroll to the matching section, and run that action once on the newest image. Tray failures use the existing inline main-window banner.
Tray actions carry leading line glyphs, including both submenu headers and the OCR/QR entries, with the app mark on Open ScreenX. Launch at Startup keeps its native checkmark. On macOS the action glyphs are templates tinted by the system; other platforms keep their slate colour.
On macOS the tray shows a template glyph, not the app icon: the system tints its alpha mask to
stay legible in light and dark menu bars and against any wallpaper.
The Dock and app switcher use a full-bleed variant of the app icon so recent macOS releases do not
add a pale backing plate. The macOS bundle uses `src-tauri/icons/macos/` and `src-tauri/Info.plist`
opts the app into named-icon rendering; Windows and Linux keep the original rounded icon.

Defaults (chosen to avoid OS-owned chords; the wizard offers a one-click switch to system-style chords after explaining the conflict):

| Action        | macOS  | Windows                  | Linux (X11)              |
| ------------- | ------ | ------------------------ | ------------------------ |
| Region        | `⌃⌥⌘4` | `PrintScreen`            | `PrintScreen`            |
| Window        | `⌃⌥⌘5` | `Alt+PrintScreen`        | `Alt+PrintScreen`        |
| Monitor       | `⌃⌥⌘6` | `Ctrl+PrintScreen`       | `Ctrl+PrintScreen`       |
| Fullscreen    | `⌃⌥⌘3` | `Ctrl+Shift+PrintScreen` | `Ctrl+Shift+PrintScreen` |
| Last region   | `⌃⌥⌘2` | `Ctrl+Alt+PrintScreen`   | `Ctrl+Alt+PrintScreen`   |
| Record toggle | `⌃⌥⌘R` | `Ctrl+Alt+R`             | `Ctrl+Alt+R`             |
| History       | `⌃⌥⌘H` | `Ctrl+Alt+H`             | `Ctrl+Alt+H`             |

Conflict handling: on registration failure (common on Windows 11 where `PrintScreen` opens Snipping Tool, and on Linux where the DE owns the key), show an inline card in settings + first-run: "Windows owns PrintScreen. [Disable it in Settings] [Choose another key] [Keep and don't bind]". Never silently bind a different key. macOS: detect that `⌘⇧3/4/5` are system-owned and explain that the defaults avoid them.

### 5.10 First run and permissions

Three steps, skippable, no account, no telemetry prompt:

1. **Permissions** — macOS: Screen Recording (required), Accessibility (scroll capture, P1), Notifications (optional), with live status chips and "Open System Settings" deep links; explain the restart requirement after granting Screen Recording. Windows: none required beyond WebView2 runtime (check + link). Linux: detect X11 vs Wayland and show the degraded-mode note; PipeWire check for recording.
2. **Hotkeys** — conflict test per action, press-to-record input, reset to defaults.
3. **Storage and first capture** — save location, filename preview, theme (system/light/dark), then `Try it now` opens a 5 s practice overlay.

Do not show a tour, a carousel, or a "rate us" prompt.

### 5.11 Settings IA

`General` (launch at login, language, theme, tray behavior) · `Capture` (after-capture actions per type, cursor, sound, frozen-frame vs live overlay toggle for troubleshooting, DPI handling) · `Editor` (default tool, bundled font size, redaction default strength) · `Recording` (format, fps, audio, countdown, GIF limits, hardware encoder) · `History` (retention, storage location, search indexing) · `Hotkeys` (table + conflicts) · `Tools` (OCR languages, QR, model cache size, background removal model) · `Uploads` (P1/P2, disabled with a "coming later" note unless configured) · `Advanced` (log level, open appdata, reset, export/import settings) · `About` (version, licenses, update check).

Every setting: label, one-line help, reset-to-default affordance, immediate apply (no Save button except storage path changes).

### 5.12 Feedback, motion, sound

- Motion: 120 ms ease-out for HUD/toolbar entrance, 180 ms for toast, 240 ms for editor open scale 0.98→1 + fade; **respect `prefers-reduced-motion`** (all durations → 0).
- Sound: capture shutter optional (off by default for region to avoid noise in meetings; on for fullscreen/window), success/failure ticks configurable; never on OCR or background jobs.
- Haptics: none (desktop).
- Failure visuals: inline banners in the originating window; toasts only for background jobs.

### 5.13 Accessibility

Target: WCAG 2.2 AA for UI chrome. Contrast ≥ 4.5:1 for text, ≥ 3:1 for borders/icons/focus rings. Full keyboard paths for capture (overlay), editor, history, settings. Visible focus ring (2 px accent, 2 px offset) never removed. Icon buttons require `aria-label`; kbd hints exposed as `aria-keyshortcuts`. Screen-reader object list for the canvas (P1 ship-blocker for parity claims). Motion and sound respect system settings. Text scales with OS setting up to 130 % without clipping in chrome (canvas text is user-authored and scales by design).

### 5.14 Design tokens

```css
/* dark (default) */ /* light */
--bg: #0b0c0f;
--bg: #f6f7f9;
--surface: #14161b;
--surface: #ffffff;
--surface-raised: #1b1e25;
--surface-raised: #ffffff;
--border: #2a2f3a;
--border: #dde1e7;
--text: #e8eaed;
--text: #13161b;
--text-muted: #9aa3af;
--text-muted: #5b6472;
--accent: #4f8cff;
--accent: #2f6bff;
--accent-fg: #ffffff;
--accent-fg: #ffffff;
--danger: #f14d4d;
--danger: #d92d20;
--success: #2fbf71;
--success: #0e9f5a;
--warning: #e8a33d;
--warning: #b26a00;
--focus: #9cc0ff;
--focus: #2f6bff;
--radius-sm: 6px;
--radius-md: 10px;
--radius-lg: 14px;
--space: 4px (scale 1–12);
--font-ui: "Inter", system-ui, sans-serif;
--font-mono: "JetBrains Mono", ui-monospace, monospace;
--shadow-1: 0 1px 2px rgb(0 0 0 / 0.28);
--shadow-2: 0 6px 20px rgb(0 0 0 / 0.35);
--shadow-3: 0 24px 64px rgb(0 0 0 / 0.45);
--ease: cubic-bezier(0.2, 0, 0, 1); /* enter */
--ease-exit: cubic-bezier(0.4, 0, 1, 1);
--dur-fast: 120ms;
--dur: 180ms;
--dur-slow: 240ms;
```

Type scale: 11 (HUD/kbd), 12 (meta), 13 (body), 15 (section), 20 (window title), 28 (empty-state headline). Line height 1.45 body / 1.2 headings. Mono only for numbers, paths, dimensions, and keys.

### 5.15 Copy and tone

Short, declarative, no exclamation marks, no "Oops". Name the object and the outcome.

| Situation              | Copy                                                                             |
| ---------------------- | -------------------------------------------------------------------------------- |
| Copied                 | `Copied · 1440 × 900 · PNG`                                                      |
| Saved                  | `Saved to Pictures/ScreenX` + `Show`                                             |
| No permission          | `Screen Recording is off. Turn it on in System Settings, then relaunch ScreenX.` |
| Hotkey taken           | `⌃⌥⌘4 is already used by another app. Choose a different key.`                   |
| OCR empty              | `No text found. Try a larger region or another language.`                        |
| Model download         | `Downloading model · 43 MB`                                                      |
| Recording failed audio | `Recording saved without audio.`                                                 |
| Delete                 | `Capture deleted` + `Undo`                                                       |

---

## 6. Platform matrix, degradation, and risks

### 6.1 Capability matrix

| Capability                | macOS 13+              | Windows 10 1903+                    | Linux X11                    | Linux Wayland                                                                                          |
| ------------------------- | ---------------------- | ----------------------------------- | ---------------------------- | ------------------------------------------------------------------------------------------------------ |
| Hotkeys                   | global-shortcut ✅     | ✅ (exclusive-registration caveats) | ✅ if key unclaimed          | ⚠️ needs GlobalShortcuts portal (P1); v1 asks user to bind in DE or uses portal picker                 |
| Stills, all monitors      | ScreenCaptureKit ✅    | DXGI/WGC ✅                         | XRandR/XShm ✅               | portal ✅ but per-prompt; degraded                                                                     |
| Window enumeration        | ✅                     | ✅                                  | ✅                           | ⚠️ partial/heuristic                                                                                   |
| Frozen-frame overlay      | ✅ positioned anywhere | ✅                                  | ✅                           | ❌ cannot place full-screen always-on-top windows on GNOME; fallback = portal picker, then in-app crop |
| Window hover-pick overlay | ✅                     | ✅                                  | ✅                           | ❌ fallback: list picker                                                                               |
| Recording                 | ScreenCaptureKit ✅    | WGC/DXGI ✅                         | PipeWire/X11 ✅              | portal ✅ (pipewire)                                                                                   |
| System audio              | ✅                     | ✅ (WASAPI loopback)                | PipeWire ✅                  | portal ✅                                                                                              |
| Microphone                | P1 (`cpal`)            | P1                                  | P1                           | P1                                                                                                     |
| Pin/always-on-top         | ✅                     | ✅                                  | ✅                           | ⚠️ wlroots-only without layer-shell; disable                                                           |
| Notifications             | ✅                     | ✅                                  | ✅ (libnotify)               | ⚠️ portal-dependent                                                                                    |
| Launch at login           | LaunchAgent via `tauri-plugin-autostart` ✅ (SMAppService later) | registry ✅ | systemd user or autostart ✅ | same |
| Packaging                 | `.dmg` + notarize      | NSIS/MSI + sign                     | `.deb`/`.rpm`/AppImage       | same                                                                                                   |
| Auto-update               | updater ✅             | ✅                                  | ✅ (AppImage) / repo for deb | same                                                                                                   |

### 6.2 Wayland strategy (explicit)

Wayland forbids global window placement, so the signature overlay cannot be built there with standard Tauri windows. We ship a **tiered experience**:

- **Tier 1 (X11/Windows/macOS)**: full overlay UX.
- **Tier 2 (Wayland)**: `org.freedesktop.portal.Screenshot` picker (or `GlobalShortcuts`) → capture → open the editor directly with the region already cropped by portal coordinates; show a one-time explainer; enable recording via `org.freedesktop.portal.ScreenCast` only if PipeWire is present.
- Detect via `XDG_SESSION_TYPE=wayland` + `WAYLAND_DISPLAY`; never block startup, never pretend to be Tier 1.

### 6.3 Risk register

| #   | Risk                                                            | L    | I    | Mitigation                                                                                                             | Trigger to act                                             |
| --- | --------------------------------------------------------------- | ---- | ---- | ---------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| R1  | Wayland overlay impossible                                      | High | Med  | Tiered UX above; document plainly                                                                                      | QA finds Tier-1 gestures in Wayland build                  |
| R2  | pinray is young (v0.2.9) and VFR-only                           | Med  | High | `Capturer` trait seam; frame-pacing adapter; synthetic-frame tests; fall back to xcap loop @15 fps if pinray regresses | Frame loss > 2 %, A/V drift > 40 ms, or a blocking bug     |
| R3  | FFmpeg availability/licensing on Linux                          | Med  | High | Sidecar LGPL build; `--disable-gpl`; hw encoders instead of x264; legal review gate                                    | `cargo deny`/license scan flags, or distro FFmpeg rejected |
| R4  | Tesseract native dep breaks CI/release                          | Med  | Med  | Feature-gate; `ocrs` fallback; prebuilt bundled libs in CI cache; accuracy gate per platform                           | Installer size > +25 MB or CI unstable                     |
| R5  | Cross-WebView export nondeterminism                             | Med  | Med  | Rust effect pass; canvas only for vectors; per-OS goldens with tolerance; CLI renderer as stretch                      | Golden drift > 0.2 % pixels on 3 OSes                      |
| R6  | IPC payload stalls at 4K multi-monitor                          | Med  | High | asset protocol, file handoff, no base64 > 8 MB, prewarmed overlays, perf budget CI                                     | p95 hotkey→paint > 150 ms                                  |
| R7  | Hotkey conflicts (Win11 PrintScreen, DE keys)                   | High | Low  | Detect failure, explain, one-click remap, never silently rebind                                                        | First-run test fails                                       |
| R8  | Model downloads (silueta/OCR) fail or bloat first run           | Med  | Med  | 43 MB default, manifest + SHA-256, resumable, offline after first use, clear size in UI                                | Download success < 95 % in telemetry-free manual test      |
| R9  | Recording A/V drift                                             | Med  | High | CFR pacing, ts normalization, drift correction, drift test in CI with synthetic audio                                  | Drift > 40 ms over 5 min                                   |
| R10 | Scope creep from the P2 tool list                               | High | High | Frozen P0 list; cut line §2.2; tools behind "Lab" flag                                                                 | Any P1 feature started before M5 exit                      |
| R11 | Trademark/name clearance ("ScreenX" is used in cinema branding) | Low  | Med  | Working codename; rename before public beta; `THIRD_PARTY.md` + name check task in M5                                  | Public release                                             |
| R12 | Accessibility debt (canvas object list, focus order)            | Med  | Med  | A11y checklist in PR gate; axe smoke tests in Playwright                                                               | Beta without SR path                                       |

---

## 7. Performance budgets

| Path                        | Budget (p95)                          | Measure                           |
| --------------------------- | ------------------------------------- | --------------------------------- |
| Hotkey → overlay painted    | ≤ 120 ms (≤ 150 ms cold, 3×4K)        | Rust span + UI `performance.mark` |
| Release → clipboard written | ≤ 250 ms @1440p · ≤ 600 ms @4K        | span `commit.copy`                |
| Editor open (image ≤ 8 MP)  | ≤ 150 ms                              | span `editor.open`                |
| Annotation input latency    | ≤ 16 ms/frame at 4K while painting    | dev overlay frame time            |
| Export (4K, 10 nodes)       | ≤ 400 ms PNG                          | span `export`                     |
| First capture after launch  | ≤ 1.2 s to tray-ready                 | startup span                      |
| Idle RSS (tray only)        | ≤ 180 MB                              | manual/perf job                   |
| Recording CPU @1080p30      | ≤ 12 % M1 / ≤ 18 % i5-8250U           | Activity Monitor / `pidstat`      |
| Installer                   | ≤ 35 MB (excl. models/FFmpeg sidecar) | CI artifact size                  |
| DB query (10k rows, no FTS) | ≤ 8 ms                                | criterion                         |

Perf gate: a `pnpm perf` script runs the harness (Playwright + IPC mock for UI marks, `cargo bench` for pipeline microbenchmarks); regressions > 20 % fail CI on the nightly job.

---

## 8. Testing and QA

**Layers**

1. **Rust unit** — geometry (region normalize, snapping, DPI transforms), doc validation, filename templating, color parsing, CFR pacer, timestamp normalization. Property tests (`proptest`) for geometry invariants.
2. **Rust integration** — export pipeline on fixtures (PNG base + doc JSON → PNG), pixel assertions for redaction (assert the original glyph region is not recoverable), GIF/MP4 encode with `ffprobe` validation (duration, fps, streams, no negative ts).
3. **Frontend unit** — tools, shortcuts, stores, formatters; Testing Library for components.
4. **E2E** — Playwright against Vite preview with a deterministic IPC mock (fake capture DB, fake assets); covers overlay selection math, editor flows, history search, settings persistence. Native smoke (launch, capture, copy) is a manual checklist per OS.
5. **Visual regression** — per-OS golden exports with ≤ 0.2 % pixel tolerance; canvas screenshots for editor chrome.
6. **Soak** — 100 captures × 3 monitors, 30 min recording, monitor hot-plug, sleep/wake.

**CI matrix** (GitHub Actions): macOS 14 + 15 (arm64), Windows 2022, Ubuntu 24.04 X11; nightly Wayland job under `weston` for Tier-2 smoke. `cargo nextest`, `cargo clippy -D warnings`, `cargo fmt --check`, `cargo deny check`, `pnpm lint`, `tsc --noEmit`, `pnpm test`, Playwright, artifact size check.

**Manual QA checklist per OS** (`docs/qa.md`): permissions first-run, 1×/2×/3× DPI monitors, mixed-DPI multi-monitor, region over fullscreen video, window over RTL UI, clipboard into 5 target apps, editor text IME (CJK), pin across spaces, record with audio + pause, update from previous version.

**Fixtures policy**: all test images are synthetic or generated (no user screenshots, no third-party assets). OCR fixtures are rendered text in Inter/Menlo at 12/14/18 px.

---

## 9. Delivery plan

Assumes one engineer + AI assistance, full-time. Estimates are working days.

| Milestone                    | Scope                                                                                                                                                                                                     | Exit criteria                                                                                                    | Est.    |
| ---------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- | ------- |
| **M0 Bootstrap**             | Scaffold Tauri 2 + React + TS + Tailwind; workspace crates; CI; tokens; tray stub; single instance; settings store; `.skills` wired; dev scripts                                                          | `pnpm tauri dev` launches a tray app on macOS; CI green on 3 OSes                                                | 2–3 d   |
| **M1 Capture fast path**     | xcap stills; monitor model; overlay windows + frozen frame; region/window/monitor/fullscreen/last; magnifier + HUD + snapping; clipboard copy; save; toast; hotkeys + conflict UX; permissions onboarding | Hotkey → region → paste into 3 apps ≤ 250 ms p95; multi-monitor correct at 2×; no leaked windows after 50 runs   | 5–7 d   |
| **M2 Editor, history, pins** | Overlay quick annotations; Konva canonical scene → doc model; all P0 tools; effect pass + export; undo/redo; zoom/pan; drafts; SQLite history + search; pin windows; editor/history windows               | Annotated export pixel-verified; redaction irreversibility test passes; history survives relaunch; 200-step undo | 8–10 d  |
| **M3 Recorder**              | pinray integration; CFR pacer; crop/scale; MP4 + system audio; pause/stop; preview + trim; GIF mode; HUD; source picker                                                                                   | 5-min 1080p30 recording with drift ≤ 40 ms; plays on 3 players; GIF ≤ 10 s                                       | 6–8 d   |
| **M4 Tools**                 | OCR (tesseract + ocrs fallback, preprocessing, region UI); QR scan/generate (rxing); background removal (U²-Net-p via RTen + model manager, Vision on macOS); color picker; resize/convert/thumbnail      | OCR ≤ 2 % CER on fixtures; bg removal transparent PNG; QR round-trip; model download offline-after-first-use     | 5–6 d   |
| **M5 Hardening + package**   | Perf passes; a11y pass; error copy; signing/notarization; sidecar FFmpeg; release pipeline; QA sweep; docs                                                                                                | Definition of release complete (§1.5) met on 3 OSes                                                              | 5–7 d   |
| **M6 Beta**                  | P1: uploads + action pipeline, mic, scrolling capture, Wayland portal, toolbox window, re-edit sidecars                                                                                                   | Beta invites, telemetry-free crash reporting opt-in                                                              | 10–15 d |

**Status (2026-12-13):** first-run slice shipped. A new macOS branch adds a three-step onboarding card (Access → Shortcuts → Ready), a native permissions status/prompt pair (`CGPreflightScreenCaptureAccess` / `CGRequestScreenCaptureAccess`), launch at login in Settings (`tauri-plugin-autostart`; verified LaunchAgent creation and removal), and editable region/record hotkeys with conflict detection. `onboarded` persists in settings; existing settings files migrate to `onboarded: true`. Permissions are best-effort: the card shows Screen Recording as on when the process already has TCC, and the request button is disabled after grant; Accessibility and Notifications remain informational because no shipped feature needs them yet. Verified on macOS 27 / Apple M5: onboarding and skip persistence, hotkey change/invalid/reset in the web mock, LaunchAgent creation/removal, duplicate-hotkey registration failure surfaced in the banner and settings, `pnpm lint`/`typecheck`/55 unit tests, `cargo fmt`/`clippy -D warnings`, and the settings tests. Open for the next slice: clean-TCC request/restart path, storage/theme onboarding step, accessibility/notification steps, and the full settings IA from §5.11. 0.2.1 adds a visible Record entry in the title bar and a shared permission gate across overlay, monitor, window, and tray capture paths; tray failures now surface in the main window.

**Status (2026-12-10):** M3 implemented. `⌃⌥⌘4` (or the tray item) opens the frozen overlay in record mode; a completed selection closes the overlays and starts a pinray stream at the format's frame rate (30 fps for MP4, 15 for GIF) on a worker thread. Frames are cropped in Rust because the macOS ScreenCaptureKit backend ignores `crop_rect`, then either encoded to MP4 by piping raw RGBA into FFmpeg with the encoder the sidecar proves it has (VideoToolbox on macOS with `-allow_sw 1`, Media Foundation on Windows, NVENC/VAAPI on Linux, `mpeg4` as the LGPL-safe fallback; `yuv420p`, faststart, even dimensions, longest edge 1920, 5-minute cap) or appended to an animated GIF with per-frame delays measured against the wall clock (800 px, 10-second cap). The pacing loop duplicates the last frame to hit the target cadence, so slow ticks do not shorten the clip. FFmpeg is an LGPL build produced by `scripts/build-ffmpeg.sh` (VideoToolbox/AudioToolbox, no GPL) or, on Windows, `scripts/build-ffmpeg.ps1` (mingw-w64 UCRT64 with Media Foundation, `--extra-ldflags=-static`) and resolved from `SCREENX_FFMPEG`, the app cache's `tools/ffmpeg/bin`, or the bundle's resource directory (Windows stages `ffmpeg.exe` the same way, through `scripts/bundle-ffmpeg.ps1`); a missing encoder fails the start with actionable copy instead of writing a broken file. A borderless draggable HUD shows elapsed time, frame count, dimensions, the output format, and an Audio badge, with pause/resume, stop, and cancel; stop inserts a `kind: "video"` (MP4) or `kind: "gif"` row, shows a "Recording saved" toast, and emits `capture://committed`; cancel deletes the partial file and writes no row. System audio comes from the same pinray ScreenCaptureKit session (`AudioCapture::SystemMix`) for MP4 recordings, on by default with an Audio toggle in the record bar. Packets are spooled to a temporary PCM sidecar, padded/trimmed by up to 50 ms against the first video frame, written as WAV, and muxed when the recording stops with `-c:v copy -c:a aac -b:a 160k`, so the hardware encoder never re-runs; a failed or silent audio path still leaves a valid silent video. The mux path is covered by an ignored integration test (`cargo test -p screenx -- --ignored remuxes_audio_into_a_video`) that builds a tone and asserts the AAC stream; a live capture run additionally needs Screen Recording granted to the built binary, which macOS re-prompts for after a debug rebuild. Verification on the dev machine (Apple M5): a 3 s run produced a 1000×640 15 fps H.264 clip (43 frames, 2.87 s, `ffprobe` clean); the GIF option produced an 800×512 clip; the trim command rewrapped a 0.5–3.0 s span into a 2.37 s keyframe-aligned copy; the trim window loads the recording through the asset protocol (CSP `media-src`), reads its duration, and saves without re-encoding. Camera bubble: an optional MP4 overlay, off by default. `camera.rs` spawns a second `ffmpeg -f avfoundation -i 0` child at 320×240/15 fps, keeps only the newest RGBA frame, and composites a 140–280 px circle with a white ring into the lower-right of each scaled screen frame before the hardware encoder; frames and picture therefore share one timing domain and no second encoder runs. macOS attributes the camera TCC prompt to the FFmpeg binary; if permission is denied or no frames arrive within 700 ms the recording continues without a bubble (the UI uses the same degrade path). The frame is deliberately not a separate stream, so the HUD only shows a `Cam` badge. Monitor recording shipped too: the tray item “Record monitor…” and the “Display” button in the record bar record the display under the cursor (or the overlay's display) without a selection, using the monitor's physical bounds and a `mode: "display"` history row. MP4 now records at 30 fps (GIF stays at 15) with a full CFR catch-up loop — a slow capture tick duplicates the latest scaled frame until the clip's wall-clock length is reached — and frames are rounded to even dimensions before the encoder, so yuv420p never rejects a mid-clip frame. System audio is spooled with a deep event queue (256) and silence-padded both at the head and the tail, so dropped packets cannot shorten the track; the mux then trims to the picture with `-shortest`. Verified on the dev machine: a 10 s display recording produced 295 frames / 9.833 s of H.264 at 1920×1248 and a 9.813 s AAC track (20 ms drift); a 60 s run produced 1,795 frames / 59.833 s and 59.818 s of audio (15 ms drift); the 5-minute matrix run produced 8,994 frames / 299.800 s of 1920×1248 30 fps H.264 with a 299.797 s AAC track (3 ms drift). The FFmpeg sidecar is staged into `Contents/Resources/ffmpeg` by `scripts/bundle-ffmpeg.sh` (run from `beforeBuildCommand`) together with the LGPL license and a notice, and `locate_ffmpeg` falls back to the bundle after `SCREENX_FFMPEG` and the cache. Window recording ships as a picker (tray “Record window…”, or the “Window” button in the record bar): `windows_list` returns the desktop's capturable windows (titles, owning app, logical size) and `record_window` grabs that window's own pixels per frame through xcap (`capture_window`), so the clip follows the window and does not include windows covering it. The pinray session still targets the display because ScreenCaptureKit only supplies system audio alongside a display stream; its video frames are ignored in window mode. The grab loop runs alongside the pinray event loop with the same CFR catch-up and audio spooling, and a closed window ends the clip cleanly. Window mode follows movement and occlusion-independent content, but not minimized windows or windows on another Space. Verified: a Terminal window (860×499 logical) recorded as 1720×998 30 fps H.264 (113 frames, 3.77 s) with a muxed AAC track. M3 packaging is signed: the release bundle is codesigned with the team's Developer ID Application identity (hardened runtime, secure timestamp), including the nested FFmpeg sidecar, then zipped and notarized with `notarytool`; the app and DMG are stapled and both pass `stapler validate`, and `spctl` reports `accepted / Notarized Developer ID`. `scripts/sign-and-notarize.sh` reproduces the flow end to end (sign → verify → notarize app → staple → DMG → notarize → staple → Gatekeeper checks). Certificate expires 2028-01-09, so renewal is a release-calendar item. M3 follow-ups still open: minimized windows and windows on other Spaces cannot be recorded, and the camera bubble needs the user to grant camera access to the bundled FFmpeg child.

**Status (2026-12-12):** M3 cross-platform encoder. `mp4.rs` probes the sidecar once (`ffmpeg -encoders`) and takes the first LGPL encoder the build lists — `h264_videotoolbox` (plus `-allow_sw 1`), `h264_mf`, `h264_nvenc`/`h264_vaapi`, then `mpeg4` — instead of hard-coding VideoToolbox, so a Windows or Linux build records H.264 through the platform encoder and a CPU-only build still produces a valid MP4. Every FFmpeg child (encoder, probe, trim, camera) goes through `ffmpeg_command`, which sets `CREATE_NO_WINDOW` on Windows so nothing flashes a console. `locate_ffmpeg` resolves `ffmpeg.exe` there too, through `SCREENX_FFMPEG`, the cache's `tools/ffmpeg/bin`, then the bundle, and accepts both the staged `ffmpeg/` directory and a flat resource file. Windows staging is `scripts/bundle-ffmpeg.ps1` (copies `ffmpeg.exe` plus the LGPL notice from `FFMPEG_PREFIX` or `%LOCALAPPDATA%\app.screenx.desktop\tools\ffmpeg`), wired through `src-tauri/tauri.windows.conf.json`'s `beforeBuildCommand` and `bundle.resources`, which also takes the sidecar out of the base config so clippy and tests compile on Windows and Linux without a staged build. A failing encoder now reports FFmpeg's last stderr line in the start/stop error. Verified on Windows against a Media Foundation build: the ignored remux test encodes H.264 through `h264_mf` and muxes AAC, and the staging script produces `ffmpeg.exe`, `COPYING.LGPLv2.1`, and `NOTICE.txt`. The camera bubble now follows the host capture backend: `camera.rs` opens AVFoundation (`0`), the first DirectShow capture device by friendly name (parsed from `ffmpeg -f dshow -list_devices true`), or the first `/dev/video*` node, and `SCREENX_CAMERA` overrides the pick. Verified on Windows: a 640x480/15 fps DirectShow child delivers frames within two seconds and the ignored `captures_frames_from_the_host_camera` test asserts the 640x480 RGBA payload; a camera that is missing or refused leaves a warning with FFmpeg's own reason on stderr and the recording continues without a bubble. Still open: no Windows or Linux LGPL FFmpeg is built from source yet.

**Status (2026-12-10):** M3.1 viewer + accessibility pass. History rows open an in-app viewer instead of shelling out: images render at fit-to-window with 25–400% zoom, drag pan, wheel and `+`/`−`/`0` keys; recordings play through a `<video>` surface with native controls, loop, and read their true duration/dimensions from the file. The dialog traps focus, restores it on close, closes on Escape or backdrop click, and keeps the row's copy path, annotate, and pin actions. Preview media is staged into `$CACHE/preview` by the `preview_asset` command because the asset protocol is scoped to the cache; the CSP gained `media-src` for the asset origin so videos play inside the webview. Rows still show dimensions and byte size, and the HUD keeps showing live resolution. Camera-bubble overlays (M3.1 extension) ship as an optional MP4 bubble: `camera.rs` runs an AVFoundation FFmpeg child, composites the newest frame into a bottom-right circle, and degrades silently when camera permission is denied; hardware verification of a granted bubble is still pending.

**Status (2026-12-11):** M4 tools in progress. The Tools page (rail) ships QR and export copies. QR wraps `rxing` 0.9.4 (`screenx-vision::qr`): scanning converts RGBA to luma and returns `None` when no symbol is present; generation clamps to 128–2048 px and writes black-on-white. The Tools page encodes and saves `QR <stamp>.png` next to captures, stages a copy in the cache for the in-app preview, and scans the newest image; the viewer scans any image and shows the decoded text with Copy. Round-trip tests cover URL/blank/empty/clamped inputs; a live run generated a 512 px code, scanned it back to `https://screenx.app/qr-demo`, and wrote both files. Export copies open from the viewer's Export action with format (PNG/JPEG/WebP) and maximum edge (original/256/1024/2048/4096): `export_copy` fits with Lanczos, encodes (JPEG flattens transparency onto white at q92, WebP lossless), names the file `<stem>-<w>x<h>.<ext>`, and inserts a history row. Verified with a 384x367 lossless WebP (194 bytes) that decodes and appears in history. OCR ships through the pure-Rust `ocrs` engine (RTen inference): the two ONNX models (2.5 MB + 9.7 MB) download once into `<appdata>/models/ocrs` with pinned SHA-256 digests and are reused offline; the engine is cached in app state, runs on a blocking worker, and returns trimmed lines (Latin script, printed text). Model downloads and task runs are behind `ocr_scan`, with the viewer's Read text action and a Tools-page Read latest action sharing the same result panel (line count, engine, duration, Copy). Verified on the dev machine with an actual UI capture; the debug build is unusably slow for RTen, so timing was measured in release. The overlay color picker (`C`) already copies the sampled hex. Background removal runs on every platform without native pieces: macOS uses Vision's foreground-instance mask (`VNGenerateForegroundInstanceMaskRequest`, ~379 ms for a 640x480 photo in release), and Windows/Linux run U²-Net-p through the RTen engine OCR already uses (`screenx-vision::segment`), downloading `u2netp.onnx` (4.6 MB, pinned SHA-256) once into `<appdata>/models/cutout`. The mask is applied to alpha and the cutout is filed as `<stem> (cutout).png` with a history row and thumbnail; verified on Windows through the viewer with a 592x549 capture (77 % of sampled pixels transparent). Debug builds take ~40 s per cutout, release is far faster, so timing is measured in release. This supersedes the outline-core plan (D9) because outline-core 0.3 pulls ort/ndarray for the same job. History thumbnails are generated at save time (320 px long edge, Triangle resampling) into `<data>/thumbs` and rendered in the list over the asset protocol; older rows fall back to a kind icon.

**Status (2026-12-10):** M2 implemented. The editor window loads a capture (or its draft) from history, presents a Konva canvas with zoom/pan, and supports rectangle, ellipse, line, arrow, pen, highlighter, text, step badges, blur, pixelate, magnifier, crop, pasted images, node rotation and z-order, with undo/redo (200 steps), inspector sliders, autosaved drafts, and copy/save export as PNG, JPEG, or WebP. Export never goes through the canvas: the webview hands the annotation document and a transparent overlay PNG to Rust, which applies effects to the source pixels, composites annotations, crops, and encodes the file. Pins float any capture with copy, zoom, and close. Multi-select is in: shift-click or marquee selection, group drag with alignment guides, six-way alignment, group z-order and delete, arrow-key nudge (shift for 10 px), aspect-locked resizing for image nodes, and drag/transform gestures that commit as exactly one undo step. The header shows a redaction count for blur and pixelate regions, which remain Rust-only on export. The capture overlay itself carries a quick annotation surface: `A` turns the selection into a drawable surface (rect, arrow, pen, highlighter, text, step, blur, pixelate, colours, undo) and `Enter` commits the annotated pixels through the same Rust pass; `E` commits into the full editor. M2.1 adds group rotation from the inspector (−90°/−15°/+15°/+90°) and a freeform rotation handle above a multi-selection that rotates the group around its centre with Shift snapping to 15°, carrying each node's own rotation forward; a custom group-resize frame puts four corner handles around any multi-selection and scales every selected box about the opposite corner (Shift keeps proportions, with a 16 px minimum). Rotation pivots on each box's top-left so preview and export agree. The accessibility pass added ARIA toolbars and pressed states, `aria-keyshortcuts`, live regions for status and errors, and a keyboard operability e2e test for settings switches. Still open for M2.1: the multi-monitor/HiDPI matrix on real hardware, which is deliberately deferred until a second display is available.

**Status (2026-12-10):** M1 capture fast path implemented — capture hotkey (`Control+Alt+Command+3`), per-monitor frozen-frame overlay windows, region/window/monitor/fullscreen/last modes, 8-handle selection with snapping, loupe with color HUD, Enter/Esc, Rust-side crop, save, clipboard, history insert, toast, and live history refresh. Release build measures ~90 ms from capture trigger to overlay scheduled (debug ~600 ms after the fast-PNG switch), well inside the 250 ms budget; keyboard/mouse interaction was exercised manually with real selections. Still open for M1 sign-off: multi-monitor and HiDPI verification on a second display, and a clean-TCC pass of the new permissions step.

**Status (2026-12-10):** M0 scaffold landed — Tauri 2.13 shell with tray + single instance, settings store, monitor enumeration command, SQLite history with FTS5, Rust crates (core, capture, annotate, record, vision, store), React shell with history/settings pages and an IPC mock, CI workflow, `deny.toml`, toolchain pins. Remaining for M0 sign-off: interactive launch check and the Windows/Linux CI legs. Toolchain is stable 1.100.1: current Tauri plugins require 1.94, so the old 1.92 pin was raised rather than holding plugins back.

**Total to v0.1: ~31–41 working days (6–8 weeks).** Critical path: M1 → M2 → M3. M4 can start once M2's export pipeline is stable; M5 is not parallelizable.

**Sequencing rule:** build the _thin vertical slice_ on macOS first (hotkey → overlay → clipboard → toast) in M1's first 3 days, then port to Windows and Linux. Do not build the editor before the capture path feels instant.

**Per-milestone demo script:** (M1) capture a region from a fullscreen video and paste into Slack; (M2) redact a token, save, reopen from history, resume editing; (M3) record a 30 s clip with audio and trim it; (M4) screenshot a paragraph, OCR-copy, cut out a logo; (M5) install from the signed artifact on a clean VM.

---

## 10. Release engineering

- **Targets**: macOS `universal-apple-darwin` (13+), Windows `x86_64-pc-windows-msvc` (10 1903+), Linux `x86_64-unknown-linux-gnu` (glibc 2.39+) `.deb`/`.rpm`/AppImage. Linux ARM after beta.
- **Signing**: Apple Developer ID + notarization (hardened runtime; entitlements: screen capture is TCC, no special entitlement, but `com.apple.security.device.audio-input` for mic later); Windows Authenticode (EV or Azure Trusted Signing); Linux detached signatures on AppImage.
- **Sidecars**: `ffmpeg` (LGPL build), shipped per-target in `src-tauri/binaries/<target>/`; `tessdata` subset; model manifest only (weights downloaded on demand).
- **Update**: tauri-plugin-updater with signed `latest.json`; channel `stable` for v0.1; rollback = re-publish previous version + in-app notice.
- **Versioning**: semver; first release starts `0.1.0`; changelog generated from conventional commits.
- **Release checklist** (`docs/release.md`): clean VM install, permissions flow, capture/record/export smoke, artifact size, `cargo deny` + `pnpm licenses`, THIRD_PARTY.md updated, notarization stapled, updater end-to-end from `n-1`.
- **Telemetry**: none by default. Crash reports are local; opt-in upload later, documented, never includes image data or OCR text.

---

## 11. Licensing and clean-room compliance

**Our code**: dual MIT OR Apache-2.0, `LICENSE-MIT` + `LICENSE-APACHE`, DCO sign-off on commits.

**Clean-room rules** (enforced in review):

- No code, comments, string tables, icons, sounds, presets, default colors, or UI copy from any GPL/AGPL desktop capture suite. A GPL-3.0 suite was reviewed at the **feature level only**, from its public documentation and published feature list.
- No vendored binaries from that project. No screenshots of it in docs. No mention of provenance in the app, README, or UI (product requirement).
- Every dependency added requires: license verified, entry in `THIRD_PARTY.md`, `cargo deny` allowlist update if a new license family appears.
- Clean-room note: feature specs are written from observed _behavior_ and public docs, then implemented from scratch; the plan is the spec, not anyone's source.

**Allowlist** (`deny.toml`): MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0 (unmodified libs), Apache-2.0 WITH LLVM-exception. Deny: GPL-2.0/3.0, AGPL, SSPL, Commons-Clause. **LGPL-2.1+ allowed only for FFmpeg used as a dynamically linked system/sidecar binary**, with notices and relink instructions; never statically linked into `screenx`.

**FFmpeg**: build `--disable-gpl --disable-nonfree --disable-libx264 --enable-shared`; encode H.264 via `h264_videotoolbox` (macOS), `h264_mf` (Windows), `h264_vaapi`/`h264_nvenc` (Linux, at runtime), fallback `mpeg4` in MP4 for CPU-only Linux without hw encoders. Publish build config + LGPL notice + source offer.

**Models**: silueta/U²-Net/BiRefNet weights and tesseract `tessdata` each get a license entry and attribution; no redistribution of weights in the installer unless the license permits it (default: fetch on demand).

**Assets**: our icons are original (lucide-derived only where its ISC license permits, with notice); Inter (OFL-1.1) and JetBrains Mono (OFL-1.1) fonts are bundled with their license files.

**Checks in CI**: `cargo deny check licenses advisories bans sources`, `pnpm licenses list --json` parsed against the allowlist, a grep gate that fails on strings from a denylist of foreign project names/domains, and a manual sign-off in the release checklist.

---

## 12. Repo conventions and agent workflow

- **Branching**: trunk-based, short-lived branches, squash merge, conventional commits.
- **Rust**: `rustfmt` default, `clippy --all-targets -D warnings`, `thiserror` for library errors, `AppError` at the Tauri boundary, no `unwrap` outside tests and startup, `tracing` spans on every job.
- **TS**: strict + `noUncheckedIndexedAccess`, no `any` (use `unknown` + zod at boundaries), components one-per-file, hooks in `lib/`, no business logic in components that can live in `lib/`.
- **Styling**: tokens only (no raw hex in components), Tailwind utilities for layout, CSS vars for theme, no inline styles except dynamic geometry.
- **Docs**: `PLAN.md` is the source of truth for scope; `docs/adr/NNNN-*.md` for decisions that change the plan; `docs/qa.md`, `docs/release.md`.
- **PR gate**: typecheck, lint, fmt, unit tests, affected e2e, a11y check on changed UI, perf note for hot paths, screenshot for visible UI changes.
- **Agent workflow**: skills in `.skills/` (discovered via `.agents/skills`). Load `screenx-app` first for orientation; then the domain skill. Skills encode invariants and checklists, not tutorials.

---

## 13. Open decisions (defaults chosen; confirm before M1)

| #   | Decision                         | Default chosen                                                                  | Needs                  |
| --- | -------------------------------- | ------------------------------------------------------------------------------- | ---------------------- |
| D1  | Product name and bundle id       | "ScreenX", `app.screenx.desktop` (codename; trademark check before public beta) | User confirmation      |
| D2  | Min OS versions                  | macOS 13, Windows 10 1903, Ubuntu 24.04 (glibc 2.39)                            | Product call           |
| D3  | Recording format default         | MP4 / H.264, 30 fps, system audio on                                            | Product call           |
| D4  | GIF in P0                        | Yes, capped 10 s / 800 px                                                       | Product call           |
| D5  | Upload in v0.1                   | No (P1); settings entry hidden behind a flag                                    | Product call           |
| D6  | Telemetry                        | None; local logs only                                                           | Product call           |
| D7  | Wayland Tier-2 acceptance        | Accept degraded but documented                                                  | Product call           |
| D8  | Cross-platform pixel parity      | Rust effect pass now; deterministic renderer only if drift breaks support       | Engineering call at M2 |
| D9  | Background removal default model | U²-Net-p (4.6 MB) through RTen off macOS; Vision mask on macOS; silueta dropped | Engineering call at M4 |
| D10 | Editor font bundling             | Bundle Inter + JetBrains Mono subsets                                           | Engineering call at M0 |

---

## Appendix A — Dependency ledger (v0.1)

| Package                                                                                                                                                 | Version                  | License          | Role                         |
| ------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ | ---------------- | ---------------------------- |
| `tauri` / `@tauri-apps/api` / `@tauri-apps/cli`                                                                                                         | 2.13.0                   | Apache-2.0/MIT   | Shell                        |
| plugins (pinned): global-shortcut 2.4.1 · clipboard-manager 2.5.0 · notification 2.8.1 · single-instance 2.5.5 · dialog 2.8.4 · fs 2.7.1 · opener 2.7.3 |                          | Apache-2.0/MIT   | OS integration               |
| `xcap`                                                                                                                                                  | 0.9.11                   | Apache-2.0       | Stills                       |
| `pinray`                                                                                                                                                | 0.2.9                    | MIT              | Recording capture            |
| `ez-ffmpeg`                                                                                                                                             | 0.20.0                   | Apache-2.0       | Encoding (FFmpeg 7.1+, LGPL) |
| `image` / `imageproc` / `fast_image_resize`                                                                                                             | 0.25.10 / 0.27.0 / 6.2.0 | MIT/Apache-2.0   | Imaging                      |
| `photon-rs`                                                                                                                                             | 0.3.3                    | Apache-2.0       | Effects (P1)                 |
| `outline-core`                                                                                                                                          | 0.3.0                    | MIT              | Background removal           |
| `tesseract` / `ocrs`                                                                                                                                    | 0.15.2 / 0.14.0          | MIT / Apache-2.0 | OCR                          |
| `rxing`                                                                                                                                                 | 0.9.4                    | Apache-2.0       | QR                           |
| `rusqlite`                                                                                                                                              | 0.43.0                   | MIT              | History                      |
| `gif`                                                                                                                                                   | 0.14.2                   | MIT/Apache-2.0   | GIF                          |
| `arboard`                                                                                                                                               | 3.7.0                    | Apache-2.0/MIT   | Clipboard fallback           |
| `enigo`                                                                                                                                                 | 0.6.1                    | MIT              | Scroll capture (P1)          |
| react 19 / react-dom 19                                                                                                                                 | 19.x                     | MIT              | UI                           |
| vite 7 / typescript 5.9 / vitest 5 / playwright 1.65                                                                                                    |                          | MIT/Apache-2.0   | Tooling                      |
| tailwindcss 4 / @tailwindcss/vite                                                                                                                       | 4.3.5                    | MIT              | Styling                      |
| konva / react-konva                                                                                                                                     | 10.13.0 / 19.3.2         | MIT              | Canvas                       |
| zustand / immer                                                                                                                                         | 5.1.0 / 11.2.14          | MIT              | State                        |
| radix-ui primitives                                                                                                                                     | latest                   | MIT              | A11y                         |
| lucide-react                                                                                                                                            | 1.89.0                   | ISC              | Icons                        |
| @tanstack/react-virtual                                                                                                                                 | 3.14.32                  | MIT              | History grid                 |
| Inter / JetBrains Mono                                                                                                                                  | OFL-1.1                  | Fonts            |

## Appendix B — Keyboard map (editor, macOS; Ctrl on Win/Linux)

`V` select · `R` rect · `O` ellipse · `L` line · `A` arrow · `P` pen · `H` highlighter · `T` text · `N` step · `B` blur · `X` pixelate · `M` magnify · `C` crop · `I` insert image · `⌘Z`/`⌘⇧Z` undo/redo · `⌘C` copy · `⌘S` save · `⌘⇧E` export · `⌘A` select all · `⌫` delete · `0` fit · `1` 100 % · `+/−` zoom · `Space`+drag pan · `Esc` deselect/close · `⌘W` close window · `⌘Q` quit app.

## Appendix C — Glossary

**Frozen frame** — snapshot taken at hotkey time and displayed in the overlay; never a live mirror. **Tight bytes** — RGBA buffer with stride/padding removed. **CFR** — constant frame rate output derived from variable-rate capture. **Effect pass** — Rust-side application of blur/pixelate on source pixels during export. **Tier 2** — Wayland degraded capture path. **Doc** — the annotation document (§4.5). **Commit** — the pipeline that turns a selection into asset + history + actions.
