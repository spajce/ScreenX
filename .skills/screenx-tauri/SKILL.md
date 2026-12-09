---
name: screenx-tauri
description: Use when adding Tauri commands, events, windows, tray items, capabilities, or plugins in ScreenX, or when debugging IPC payloads, window lifecycle, focus handoff, or packaging configuration. Covers the boundary rules between Rust, the webview, and the OS.
---

# Tauri boundary

Tauri is glue. If a command grows past argument validation and one call into a crate, the logic is
in the wrong place.

## Commands

```rust
#[tauri::command]
async fn capture_begin(
    state: State<'_, AppState>,
    mode: CaptureMode,
) -> Result<CaptureHandle, AppError> { … }
```

- Naming: `<domain>_<verb>` — `capture_begin`, `editor_export`, `history_query`, `rec_start`,
  `tool_ocr`, `win_close`.
- Always `Result<T, AppError>`; `AppError { code, message, detail, retriable }` (serde camelCase).
  Codes are stable strings the UI maps to copy; never surface `Display` of a Rust error.
- Return immediately for long jobs: `{ jobId }` + `job://<id>` events; add `job_cancel`.
- Validate sizes/counts at the boundary (max rect, max quality, allowed formats) — the UI is not a
  trust boundary for file paths either.
- Register in `src-tauri/src/lib.rs` in the domain list; keep the list alphabetical per domain.
- Async commands must not block: use `spawn_blocking` for decode/encode/IO, or push to a worker.

## State

- One `AppState` in Tauri managed state: settings (RwLock), store handle, services (capture,
  record, vision), job registry, monitor model cache.
- No `static mut`, no `lazy_static` globals for mutable state; no locking across `.await`.
- Initialization order: paths → settings → logging → store → tray → hotkeys → windows. Failures
  before the tray are fatal with a clear dialog; after the tray, degrade.

## Windows

| Label | Kind | Config highlights |
|---|---|---|
| `overlay-<monitorId>` | prewarmed, borderless | always-on-top, skip-taskbar, focus, full monitor bounds (physical) |
| `editor` | singleton, lazy, hidden on close | min 960×640 |
| `history` | singleton, lazy | 1200×760 |
| `pin-<id>` | per pin | always-on-top, borderless, resizable, no shadow |
| `rec-hud` | per recording | borderless, click-through except controls |
| `rec-preview` | per recording | player + trim |
| `settings` | singleton, lazy | 900×680 |

Rules:

- Build windows from Rust only. Never create app windows from JS at startup.
- Reuse labels (`get_webview_window`), never duplicate an editor/history/settings instance.
- Physical bounds for monitor-sized windows; logical for user-resizable ones.
- Restore focus to the previously active app after overlay/editor close.
- On `monitors://changed`, destroy and rebuild overlay windows; keep editor/pins on the nearest
  monitor (or clamp into the visible area).
- `visible_on_all_workspaces` for pins/overlays; `skip_taskbar` everywhere except main windows.

## Capabilities and security

- One capability file per window family under `src-tauri/capabilities/`; least privilege:
  `main` (fs/dialog/clipboard/notification/updater/opener), `overlay-*` (clipboard only),
  `pin-*` (none), `rec-*` (dialog/opener).
- No `shell` plugin. No `http` plugin. No remote origins.
- CSP (`PLAN.md` §4.8) must allow `asset:` and `http://asset.localhost` for images, and nothing
  remote. Dev enables `devtools`; release disables it.
- Register only the protocol/asset scopes the UI actually needs (captures + thumbs dirs).
- Treat every path from the frontend as untrusted: canonicalize, then verify it is inside appdata
  (or the user's chosen save dir for writes).

## Payloads

- `asset:` protocol (`convertFileSrc`) for images in the UI; `tauri::ipc::Response` for small bytes;
  temp-file handoff for exports and recordings.
- Rule of thumb: > 8 MB never inline; > 64 KB never per-frame.
- Events are for state changes (`capture://phase`, `record://state`, `job://<id>`) and are
  idempotent for listeners; emit after the state is committed, not before.
- Cancel: a job checks a `CancellationToken` at chunk boundaries and cleans temp files on cancel.

## Tray, menu, lifecycle

- Tray menu mirrors `PLAN.md` §5.9; recent captures read from the store (limit 5).
- Single-instance plugin: a second launch focuses history (or runs the requested action).
- macOS: `ActivationPolicy` — hide the dock icon when no normal window is visible, restore on show
  (tray-only utility behavior); keep the app menu minimal and role-correct (Settings…, Hide, Quit).
- Launch at login: `tauri-plugin-autostart` or platform-specific (`SMAppService`, registry,
  `~/.config/autostart`); verify the checkbox reflects real OS state, not app state.
- Quit behavior: closing editor/history hides windows; quitting stops any recording first with a
  single inline prompt.

## Config essentials (`tauri.conf.json`)

`productName: ScreenX`, `identifier: app.screenx.desktop`, `bundle.targets` per OS,
`bundle.macOS.minimumSystemVersion: "13.0"`, `windows[0]` hidden until ready, `app.security.csp`,
`app.withGlobalTauri: false`, updater endpoints + pubkey, `plugins` config for shortcut/clipboard.
`frontendDist: "../dist"`, `devUrl: "http://localhost:1420"`, `beforeDevCommand: "pnpm dev:web"`.

## Pitfalls

- Forgetting to add a command to `invoke_handler` → runtime "not found" only in that window.
- Capability mismatch looks like a generic IPC error; check the window label's capability file first.
- Creating a 4K window with `visible:true` then resizing → visible jump; size before show.
- HMR reloads the webview and loses in-memory doc state; persist drafts or accept it in dev only.
- Blocking the main thread with FFmpeg/dialog open → tray unresponsive, hotkey misses.
- `std::process::Command` on the main thread on Windows can hang; use async + job.
- Using `unwrap` in a command thread kills the whole app; map to `AppError`.

## Adding a command (checklist)

- [ ] Logic implemented in the owning crate with tests.
- [ ] Thin `#[tauri::command]` with validated args, stable error codes.
- [ ] Registered; capability allows it only where needed.
- [ ] Bindings regenerated; UI uses typed wrapper, not raw `invoke` strings.
- [ ] Loading/error/cancel path in the UI.
- [ ] `PLAN.md` updated if the IPC surface changed materially.
