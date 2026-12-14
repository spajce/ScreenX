# Manual QA matrix

Run before tagging a release build, on each target OS. Automated coverage lives in
`cargo test`, `pnpm test`, and (from M2) golden export tests; this file covers what only hands and
eyes can check.

## Capture (M1)

| # | Steps | Expected |
|---|---|---|
| 1 | Hotkey on the primary display, select ~400×300, Enter | Image on clipboard matches the selected area pixel-for-pixel; no re-grab flicker |
| 2 | Repeat with Escape | Overlay closes; no history entry; screen unchanged |
| 3 | Select with a reverse drag (bottom-right to top-left) | Same rect, correct orientation |
| 4 | Multi-monitor, mixed DPI (Retina + 1×) | Selection stays under the cursor; exported size = physical pixels of the selected region |
| 5 | Monitor arranged above/left of primary (negative coordinates) | Overlay covers the right monitor; no off-by-offset crop |
| 6 | Cursor at a window edge during drag | Snap indicator appears at 6 px; snapped rect matches the edge |
| 7 | Hold during selection and type dims in the HUD | Exact size applied |
| 8 | Run 50 captures in a row | No leaked overlay windows; memory stable |
| 9 | Deny screen-recording permission, then capture | Onboarding names the setting, offers Request access and Open System Settings; after enabling and restarting, Check again reports On |
| 10 | Hotkey while another app is fullscreen | Overlay appears above it; Space-to-toggle excluded from typing |
| 11 | Delete `settings.json`, launch, then choose Skip setup | Onboarding appears once; History follows the skip; relaunch does not show it again |
| 12 | Toggle Launch at login on, then off | Login item appears, starts the app at login, and is removed on toggle-off |
| 13 | Set the same chord for Region and Record | Banner and both settings rows name the chord and say it is unbound; change one to a free chord and the warning clears without restart |
| 14 | In the hotkey field, press a bare key or Escape | Inline error/help appears; the saved shortcut is unchanged |

## Editor (M2)

| # | Steps | Expected |
|---|---|---|
| 1 | Add every P0 tool, reorder layers, undo/redo 200 steps | State returns exactly; no drift |
| 2 | Blur a token, export PNG | Blurred region contains no recoverable text (zoom 800%) |
| 3 | Pixelate at minimum block size | Fully opaque; no partial pixels of the source text |
| 4 | Rotate text, export | Glyphs match the on-canvas preview within 1 px |
| 5 | Crop, then add a mark, then export | Export matches the cropped canvas, not the original |
| 6 | Export at 2×, 1×, and a scaled-down size | Text and strokes stay crisp; no coordinate jump |
| 7 | Quit with unsaved edits | Draft restores on next open with the same document |

## Recording (M3)

| # | Steps | Expected |
|---|---|---|
| 1 | 5 min, 1080p30, system audio | A/V drift ≤ 40 ms; plays in QuickTime, VLC, Chrome |
| 2 | Pause/resume three times | One file; no gap artifacts beyond the paused span |
| 3 | Stop at exactly 10 s in GIF mode | ≤ 10 s GIF, ≤ 800 px long edge, loops in a browser |
| 4 | Display sleep mid-recording | Recording stops cleanly; partial file is playable |
| 5 | With Screen Recording off, click Record in the title bar | macOS asks for access (or the main window explains how to enable it); no empty HUD or silent failure |
| 6 | With Screen Recording on, use Record, tray Record monitor, and tray Record window | Each starts a clip and appears in History |

## Tools (M4)

| # | Steps | Expected |
|---|---|---|
| 1 | OCR a dense paragraph | CER ≤ 2 % against the fixture; copy preserves line structure |
| 2 | QR scan and regenerate | Round-trip payload identical |
| 3 | Background removal on a logo | Transparent PNG with no halo at 50 % zoom |
| 4 | First-use model download, then offline | Works offline after the first download completes |

## Release (M5)

- Install from the signed artifact on a clean OS install or VM; first run asks for only the
  permissions it uses.
- Upgrade over the previous version: settings, history, and drafts survive.
- Uninstall leaves no launch agents behind.
- No network calls observed on a packet capture during normal capture/export.
