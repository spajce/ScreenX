//! Snapshot capture and the window/monitor model.
//!
//! Sessions capture every display once, up front. The overlay draws those
//! frozen frames, and a commit crops the snapshot taken before the overlay
//! appeared — never a second grab.
//!
//! Coordinates: [`MonitorInfo`] and [`WindowInfo`] are in **desktop logical
//! units**, because that is what the window manager uses for placement.
//! [`MonitorFrame`] carries the physical pixels and the measured scale.

mod frame;
mod grab;
mod monitor;
mod transform;
mod window;

pub use frame::{MonitorFrame, capture_frames};
pub use grab::{RasterImage, capture_monitor};
pub use monitor::{MonitorInfo, list_monitors};
pub use transform::{
    OutputFormat, encode as encode_image, fit_to_edge, load as load_image, thumbnail,
};
pub use window::{WindowGrabber, WindowInfo, capture_window, list_windows};
