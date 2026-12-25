# ScreenX

A fast, local-first screen capture, annotation, and recording app for macOS, Windows, and Linux.

Press one hotkey, drag a region, and it is on your clipboard. If you need more, annotate,
redact, pin, OCR, or record — without leaving the keyboard.

> **Status:** milestones M1 (capture fast path), M2 (editor, history, pins), and M3 (GPU
> recording) have landed. The
> capture hotkey opens a frozen-frame overlay; the selection is copied, saved to `Pictures/ScreenX`,
> indexed in history, and confirmed with a toast. `A` inside the overlay annotates the selection in
> place — shapes, arrows, pen, highlighter, text, steps, blur, pixelate — and `Enter` captures the
> annotated pixels; `E` hands the capture to the full editor for magnifier, crop, rotation, z-order,
> pasted images, drafts, undo/redo, and copy/save export through a deterministic Rust effect pass
> (PNG, JPEG, WebP). The editor also opens from history. Multi-select works
> with shift-click or a marquee, drags snap to alignment guides, images keep their aspect on resize,
> selections rotate from the inspector or a freeform handle, group resize handles scale a
> multi-selection in place, keyboard focus rings everywhere, and gestures commit as single undo
> steps. `P` floats the capture as a pin. `⌃⌥⌘4` records a region — or a whole display or single
> window (followed while it moves) from the record bar — to MP4 with the hardware H.264
> encoder (up to 5 minutes) or an animated GIF (up to 10 seconds, 800 px), both with a
> pause/stop/cancel HUD, and files the clip in history. Scope, architecture, UX,
> and milestones live in [PLAN.md](PLAN.md).

![Editor with annotations, redaction effects, and live inspector](docs/screenshots/editor.png)

![Tools with the QR generator and scanner](docs/screenshots/tools.png)

![Annotating inside the frozen capture overlay before committing](docs/screenshots/overlay-annotate.png)

![Record bar with MP4/GIF, system audio, and camera bubble](docs/screenshots/record-bar.png)

![Window picker listing capturable windows](docs/screenshots/window-picker.png)

![Recorder HUD with elapsed time, frame count, pause, stop, and cancel](docs/screenshots/recorder.png)

![Trim window with a span preview and copy-only save](docs/screenshots/trim.png)

## What it does

- **Capture** — region, window, monitor, fullscreen, or last region, from a frozen-frame overlay
  with a magnifier, dimension/color HUD, snapping, and a quick annotation surface (`A`).
- **Annotate** — draw on the selection before it is captured, then refine in the full editor:
  shapes, arrows, pen, highlighter, text, step numbers, blur/pixelate redaction, magnifier, crop,
  image insert. Copy, save, or export at source resolution.
- **Pin** — float a capture above other windows for reference.
- **Record** — a region or a whole display to MP4 through the platform hardware encoder
  (VideoToolbox today, up to 5 minutes) with system audio and an optional camera bubble, or an
  animated GIF (≤ 10 s, 800 px) as an explicit option, with a
  pause/stop/cancel HUD and history integration.
- **Find again** — searchable local history with an in-app viewer (image zoom/pan, video and GIF
  playback, trim recordings, Copy path, annotate, pin).
- **Tools** — read text from captures (on-device OCR, models download once), generate and scan QR
  codes, export resized or re-encoded copies (PNG, JPEG, WebP), and cut the subject out of a photo
  with a transparent background (macOS Vision, no model download). History rows show real
  thumbnails, and the overlay color picker (`C`) copies the sampled hex.

Local-first by design: no account, no telemetry, and no network access unless you explicitly
download a model, check for updates, or configure an upload destination.

## Stack

Tauri v2 · Rust (capture, imaging, encoding) · React 19 + TypeScript + Vite · Tailwind CSS v4 ·
Konva (editor canvas) · SQLite (history).

## Repository layout

```
PLAN.md            product & engineering plan (start here)
AGENTS.md          working agreement for contributors and agents
.skills/           task-specific workflows (loaded on demand by agents)
.agents/skills     symlink so agents discover .skills/
crates/            Rust workspace: core, capture, annotate, record, vision, store
src-tauri/         Tauri shell: windows, tray, hotkeys, commands
src/               React UI: history, settings, and the shared component kit
docs/              QA matrix, release notes, decision records
app-icon.png       source for the generated icon set (`pnpm tauri icon app-icon.png`)
app-icon-macos.png full-bleed source for the macOS Dock set in `src-tauri/icons/macos/`
tray-icon-macos.svg  source for the 44 px macOS menu-bar template (`src-tauri/icons/tray-icon-macos.png`)
```

## Development

Prerequisites and platform setup are documented in [AGENTS.md](AGENTS.md#toolchain).

```bash
pnpm install
pnpm tauri dev        # run the desktop app
pnpm dev:web          # UI in a browser against the IPC mock

pnpm lint && pnpm typecheck && pnpm test
pnpm exec playwright install chromium && pnpm test:e2e
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Contributing

Read [PLAN.md](PLAN.md) for scope and invariants, then the relevant skill in
[.skills/](.skills/) before changing an area. Keep pull requests small; include a test for every
capture/export behavior you touch.

## License

MIT OR Apache-2.0. Third-party notices live in `THIRD_PARTY.md`; the dependency allowlist is
`deny.toml`.
