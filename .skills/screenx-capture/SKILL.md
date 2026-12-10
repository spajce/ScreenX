---
name: screenx-capture
description: Use when working on screen capture, the frozen-frame overlay, region/window/monitor selection, multi-monitor or HiDPI coordinates, capture permissions, or global hotkeys in ScreenX. Covers the fast path invariants, coordinate math, overlay lifecycle, and the platform degradation tiers.
---

# Capture and overlay

The capture path is the product. Treat every millisecond and every pixel as user-visible.

## Invariants

1. **Frozen frame.** At hotkey time, grab every monitor once. The overlay shows those bitmaps.
   Never mirror live video underneath (privacy burn-in, permission prompts, flicker).
2. **Commit crops the snapshot.** No second capture on Enter/release. Re-grabbing is a bug.
3. **Physical pixels in the core.** The overlay UI works in CSS px; conversion to global physical
   px happens once, at the boundary. Never mix units in one struct.
4. **One monitor per selection.** A selection lives inside one monitor's bounds; cross-monitor
   rects are a P1 experiment, not a default.
5. **No blocking work on the main thread.** Parallel grabs happen on `capture-pool`; overlay
   windows are created and shown from Rust.
6. **Cancel is total.** Esc/right-click hides overlays, drops buffers, and restores focus to the
   app that owned it. No orphan windows after 50 captures.
7. **Overlay annotations share the editor model.** Annotating before commit builds the same
   `EditorDocument` in display coordinates, scales it to physical pixels once, and lets the Rust
   effect pass apply blur/pixelate. Never paint redaction on the overlay canvas.

## Coordinate model

```
global_physical = monitor.origin_physical + local_logical * monitor.scale_factor
local_logical   = (global_physical - monitor.origin_physical) / monitor.scale_factor
```

- Snapshot size in pixels = `monitor.size_physical` (`xcap` returns physical monitor dimensions).
- WebView `devicePixelRatio` must equal `monitor.scale_factor`; assert once at overlay mount and
  log a mismatch (fractional scaling on Windows can differ).
- Crop the snapshot with **integer** physical coordinates: `rect = round(a)..round(b)`, clamp to
  snapshot bounds, then normalize (swap if inverted).
- macOS: backing scale is 2 on Retina, but "More Space" modes still report integer backing scale
  with a scaled logical size — never assume `pixels == points × 2`.
- Windows: per-monitor DPI v2; monitors can have negative origins and different scales; use
  `PhysicalRect` for everything crossing monitors.
- Linux X11: scale comes from Xft/DPI settings and may be 1 on HiDPI — detect from the actual
  snapshot size, not from config.

## Overlay lifecycle

1. **Prewarm** hidden overlay windows at startup and on `monitors://changed` (topology, scale,
   resolution). Recreating a 4K window costs more than showing a hidden one.
2. `screenx_capture::CaptureSession::begin(mode)` → parallel grabs → `MonitorModel`.
3. Show one overlay per monitor; set `always_on_top`, `decorations:false`, `skip_taskbar`,
   `focus:true`, and size/position from physical bounds. Order them so the cursor's monitor is
   topmost.
4. UI loads the snapshot through the asset protocol (`convertFileSrc`), not base64.
5. On commit: hide overlays **before** the async commit finishes, so the desktop is live again.
6. On cancel: hide, clear selection state, restore previous app focus (`NSApp`/SetForegroundWindow).
7. On errors: emit `CAPTURE_PERMISSION_DENIED` (route to the permission wizard) or
   `CAPTURE_GRAB_FAILED` (toast + retry).

Never create overlay windows lazily inside the hotkey handler — that is where the 200 ms goes.

## Selection behaviors (UI layer)

- Dim: `rgba(0,0,0,0.45)`; the selection is a hole showing the snapshot at full brightness.
- Handles: 8 resize + drag inside; min size 2×2 physical px; hit slop 8 CSS px.
- Snapping: window frames (`xcap::Window` bounds), monitor edges/centers, previous selection;
  threshold 6 CSS px; `Shift` disables; `Alt`-drag centers.
