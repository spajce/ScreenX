use screenx_core::{Rect, ScreenxError};

use serde::{Deserialize, Serialize};

pub const DOCUMENT_VERSION: u32 = 1;

/// Appearance shared by strokes. `stroke`/`fill` accept `#rrggbb`/`#rrggbbaa`;
/// `None` means "rendered by the layer's default treatment".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    pub stroke: Option<String>,
    pub fill: Option<String>,
    pub stroke_width: f32,
    pub font_size: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            stroke: Some("#f4665f".into()),
            fill: None,
            stroke_width: 4.0,
            font_size: 18.0,
        }
    }
}

/// One annotation. Geometry lives in the `bounds`/`points` fields so the
/// compositor never needs to parse HTML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NodeKind {
    Rect {
        style: Style,
    },
    Ellipse {
        style: Style,
    },
    /// `points` is `[x1, y1, x2, y2]` in the node's local box.
    Line {
        style: Style,
        points: [f32; 4],
    },
    Arrow {
        style: Style,
        points: [f32; 4],
    },
    Pen {
        style: Style,
        points: Vec<[f32; 2]>,
    },
    Text {
        style: Style,
        text: String,
    },
    Step {
        style: Style,
        number: u32,
    },
    /// A pasted image. Rasterized by the webview overlay, so the Rust model
    /// only carries its geometry and the staged asset path.
    Image {
        style: Style,
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    #[serde(rename = "box")]
    pub bounds: Rect,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "full_opacity")]
    pub opacity: f32,
    /// 0 = annotation band (under the image), 1 = marks on the image
    /// (text, steps, arrows), 2 = overlays above annotations (watermark, cursor).
    #[serde(default = "annotation_layer")]
    pub layer: u32,
    #[serde(flatten)]
    pub kind: NodeKind,
}

const fn full_opacity() -> f32 {
    1.0
}

const fn annotation_layer() -> u32 {
    1
}

/// Per-capture export effects. Applied in Rust; never trusted to CSS filters
/// for the final file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "camelCase")]
pub enum Effect {
    Blur {
        #[serde(rename = "box")]
        box_rect: Rect,
        radius: f32,
    },
    Pixelate {
        #[serde(rename = "box")]
        box_rect: Rect,
        block: f32,
    },
    Highlight {
        #[serde(rename = "box")]
        box_rect: Rect,
        color: String,
    },
    Spotlight {
        #[serde(rename = "box")]
        box_rect: Rect,
        dim: f32,
    },
    Magnifier {
        #[serde(rename = "box")]
        box_rect: Rect,
        zoom: f32,
    },
    Crop {
        #[serde(rename = "box")]
        box_rect: Rect,
    },
    Background {
        mode: BackgroundMode,
        color: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundMode {
    None,
    Solid,
    Gradient,
    Blurred,
}

/// An effect with its parameters already clamped to export-safe ranges.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedEffect {
    pub effect: Effect,
    /// Region in source-image pixels.
    pub region: Rect,
}

/// The persisted editing document for one capture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub version: u32,
    pub base_revision: String,
    pub width: u32,
    pub height: u32,
    pub effects: Vec<Effect>,
    pub nodes: Vec<Node>,
}

impl Document {
    pub fn new(width: u32, height: u32, base_revision: impl Into<String>) -> Self {
        Self {
            version: DOCUMENT_VERSION,
            base_revision: base_revision.into(),
            width,
            height,
            effects: Vec::new(),
            nodes: Vec::new(),
        }
    }

