use screenx_core::{Rect, ScreenxError};

use crate::document::{BackgroundMode, Document, Effect, Node, PlannedEffect};

pub const MAX_BLUR_RADIUS: f32 = 64.0;
pub const MIN_PIXEL_BLOCK: f32 = 2.0;
pub const MAX_PIXEL_BLOCK: f32 = 48.0;
pub const MAX_SPOTLIGHT_DIM: f32 = 0.9;

/// Everything the Rust compositor needs, already ordered and clamped.
/// Steps run strictly in this sequence: crop, background, effect pass, node
/// layers, watermark, encode (PLAN.md §4.6).
#[derive(Debug, Clone, PartialEq)]
pub struct RenderPlan {
    pub crop: Option<Rect>,
    pub background: Option<(BackgroundMode, Option<String>)>,
    pub effects: Vec<PlannedEffect>,
    pub under: Vec<Node>,
    pub marks: Vec<Node>,
    pub overlays: Vec<Node>,
}

impl RenderPlan {
    pub fn from_document(document: &Document) -> screenx_core::Result<Self> {
        document.validate()?;

        let mut crop = None;
        let mut background = None;
        let mut effects = Vec::new();

        for effect in &document.effects {
            match effect {
                Effect::Crop { box_rect } => {
                    if crop.is_some() {
                        return Err(ScreenxError::InvalidInput(
                            "only one crop is allowed".into(),
                        ));
                    }
                    let bounds = Rect::new(0, 0, document.width, document.height);
                    let cropped = box_rect
                        .intersect(&bounds)
                        .filter(|rect| !rect.is_empty())
                        .ok_or_else(|| {
                            ScreenxError::InvalidInput("crop lies outside the image".into())
                        })?;
                    crop = Some(cropped);
                }
                Effect::Magnifier { box_rect, zoom } => effects.push(PlannedEffect {
                    effect: Effect::Magnifier {
                        box_rect: *box_rect,
                        zoom: zoom.clamp(1.2, 8.0),
                    },
                    region: *box_rect,
                }),
                Effect::Background { mode, color } => background = Some((*mode, color.clone())),
                Effect::Blur { box_rect, radius } => effects.push(PlannedEffect {
                    effect: Effect::Blur {
                        box_rect: *box_rect,
                        radius: clamp(*radius, 1.0, MAX_BLUR_RADIUS),
                    },
                    region: *box_rect,
                }),
                Effect::Pixelate { box_rect, block } => {
                    let block = clamp(*block, MIN_PIXEL_BLOCK, MAX_PIXEL_BLOCK);
                    effects.push(PlannedEffect {
                        effect: Effect::Pixelate {
                            box_rect: *box_rect,
                            block,
                        },
                        region: *box_rect,
                    });
                }
                Effect::Highlight { box_rect, color } => effects.push(PlannedEffect {
                    effect: Effect::Highlight {
                        box_rect: *box_rect,
                        color: color.clone(),
                    },
                    region: *box_rect,
                }),
                Effect::Spotlight { box_rect, dim } => {
                    let dim = clamp(*dim, 0.0, MAX_SPOTLIGHT_DIM);
                    effects.push(PlannedEffect {
                        effect: Effect::Spotlight {
                            box_rect: *box_rect,
                            dim,
                        },
                        region: *box_rect,
                    });
                }
            }
        }

        // A capture cropped by the overlay starts from the cropped frame, so
        // effects authored in document space must shift with the crop.
        if let Some(crop) = crop {
            let shifted: screenx_core::Result<Vec<_>> = effects
                .drain(..)
                .map(|planned| shift_region(planned, crop))
                .collect();
            effects = shifted?;
        }

        let mut under = Vec::new();
        let mut marks = Vec::new();
        let mut overlays = Vec::new();
        for node in &document.nodes {
            match node.layer {
                0 => under.push(node.clone()),
                1 => marks.push(node.clone()),
                _ => overlays.push(node.clone()),
            }
        }

        Ok(Self {
            crop,
            background,
            effects,
            under,
            marks,
            overlays,
        })
    }
}

