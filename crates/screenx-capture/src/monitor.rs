use serde::{Deserialize, Serialize};
use xcap::Monitor;

use screenx_core::{Rect, Result, ScreenxError};

/// A display, as the overlay and the history need it.
///
/// `x`/`y` are the monitor's origin in global physical pixels; `width`/`height`
/// are its resolution in physical pixels. Neither is CSS pixels.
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

pub fn list_monitors() -> Result<Vec<MonitorInfo>> {
    let monitors = Monitor::all().map_err(capture_error)?;
    let mut result = Vec::with_capacity(monitors.len());

    for monitor in monitors {
        result.push(MonitorInfo {
            id: monitor.id().map_err(capture_error)?,
            name: monitor.name().map_err(capture_error)?,
            x: monitor.x().map_err(capture_error)?,
            y: monitor.y().map_err(capture_error)?,
            width: monitor.width().map_err(capture_error)?,
            height: monitor.height().map_err(capture_error)?,
            scale_factor: monitor.scale_factor().map_err(capture_error)?,
            is_primary: monitor.is_primary().map_err(capture_error)?,
        });
    }

    // Stable order: primary first, then by position. The overlay draws them in
    // this order and the global origin assumes it.
    result.sort_by_key(|monitor| (!monitor.is_primary, monitor.x, monitor.y));
    tracing::debug!(count = result.len(), "monitors enumerated");
    Ok(result)
}
