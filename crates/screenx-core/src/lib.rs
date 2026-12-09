//! Geometry, identifiers, and errors shared across ScreenX.
//!
//! All rectangles are in **physical pixels** with a global origin: the union of
//! every monitor's bounds. Convert at the boundaries, never in the middle.

mod error;
mod geom;
mod ids;

pub use error::{Result, ScreenxError};
pub use geom::{Point, Rect, Size};
pub use ids::{CaptureId, JobId};
