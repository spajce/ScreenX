//! Snapshot capture and the monitor model.
//!
//! Everything here returns **physical pixels**. The overlay maps webview
//! coordinates to these values using [`MonitorInfo::scale_factor`]; capture
//! commits crop the snapshot taken before the overlay appeared — never a
//! second grab.

mod grab;
mod monitor;

pub use grab::{RasterImage, capture_monitor};
pub use monitor::{MonitorInfo, list_monitors};
