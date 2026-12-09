//! Annotation document, export pipeline, and effect pass.
//!
//! The document is the only source of truth; the canvas previews it and this
//! crate produces the deterministic, redacted output (PLAN.md §4.5–4.6).

pub mod document;
pub mod effects;
pub mod image;
pub mod pipeline;

pub use document::{BackgroundMode, DOCUMENT_VERSION, Document, Effect, Node, NodeKind, Style};
pub use effects::{MAX_BLUR_RADIUS, MAX_PIXEL_BLOCK, MIN_PIXEL_BLOCK, RenderPlan};
pub use image::CanvasImage;
pub use pipeline::{ExportFormat, ExportOutput, export_image};
