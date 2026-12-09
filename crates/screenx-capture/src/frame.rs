use screenx_core::{Rect, Result};

use crate::grab::RasterImage;
use crate::monitor::{MonitorInfo, list_monitors};

/// One frozen display, as captured at the start of a session.
#[derive(Debug, Clone)]
pub struct MonitorFrame {
    pub monitor: MonitorInfo,
    pub image: RasterImage,
    /// Physical pixels per logical point, measured from the image itself
    /// (falls back to the monitor's reported scale factor).
    pub scale: f32,
}

impl MonitorFrame {
    /// The captured area in physical pixels, relative to the monitor's
    /// top-left corner.
    pub fn pixel_bounds(&self) -> Rect {
        Rect::new(0, 0, self.image.width, self.image.height)
    }
}

/// Capture every monitor in parallel and tag each frame with its measured scale.
pub fn capture_frames() -> Result<Vec<MonitorFrame>> {
    let monitors = list_monitors()?;
    let mut frames = Vec::with_capacity(monitors.len());

    std::thread::scope(|scope| {
        let handles: Vec<_> = monitors
            .into_iter()
            .map(|monitor| scope.spawn(move || capture_one(monitor)))
            .collect();

        for handle in handles {
            frames.push(handle.join().unwrap_or_else(|_| {
                Err(screenx_core::ScreenxError::Capture(
                    "capture thread panicked".into(),
                ))
            })?);
        }
        Ok(())
    })?;

    tracing::debug!(frames = frames.len(), "displays captured");
    Ok(frames)
}

fn capture_one(monitor: MonitorInfo) -> Result<MonitorFrame> {
    let image = crate::grab::capture_monitor(monitor.id)?;
    let measured = if monitor.width > 0 {
        image.width as f32 / monitor.width as f32
    } else {
        monitor.scale_factor
    };
    let scale = if measured > 0.0 {
        measured
    } else {
        monitor.scale_factor.max(1.0)
    };

    Ok(MonitorFrame {
        monitor,
        image,
        scale,
    })
}
