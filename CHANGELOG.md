# Changelog

## 0.2.4-rc.1 (release candidate) - 2026-12-25

### Fixed

- The macOS capture and recording overlay now sits above the menu bar and Dock, so a selection can
  include system chrome instead of live system windows covering the frozen frame.
- The macOS menu bar now shows a monochrome ScreenX glyph that follows the system's light and
  dark appearance instead of the app icon, which was hard to read against the menu bar.
- On recent macOS releases, the Dock no longer frames the ScreenX icon with a pale backing plate;
  the icon now fills its tile like the neighbouring apps.

## 0.2.3 (alpha) - 2026-12-15

### Fixed

- The recording-area guide now sits exactly over the dragged region on Retina and
  other scaled displays. The guide was positioned from physical pixels as if they
  were logical points, so on a 2x display it appeared at twice the offset and size.

## 0.2.2 (alpha) - 2026-12-15

### Fixed

- Region recordings on macOS now capture exactly the dragged selection. ScreenCaptureKit
  expects its source rectangle in logical points, so passing the Retina pixel crop there
  selected a shifted area; the full display frame is now cropped by the recorder instead.

## 0.2.1 (alpha) - 2026-12-14

### Fixed

- Recording now fails with an actionable permission error instead of silence when
  Screen Recording is off, and every capture entry point asks macOS for access first.
- Tray recording and window-picker failures are shown in the main window instead of
  being written only to the log.
- The title bar has a visible Record button next to Capture.

## 0.2.0 (alpha) - 2026-12-14

### Added

- First-run setup for screen recording access, launch at login, and global shortcuts.
- In-app hotkey recorder with modifier support, duplicate-binding detection, and conflict recovery.
- Screen Recording and Launch at Login controls in Settings, including a shortcut to macOS Privacy settings.
- Platform-neutral copy on shared capture and recording surfaces.

### Fixed

- Recorder HUD and frame overlays stay out of macOS ScreenCaptureKit recordings.
- The HUD, recording frame, and pins no longer take focus from the app being recorded.
- The recording HUD is wide enough to show capture formats without truncation.
- Onboarding no longer dead-ends when the initial permission check fails.
- The global shortcut banner clears after Settings saves a working shortcut.
- Recorder HUD focus, frameless window focus, and pinned captures above full-screen spaces on macOS.
- Title-bar content clears the macOS traffic lights.

### Notes

- macOS arm64 alpha build for local QA. Windows and Linux packaging, universal binaries,
  and the full release matrix are not part of this cut.
