use serde::Serialize;
use xcap::Window;

use screenx_core::{Result, ScreenxError};

use crate::grab::RasterImage;

use crate::monitor::native_to_logical;

/// A visible window, in desktop logical units, with its stacking order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub id: u32,
    pub pid: u32,
    pub app_name: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Higher means closer to the front.
    pub z: i32,
}

fn capture_error(error: impl std::fmt::Display) -> ScreenxError {
    ScreenxError::Capture(error.to_string())
}

/// Desktop shell surfaces that xcap lists as ordinary top-level windows.
///
/// macOS puts the Dock, menu bar and notification widgets in the normal
/// window list. The Dock's window spans the whole display and sits above every
/// app, so picking by topmost z would always select the Dock instead of the
/// window under the pointer. These are chrome, never capture targets.
fn is_system_shell_window(app_name: &str, title: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        matches!(app_name, "Window Server" | "Dock" | "Notification Center")
            || title.starts_with("Menubar")
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app_name, title);
        false
    }
}

/// Every capturable window except the caller's own process.
pub fn list_windows(exclude_pid: u32) -> Result<Vec<WindowInfo>> {
    let windows = Window::all().map_err(capture_error)?;
    let mut result = Vec::with_capacity(windows.len());

    for window in windows {
        let pid = match window.pid() {
            Ok(pid) => pid,
            Err(_) => continue,
        };
        if pid == exclude_pid {
            continue;
        }

        let minimized = window.is_minimized().unwrap_or(false);
        let (Ok(x), Ok(y), Ok(width), Ok(height)) =
            (window.x(), window.y(), window.width(), window.height())
        else {
            continue;
        };
        if minimized || width < 2 || height < 2 {
            continue;
        }

        let app_name = window.app_name().unwrap_or_default();
        let title = window.title().unwrap_or_default();
        if is_system_shell_window(&app_name, &title) {
            continue;
        }

        let scale = window_scale(x, y, width, height);
        let (x, y, width, height) =
            native_to_logical(x, y, width, height, scale, cfg!(target_os = "macos"));

        result.push(WindowInfo {
            id: window.id().unwrap_or_default(),
            pid,
            app_name,
            title,
            x,
            y,
            width,
            height,
            z: window.z().unwrap_or_default(),
        });
    }

    tracing::debug!(count = result.len(), "windows enumerated");
    Ok(result)
}

#[cfg(target_os = "macos")]
fn window_scale(_x: i32, _y: i32, _width: u32, _height: u32) -> f32 {
    1.0
}

#[cfg(not(target_os = "macos"))]
fn window_scale(x: i32, y: i32, width: u32, height: u32) -> f32 {
    let center_x = x.saturating_add((width / 2) as i32);
    let center_y = y.saturating_add((height / 2) as i32);
    xcap::Monitor::from_point(center_x, center_y)
        .and_then(|monitor| monitor.scale_factor())
        .unwrap_or(1.0)
}

/// Grabs the current pixels of a single window, at physical resolution.
///
/// Fails with [`ScreenxError::NotFound`] when the window is gone, which the
/// recorder treats as "stop recording, the window closed".
pub fn capture_window(window_id: u32) -> Result<RasterImage> {
    WindowGrabber::new(window_id)?.grab()
}

/// A reused window handle for recording, so a capture loop does not list every
/// window on the system for each frame.
pub struct WindowGrabber {
    window: Window,
}

impl WindowGrabber {
    pub fn new(window_id: u32) -> Result<Self> {
        let windows = xcap::Window::all()
            .map_err(|error| ScreenxError::Capture(format!("window list failed: {error}")))?;

        let window = windows
            .into_iter()
            .find(|window| window.id().is_ok_and(|id| id == window_id))
            .ok_or(ScreenxError::NotFound)?;
        Ok(Self { window })
    }

    pub fn grab(&self) -> Result<RasterImage> {
        let image = self
            .window
            .capture_image()
            .map_err(|error| ScreenxError::Capture(format!("window capture failed: {error}")))?;

        RasterImage::new(image.width(), image.height(), image.into_raw())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_chrome_is_not_a_capture_target() {
        let macos_only = [
            ("Window Server", "Menubar"),
            ("Dock", "Dock"),
            ("Notification Center", "Month"),
        ];
        for (app_name, title) in macos_only {
            assert_eq!(
                is_system_shell_window(app_name, title),
                cfg!(target_os = "macos"),
                "{app_name} / {title}"
            );
        }
    }

    #[test]
    fn regular_apps_stay_capturable() {
        for (app_name, title) in [
            ("Finder", "Downloads"),
            ("Terminal", "unknown1 — screenx"),
            ("Code", "ScreenX"),
            ("System Settings", "Screen & System Audio Recording"),
            ("DeepSeek Harness", "ScreenX"),
        ] {
            assert!(
                !is_system_shell_window(app_name, title),
                "{app_name} / {title}"
            );
        }
    }
}