    pub fn validate(&self) -> screenx_core::Result<()> {
        if self.version != DOCUMENT_VERSION {
            return Err(ScreenxError::InvalidInput(format!(
                "unsupported document version {}",
                self.version
            )));
        }
        if self.base_revision.trim().is_empty() {
            return Err(ScreenxError::InvalidInput(
                "baseRevision is required".into(),
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err(ScreenxError::InvalidInput(
                "document dimensions must be non-zero".into(),
            ));
        }

        for effect in &self.effects {
            validate_effect(effect, self.width, self.height)?;
        }
        for node in &self.nodes {
            validate_node(node, self.width, self.height)?;
        }
        Ok(())
    }

    pub fn to_json(&self) -> screenx_core::Result<String> {
        self.validate()?;
        serde_json::to_string(self).map_err(|error| ScreenxError::InvalidInput(error.to_string()))
    }

    pub fn from_json(json: &str) -> screenx_core::Result<Self> {
        let document: Document = serde_json::from_str(json)
            .map_err(|error| ScreenxError::InvalidInput(error.to_string()))?;
        document.validate()?;
        Ok(document)
    }
}

fn validate_box(rect: Rect, what: &str) -> screenx_core::Result<()> {
    if rect.is_empty() || rect.x < 0 || rect.y < 0 {
        return Err(ScreenxError::InvalidInput(format!(
            "{what} has an invalid box"
        )));
    }
    Ok(())
}

fn validate_effect(effect: &Effect, width: u32, height: u32) -> screenx_core::Result<()> {
    let (rect, label) = match effect {
        Effect::Blur { box_rect, .. } => (*box_rect, "blur"),
        Effect::Pixelate { box_rect, .. } => (*box_rect, "pixelate"),
        Effect::Highlight { box_rect, .. } => (*box_rect, "highlight"),
        Effect::Spotlight { box_rect, .. } => (*box_rect, "spotlight"),
        Effect::Magnifier { box_rect, .. } => (*box_rect, "magnifier"),
        Effect::Crop { box_rect, .. } => (*box_rect, "crop"),
        Effect::Background { .. } => return Ok(()),
    };
    validate_box(rect, label)?;
    // Effects operate on the source image, so their region must exist in it.
    if rect.right() > i64::from(width) || rect.bottom() > i64::from(height) {
        return Err(ScreenxError::InvalidInput(format!(
            "{label} lies outside the image"
        )));
    }
    Ok(())
}

fn validate_node(node: &Node, _width: u32, _height: u32) -> screenx_core::Result<()> {
    if node.id.trim().is_empty() {
        return Err(ScreenxError::InvalidInput("node id is required".into()));
    }
    // Nodes may overhang the canvas (a step badge at the edge); only the
    // effect regions must stay inside the source image.
    validate_box(node.bounds, "node")?;
    if !(0.0..=1.0).contains(&node.opacity) {
        return Err(ScreenxError::InvalidInput(
            "node opacity out of range".into(),
        ));
    }
    if !node.rotation.is_finite() {
        return Err(ScreenxError::InvalidInput(
            "node rotation must be finite".into(),
        ));
    }
    if node.layer > 2 {
        return Err(ScreenxError::InvalidInput("node layer out of range".into()));
    }
    match &node.kind {
        NodeKind::Pen { points, .. } if points.len() < 2 => Err(ScreenxError::InvalidInput(
            "pen nodes need at least two points".into(),
        )),
        NodeKind::Text { text, .. } if text.trim().is_empty() => Err(ScreenxError::InvalidInput(
            "text nodes need visible text".into(),
        )),
        NodeKind::Text { text, .. } if text.chars().count() > 4_000 => Err(
            ScreenxError::InvalidInput("text nodes are limited to 4000 characters".into()),
        ),
        NodeKind::Step { number, .. } if !(1..=999).contains(number) => Err(
            ScreenxError::InvalidInput("step numbers range from 1 to 999".into()),
        ),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_document() -> Document {
        let mut document = Document::new(1600, 900, "base.png");
        document.effects.push(Effect::Blur {
            box_rect: Rect::new(10, 10, 200, 80),
            radius: 14.0,
        });
        document.nodes.push(Node {
            id: "n1".into(),
            bounds: Rect::new(100, 100, 200, 60),
            rotation: 0.0,
            opacity: 1.0,
            layer: 1,
            kind: NodeKind::Arrow {
                style: Style::default(),
                points: [0.0, 0.0, 200.0, 60.0],
            },
        });
        document.nodes.push(Node {
            id: "n2".into(),
            bounds: Rect::new(320, 220, 36, 36),
            rotation: 0.0,
            opacity: 1.0,
            layer: 1,
            kind: NodeKind::Step {
                style: Style::default(),
                number: 2,
            },
        });
        document
    }

    #[test]
    fn round_trips_through_json() {
        let document = sample_document();
        let json = document.to_json().expect("serialize");
        let parsed = Document::from_json(&json).expect("deserialize");
        assert_eq!(parsed, document);
        // Tagged shapes the editor relies on.
        assert!(json.contains(r#""kind":"arrow""#));
        assert!(json.contains(r#""effect":"blur""#));
    }

    #[test]
    fn rejects_future_versions() {
        let mut document = sample_document();
        document.version = 2;
        assert_eq!(document.validate().unwrap_err().code(), "INVALID_INPUT");
    }

    #[test]
    fn rejects_bad_nodes() {
        let mut document = sample_document();
        document.nodes[1].opacity = 1.5;
        assert!(document.validate().is_err());

        let mut document = sample_document();
        document.nodes[0].layer = 7;
        assert!(document.validate().is_err());

        let mut document = sample_document();
        document.nodes[1].kind = NodeKind::Step {
            style: Style::default(),
            number: 0,
        };
        assert!(document.validate().is_err());
    }
}
