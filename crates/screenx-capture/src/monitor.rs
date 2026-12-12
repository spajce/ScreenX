use serde::{Deserialize, Serialize};
use xcap::Monitor;

use screenx_core::{Rect, Result, ScreenxError};

/// A display, in **desktop logical units** — the same space the window manager
/// and Tauri use for placement.
///
/// The physical resolution is not known until a frame is grabbed: macOS's
/// "More Space" modes and fractional Windows scaling mean `width × scale_factor`
/// is not reliable. Use [`crate::MonitorFrame`] for pixel-space math.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn bounds(&self) -> Rect {
        Rect::new(self.x, self.y, self.width, self.height)
    }
}

fn capture_error(error: impl std::fmt::Display) -> ScreenxError {
    ScreenxError::Capture(error.to_string())
}

/// xcap reports logical points on macOS but physical pixels elsewhere; the
/// overlay and Tauri need logical units on every platform.
pub(crate) fn native_to_logical(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f32,
    native_is_logical: bool,
) -> (i32, i32, u32, u32) {
    if native_is_logical || scale <= 0.0 {
        return (x, y, width, height);
    }
    let scale = f64::from(scale);
    let scaled = |value: i32| (f64::from(value) / scale).round() as i32;
    let scaled_size = |value: u32| (f64::from(value) / scale).round().max(1.0) as u32;
    (
        scaled(x),
        scaled(y),
        scaled_size(width),
        scaled_size(height),
    )
}

#[cfg(target_os = "macos")]
const NATIVE_IS_LOGICAL: bool = true;
#[cfg(not(target_os = "macos"))]
const NATIVE_IS_LOGICAL: bool = false;

/// The display backend can name the wrong screen as primary on Windows. The
/// primary display is the one anchored at the desktop origin, so prefer that
/// anchor whenever a display sits there.
#[cfg(windows)]
fn anchor_primary(monitors: &mut [MonitorInfo]) {
    if monitors
        .iter()
        .any(|monitor| monitor.x == 0 && monitor.y == 0)
    {
        for monitor in monitors.iter_mut() {
            monitor.is_primary = monitor.x == 0 && monitor.y == 0;
        }
    }
}

#[cfg(not(windows))]
fn anchor_primary(_monitors: &mut [MonitorInfo]) {}

pub fn list_monitors() -> Result<Vec<MonitorInfo>> {
    let monitors = Monitor::all().map_err(capture_error)?;
    let mut result = Vec::with_capacity(monitors.len());

    for monitor in monitors {
        let scale = monitor.scale_factor().map_err(capture_error)?;
        let (x, y, width, height) = native_to_logical(
            monitor.x().map_err(capture_error)?,
            monitor.y().map_err(capture_error)?,
            monitor.width().map_err(capture_error)?,
            monitor.height().map_err(capture_error)?,
            scale,
            NATIVE_IS_LOGICAL,
        );

        result.push(MonitorInfo {
            id: monitor.id().map_err(capture_error)?,
            name: monitor.name().map_err(capture_error)?,
            x,
            y,
            width,
            height,
            scale_factor: scale,
            is_primary: monitor.is_primary().map_err(capture_error)?,
        });
    }

    anchor_primary(&mut result);
    // Stable order: primary first, then by position.
    result.sort_by_key(|monitor| (!monitor.is_primary, monitor.x, monitor.y));
    tracing::debug!(count = result.len(), "monitors enumerated");
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::native_to_logical;

    #[test]
    fn native_logical_bounds_pass_through() {
        assert_eq!(
            native_to_logical(10, 20, 800, 600, 2.0, true),
            (10, 20, 800, 600)
        );
    }

    #[test]
    fn native_physical_bounds_are_divided() {
        assert_eq!(
            native_to_logical(0, 0, 3024, 1964, 2.0, false),
            (0, 0, 1512, 982)
        );
        assert_eq!(
            native_to_logical(-2560, 180, 2560, 1440, 1.0, false),
            (-2560, 180, 2560, 1440)
        );
    }

    #[test]
    fn zero_scale_is_not_divisible() {
        assert_eq!(
            native_to_logical(5, 5, 100, 100, 0.0, false),
            (5, 5, 100, 100)
        );
    }
}