fn clamp(value: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        min
    }
}

fn shift_region(planned: PlannedEffect, crop: Rect) -> Result<PlannedEffect, ScreenxError> {
    let region = planned
        .region
        .intersect(&crop)
        .ok_or_else(|| ScreenxError::InvalidInput("effect lies outside the crop".into()))?;
    let shifted = Rect::new(
        region.x - crop.x,
        region.y - crop.y,
        region.width,
        region.height,
    );
    Ok(PlannedEffect {
        effect: planned.effect,
        region: shifted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{NodeKind, Style};

    fn node(id: &str, layer: u32) -> Node {
        Node {
            id: id.into(),
            bounds: Rect::new(0, 0, 20, 20),
            rotation: 0.0,
            opacity: 1.0,
            layer,
            kind: NodeKind::Rect {
                style: Style::default(),
            },
        }
    }

    #[test]
    fn clamps_effect_parameters() {
        let mut document = Document::new(400, 300, "base.png");
        document.effects.push(Effect::Blur {
            box_rect: Rect::new(0, 0, 100, 100),
            radius: 500.0,
        });
        document.effects.push(Effect::Pixelate {
            box_rect: Rect::new(0, 0, 100, 100),
            block: 0.0,
        });
        document.effects.push(Effect::Spotlight {
            box_rect: Rect::new(10, 10, 50, 50),
            dim: 5.0,
        });

        let plan = RenderPlan::from_document(&document).expect("plan");
        assert_eq!(plan.effects.len(), 3);
        match &plan.effects[0].effect {
            Effect::Blur { radius, .. } => assert_eq!(*radius, MAX_BLUR_RADIUS),
            other => panic!("unexpected {other:?}"),
        }
        match &plan.effects[1].effect {
            Effect::Pixelate { block, .. } => assert_eq!(*block, MIN_PIXEL_BLOCK),
            other => panic!("unexpected {other:?}"),
        }
        match &plan.effects[2].effect {
            Effect::Spotlight { dim, .. } => assert_eq!(*dim, MAX_SPOTLIGHT_DIM),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn crop_shifts_effect_regions() {
        let mut document = Document::new(400, 300, "base.png");
        document.effects.push(Effect::Crop {
            box_rect: Rect::new(100, 50, 200, 150),
        });
        document.effects.push(Effect::Blur {
            box_rect: Rect::new(120, 60, 40, 40),
            radius: 12.0,
        });

        let plan = RenderPlan::from_document(&document).expect("plan");
        assert_eq!(plan.crop, Some(Rect::new(100, 50, 200, 150)));
        assert_eq!(plan.effects[0].region, Rect::new(20, 10, 40, 40));
    }

    #[test]
    fn rejects_second_crop_and_outside_crop() {
        let mut document = Document::new(400, 300, "base.png");
        document.effects.push(Effect::Crop {
            box_rect: Rect::new(0, 0, 100, 100),
        });
        document.effects.push(Effect::Crop {
            box_rect: Rect::new(0, 0, 50, 50),
        });
        assert!(RenderPlan::from_document(&document).is_err());

        let mut document = Document::new(400, 300, "base.png");
        document.effects.push(Effect::Crop {
            box_rect: Rect::new(900, 900, 10, 10),
        });
        assert!(RenderPlan::from_document(&document).is_err());
    }

    #[test]
    fn groups_nodes_by_band() {
        let mut document = Document::new(400, 300, "base.png");
        document.nodes.push(node("a", 0));
        document.nodes.push(node("b", 1));
        document.nodes.push(node("c", 2));

        let plan = RenderPlan::from_document(&document).expect("plan");
        assert_eq!(plan.under.len(), 1);
        assert_eq!(plan.marks.len(), 1);
        assert_eq!(plan.overlays.len(), 1);
    }
}