- Keyboard: arrows nudge 1 px, `Shift+arrows` 10 px, `⌘/Ctrl+arrows` resize, `Tab` to toolbar,
  `A` annotate in place, `E` commit into the editor, `P` commit as a pin, `Enter` commit, `Esc`
  cancel (or leave annotation mode), `1–5` switch mode, `C` copy color under cursor.
- Loupe: 148×100 at 6× (8× above 2× scale), offset 24 px, flips at edges; sample the snapshot,
  not a live grab; caption `X, Y · #RRGGBB`.
- HUD: `W × H` + `@Nx` in mono; accent when snapped; never overlap the selection handles.

## Modes

`Region` (drag), `Window` (hover-pick from enumerated windows; click to select), `Monitor`
(hover highlights a monitor; click), `Fullscreen` (skip overlay, capture immediately), `LastRegion`
(reuse the last committed rect if its monitor still matches).

Window picker: draw outlines over the *snapshot* (no re-grab), use z-order to prefer the topmost
window under the cursor, and exclude our own windows and the overlay itself.

## Permissions and hotkeys

- **macOS**: Screen Recording is TCC-granted per binary path. After granting, the app must
  restart; the wizard must say so. Unbundled `tauri dev` binaries get fresh prompts per build —
  document the workaround (grant, rebuild, re-grant) so devs do not chase ghosts. Accessibility
  is only needed for P1 scroll capture.
- **Windows**: no capture permission; WebView2 runtime must be present (installer handles it).
  `PrintScreen` is claimed by the Snipping Tool on Win11 — if registration fails, surface the
  conflict card, never silently rebind.
- **Linux X11**: key may be grabbed by the DE; registration failure is normal, explain it.
- **Linux Wayland**: no global window placement → Tier 2 (see below). Requires the
  `GlobalShortcuts`/`Screenshot` portals.
- Detect hotkey registration failure at startup **and** on settings change; report the exact chord
  and a one-click alternatives list.

## Degradation tiers

| Tier | Platforms | Behavior |
|---|---|---|
| 1 | macOS, Windows, X11 | Full overlay UX, region/window/monitor, pins, always-on-top |
| 2 | Wayland | Portal picker or full-screen grab → in-app crop; no floating overlay; recording via ScreenCast portal only |

Detect with `XDG_SESSION_TYPE`/`WAYLAND_DISPLAY` and a capability probe. Do not fake Tier 1 on
Tier 2, and do not block startup when the portal is missing — show the explainer once.

## Adding a capture mode

1. Add the variant to `CaptureMode` in `screenx-capture` with its default selection strategy.
2. Extend the state machine (`Idle → Snapshotting → Selecting → Committing`) — no new states
   unless truly needed; reuse `Selecting` with a different hit-test.
3. Implement the hit-test/commit in the crate (pure function over `MonitorModel` + snapshots).
4. Expose via command + binding; wire the tray item and a hotkey slot (defaults table in
   `PLAN.md` §5.9 — do not invent a chord that shadows an OS binding).
5. Overlay UI: mode switch key, cursor, HUD affordance, cancel path.
6. Tests: unit (hit-test geometry, clamping, negative origins), integration (snapshot fixture),
   manual (mixed DPI, monitor unplug).
7. Update `PLAN.md` §5.3 and the shortcuts appendix if behavior changed.

## Test checklist (run before claiming capture works)

- [ ] 1 monitor 1×; 1 monitor 2×; two monitors with different scales; monitor to the left (negative origin).
- [ ] Selection crossing a monitor boundary is clamped or rejected predictably.
- [ ] Region 1×1 min size, full-screen region, region wider than 8192 px.
- [ ] Window picker over a fullscreen video, an RTL app, and a window that disappears mid-drag.
- [ ] Esc during drag, Esc after commit starts, right-click during drag.
- [ ] Monitor unplugged while overlay is open (no panic, overlays rebuilt).
- [ ] Sleep/wake, then hotkey: still instant.
- [ ] 50 captures in a row: window count stable, RSS stable, no hotkey re-registration.
- [ ] Permission revoked mid-session: clear error, wizard opens.

## Debug aids

`SCREENX_DEBUG_CAPTURE=1` dumps snapshots + `monitors.json` into `appdata/logs/capture-<ts>/`.
Span names for perf traces: `capture.grab`, `capture.overlay.paint`, `capture.commit.crop`,
`capture.commit.copy`.
