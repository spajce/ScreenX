# ADR 0001 — Tauri v2 shell, Rust core, React UI

- **Status:** accepted
- **Date:** 2026-12-10
- **Owners:** app platform

## Context

The product needs an always-fast capture path (hotkey to clipboard), a canvas editor with
rotation, text, and layered annotations, a recorder, and native OS surfaces (tray, global hotkeys,
screen-recording permission). Three shells were realistic: Electron, native Rust UI frameworks, and
Tauri v2.

## Decision

Tauri v2 with a Rust core and a React + TypeScript webview UI.

- **Rust owns** capture, imaging, effects, encoding, storage, and OCR/QR. No pixels decoded or
  resized on the UI thread.
- **React owns** layout, editor interaction, and settings. The editor canvas is Konva; the
  annotation document is serialized to Rust and re-rendered there for export.
- **Binary over IPC is capped at 8 MB**; large frames travel by file path or the asset protocol.

## Consequences

- Two runtimes to keep in sync: every document field needs a Rust and a TS counterpart. The
  document schema is versioned and round-trip tested on both sides.
- System WebViews differ (WKWebView, WebView2, WebKitGTK). CSS filters cannot be trusted for
  exported blur/pixelate, hence the Rust effect pass.
- Binary size is ~12–18 MB + sidecars, far below Electron, and the capture path starts without a
  second process boot.
- Rust MSRV is pinned at 1.92 because Tauri 2.13 requires it; plugin minors that bump MSRV are
  held back explicitly (`tauri-plugin-dialog =2.8.4`, `tauri-plugin-fs =2.7.1`).

## Alternatives considered

| Option | Why not |
|---|---|
| Electron + native helpers | Second runtime boot on the hot path; ~100 MB baseline; capture helpers still native |
| Flutter | Weak multi-window and tray story on desktop; editor text/IME friction |
| egui / iced / Slint | Fast, but no mature rich-text editing, IME, or accessibility; design iteration cost |
| Swift/WinUI/WPF per OS | Three codebases; no shared annotation engine |

## Revisit if

- WebView cold start exceeds the timing budget in PLAN.md §5.2 on any target OS.
- Konva cannot hold 60 fps with 200+ nodes after one profiling pass.
- Linux WebKitGTK blocks a required platform feature that has no Rust-side workaround.
