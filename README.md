# ScreenX

A fast, local-first screen capture, annotation, and recording app for macOS, Windows, and Linux.

Press one hotkey, drag a region, and it is on your clipboard. If you need more, annotate,
redact, pin, OCR, or record — without leaving the keyboard.

> **Status:** milestones M1 (capture fast path) and M2 (editor, history, pins) have landed. The
> capture hotkey opens a frozen-frame overlay; the selection is copied, saved to `Pictures/ScreenX`,
> indexed in history, and confirmed with a toast. The annotation editor opens from history or with
> `A` at capture time: shapes, arrows, pen, highlighter, text, steps, blur, pixelate, magnifier,
> crop, rotation, z-order, and pasted images on a Konva canvas, with drafts, undo/redo, and
> copy/save export through a deterministic Rust effect pass (PNG, JPEG, WebP). Multi-select works
> with shift-click or a marquee, drags snap to alignment guides, images keep their aspect on resize,
> and gestures commit as single undo steps. `P` floats the capture as a pin. Scope, architecture, UX,
> and milestones live in [PLAN.md](PLAN.md).

![Editor with annotations, redaction effects, and live inspector](docs/screenshots/editor.png)

## What it does

- **Capture** — region, window, monitor, fullscreen, or last region, from a frozen-frame overlay
  with a magnifier, dimension/color HUD, and snapping.
- **Annotate** — shapes, arrows, pen, highlighter, text, step numbers, blur/pixelate redaction,
  magnifier, crop, image insert. Copy, save, or export at source resolution.
- **Pin** — float a capture above other windows for reference.
- **Record** — region/window/monitor to MP4 with system audio, or short GIFs, with pause and trim.
- **Find again** — searchable local history, including text recognized from screenshots.
- **Tools** — background removal, OCR, QR scan/generate, color picker, resize/convert/thumbnail.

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
