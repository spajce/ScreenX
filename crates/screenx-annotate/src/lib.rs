//! Annotation document, effect planning, and the export pipeline seams.
//!
//! The Rust side owns geometry, clamping, and the layer order. The webview may
//! draw a preview with CSS/canvas, but the exported file is composited here so
//! blur and pixelate stay deterministic and irreversible.

mod document;
mod effects;

pub use document::{
    BackgroundMode, DOCUMENT_VERSION, Document, Effect, Node, NodeKind, PlannedEffect, Style,
};
pub use effects::{
    MAX_BLUR_RADIUS, MAX_PIXEL_BLOCK, MAX_SPOTLIGHT_DIM, MIN_PIXEL_BLOCK, RenderPlan,
};
