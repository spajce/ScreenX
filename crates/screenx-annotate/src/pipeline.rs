//! Deterministic export pipeline: effects run on source pixels in Rust, the
//! canvas supplies the annotation raster, and the composite is cropped and
//! encoded here (PLAN.md §4.6).

use std::io::Cursor;
use std::sync::OnceLock;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use screenx_core::{Point, Rect, ScreenxError};

use crate::document::{BackgroundMode, Document, Effect};
use crate::image::CanvasImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Png,
    Jpeg,
    Webp,
}

#[derive(Debug, Clone)]
pub struct ExportOutput {
    pub image: CanvasImage,
    pub bytes: Vec<u8>,
    pub format: ExportFormat,
}

/// Apply the document's effects to `base`, composite the annotation raster,
/// crop, and encode. `overlay` is transparent except for annotations and must
/// match the base dimensions.
pub fn export_image(
    base: &CanvasImage,
    document: &Document,
    overlay: Option<&CanvasImage>,
    format: ExportFormat,
) -> screenx_core::Result<ExportOutput> {
    document.validate()?;
    if document.width != base.width || document.height != base.height {
        return Err(ScreenxError::InvalidInput(
            "document size does not match the source image".into(),
        ));
    }
    if let Some(overlay) = overlay
        && (overlay.width != base.width || overlay.height != base.height)
    {
        return Err(ScreenxError::InvalidInput(
            "annotation layer size does not match the source image".into(),
        ));
    }

    let mut image = base.clone();

    for effect in &document.effects {
        match effect {
            Effect::Background { mode, color } => {
                apply_background(&mut image, *mode, color.as_deref())
            }
            Effect::Blur { box_rect, radius } => gaussian_blur(&mut image, *box_rect, *radius),
            Effect::Pixelate { box_rect, block } => pixelate(&mut image, *box_rect, *block),
            Effect::Highlight { box_rect, color } => apply_highlight(&mut image, *box_rect, color),
            Effect::Spotlight { box_rect, dim } => apply_spotlight(&mut image, *box_rect, *dim),
            Effect::Magnifier { box_rect, zoom } => magnify(&mut image, *box_rect, *zoom),
            // Crop is applied at the end; it is not a pixel effect.
            Effect::Crop { .. } => {}
        }
    }

    if let Some(overlay) = overlay {
        composite(&mut image, overlay);
    }

    if let Some(crop) = crop_rect(document) {
        image = image.cropped(crop)?;
    }

    let bytes = encode(&image, format)?;
    Ok(ExportOutput {
        image,
        bytes,
        format,
    })
}

/// Scales the region around a point up into a box: a loupe baked into export.
fn magnify(image: &mut CanvasImage, rect: Rect, zoom: f32) {
    let Some(region) = region(rect, image) else {
        return;
    };
    let zoom = zoom.clamp(1.2, 8.0);
    let source_width = (region.width as f32 / zoom).max(1.0);
    let source_height = (region.height as f32 / zoom).max(1.0);
    let origin_x = region.x as f32 + (region.width as f32 - source_width) / 2.0;
    let origin_y = region.y as f32 + (region.height as f32 - source_height) / 2.0;
    let step_x = source_width / region.width as f32;
    let step_y = source_height / region.height as f32;
    let source = image.clone();
    for y in 0..region.height {
        for x in 0..region.width {
            let sample_x = origin_x + x as f32 * step_x;
            let sample_y = origin_y + y as f32 * step_y;
            let pixel = bilinear(&source, sample_x, sample_y);
            image.set_pixel(region.x as u32 + x, region.y as u32 + y, pixel);
        }
    }
}

fn bilinear(image: &CanvasImage, x: f32, y: f32) -> [u8; 4] {
    let x = x.clamp(0.0, image.width.saturating_sub(1) as f32);
    let y = y.clamp(0.0, image.height.saturating_sub(1) as f32);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(image.width.saturating_sub(1));
    let y1 = (y0 + 1).min(image.height.saturating_sub(1));
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let mut out = [0u8; 4];
    for (channel, value) in out.iter_mut().enumerate() {
        let top = image.pixel(x0, y0).unwrap()[channel] as f32 * (1.0 - fx)
            + image.pixel(x1, y0).unwrap()[channel] as f32 * fx;
        let bottom = image.pixel(x0, y1).unwrap()[channel] as f32 * (1.0 - fx)
            + image.pixel(x1, y1).unwrap()[channel] as f32 * fx;
        *value = clamp_u8(top * (1.0 - fy) + bottom * fy);
    }
    out
}

fn crop_rect(document: &Document) -> Option<Rect> {
    document.effects.iter().find_map(|effect| match effect {
        Effect::Crop { box_rect } => Some(*box_rect),
        _ => None,
    })
}

fn region(rect: Rect, image: &CanvasImage) -> Option<Rect> {
    rect.intersect(&image.bounds())
        .filter(|rect| !rect.is_empty())
}

fn clamp_u8(value: f32) -> u8 {
    value.clamp(0.0, 255.0).round() as u8
}

fn apply_background(image: &mut CanvasImage, mode: BackgroundMode, color: Option<&str>) {
    let color = parse_color(color.unwrap_or("#ffffff"));
    match mode {
        BackgroundMode::None => {}
        BackgroundMode::Solid => {
            for pixel in image.rgba.as_chunks_mut::<4>().0 {
                *pixel = color;
            }
        }
        BackgroundMode::Gradient => {
            for y in 0..image.height {
                let t = if image.height > 1 {
                    y as f32 / (image.height - 1) as f32
                } else {
                    0.0
                };
                let row = [
                    clamp_u8(color[0] as f32 * (1.0 - t)),
                    clamp_u8(color[1] as f32 * (1.0 - t)),
                    clamp_u8(color[2] as f32 * (1.0 - t)),
                    255,
                ];
                for x in 0..image.width {
                    image.set_pixel(x, y, row);
                }
            }
        }
        BackgroundMode::Blurred => {
            let radius = (image.width.min(image.height) as f32 / 20.0).max(4.0);
            gaussian_blur(image, image.bounds(), radius);
        }
    }
}

fn gaussian_blur(image: &mut CanvasImage, rect: Rect, radius: f32) {
    let Some(region) = region(rect, image) else {
        return;
    };
    let radius = radius.max(1.0);
    let sigma = (radius / 2.0).max(0.5);
    let half = ((sigma * 2.5).ceil() as i32).clamp(1, 48);
    let mut kernel = Vec::with_capacity((half * 2 + 1) as usize);
    let mut total = 0.0;
    for offset in -half..=half {
        let weight = (-(offset * offset) as f32 / (2.0 * sigma * sigma)).exp();
        kernel.push(weight);
        total += weight;
    }
    kernel.iter_mut().for_each(|weight| *weight /= total);

    let width = image.width as i64;
    let height = image.height as i64;
    let mut horizontal = image.rgba.clone();

    let sample = |rgba: &[u8], x: i64, y: i64| -> [f32; 3] {
        let x = x.clamp(0, width - 1) as usize;
        let y = y.clamp(0, height - 1) as usize;
        let index = (y * width as usize + x) * 4;
        [
            rgba[index] as f32,
            rgba[index + 1] as f32,
            rgba[index + 2] as f32,
        ]
    };

    for y in region.y as i64..region.bottom() {
        for x in region.x as i64..region.right() {
            let mut sum = [0.0f32; 3];
            for (offset, weight) in kernel.iter().enumerate() {
                let sx = x + offset as i64 - half as i64;
                let pixel = sample(&image.rgba, sx, y);
                sum[0] += pixel[0] * weight;
                sum[1] += pixel[1] * weight;
                sum[2] += pixel[2] * weight;
            }
            let index = (y as usize * width as usize + x as usize) * 4;
            horizontal[index] = clamp_u8(sum[0]);
            horizontal[index + 1] = clamp_u8(sum[1]);
            horizontal[index + 2] = clamp_u8(sum[2]);
        }
    }

    for y in region.y as i64..region.bottom() {
        for x in region.x as i64..region.right() {
            let mut sum = [0.0f32; 3];
            for (offset, weight) in kernel.iter().enumerate() {
                let sy = y + offset as i64 - half as i64;
                let pixel = sample(&horizontal, x, sy);
                sum[0] += pixel[0] * weight;
                sum[1] += pixel[1] * weight;
                sum[2] += pixel[2] * weight;
            }
            let index = (y as usize * width as usize + x as usize) * 4;
            image.rgba[index] = clamp_u8(sum[0]);
            image.rgba[index + 1] = clamp_u8(sum[1]);
            image.rgba[index + 2] = clamp_u8(sum[2]);
        }
    }
}

fn pixelate(image: &mut CanvasImage, rect: Rect, block: f32) {
    let Some(region) = region(rect, image) else {
        return;
    };
    let block = block.round().max(2.0) as u32;
    let (to_linear, from_linear) = gamma_tables();

    let mut y = region.y as u32;
    while y < region.bottom() as u32 {
        let end_y = (y + block).min(region.bottom() as u32);
        let mut x = region.x as u32;
        while x < region.right() as u32 {
            let end_x = (x + block).min(region.right() as u32);
            let mut sum = [0.0f32; 3];
            let mut alpha = 0.0f32;
            let mut count = 0.0f32;
            for py in y..end_y {
                for px in x..end_x {
                    let Some(pixel) = image.pixel(px, py) else {
                        continue;
                    };
                    sum[0] += to_linear[pixel[0] as usize];
                    sum[1] += to_linear[pixel[1] as usize];
                    sum[2] += to_linear[pixel[2] as usize];
                    alpha += pixel[3] as f32;
                    count += 1.0;
                }
            }
            if count == 0.0 {
                x = end_x;
                continue;
            }
            let linear = [
                (sum[0] / count).clamp(0.0, 1.0),
                (sum[1] / count).clamp(0.0, 1.0),
                (sum[2] / count).clamp(0.0, 1.0),
            ];
            let color = [
                from_linear[(linear[0] * 8192.0) as usize],
                from_linear[(linear[1] * 8192.0) as usize],
                from_linear[(linear[2] * 8192.0) as usize],
                clamp_u8(alpha / count),
            ];
            for py in y..end_y {
                for px in x..end_x {
                    image.set_pixel(px, py, color);
                }
            }
            x = end_x;
        }
        y = end_y;
    }
}

fn apply_highlight(image: &mut CanvasImage, rect: Rect, color: &str) {
    let Some(region) = region(rect, image) else {
        return;
    };
    let tint = parse_color(color);
    for y in region.y as u32..region.bottom() as u32 {
        for x in region.x as u32..region.right() as u32 {
            if let Some(pixel) = image.pixel(x, y) {
                let mixed = [
                    clamp_u8(pixel[0] as f32 * 0.55 + tint[0] as f32 * 0.45),
                    clamp_u8(pixel[1] as f32 * 0.55 + tint[1] as f32 * 0.45),
                    clamp_u8(pixel[2] as f32 * 0.55 + tint[2] as f32 * 0.45),
                    pixel[3],
                ];
                image.set_pixel(x, y, mixed);
            }
        }
    }
}

fn apply_spotlight(image: &mut CanvasImage, rect: Rect, dim: f32) {
    let keep = region(rect, image).unwrap_or(Rect::new(0, 0, 0, 0));
    let dim = dim.clamp(0.0, 0.9);
    for y in 0..image.height {
        for x in 0..image.width {
            if keep.width > 0
                && keep.contains(Point {
                    x: x as i32,
                    y: y as i32,
                })
            {
                continue;
            }
            if let Some(pixel) = image.pixel(x, y) {
                let color = [
                    clamp_u8(pixel[0] as f32 * (1.0 - dim)),
                    clamp_u8(pixel[1] as f32 * (1.0 - dim)),
                    clamp_u8(pixel[2] as f32 * (1.0 - dim)),
                    pixel[3],
                ];
                image.set_pixel(x, y, color);
            }
        }
    }
}

fn composite(base: &mut CanvasImage, overlay: &CanvasImage) {
    for y in 0..base.height {
        for x in 0..base.width {
            let index = (y as usize * base.width as usize + x as usize) * 4;
            let alpha = overlay.rgba[index + 3] as f32 / 255.0;
            if alpha <= 0.0 {
                continue;
            }
            for channel in 0..3 {
                let over = overlay.rgba[index + channel] as f32;
                let under = base.rgba[index + channel] as f32;
                base.rgba[index + channel] = clamp_u8(over * alpha + under * (1.0 - alpha));
            }
            base.rgba[index + 3] = 255;
        }
    }
}

fn encode(image: &CanvasImage, format: ExportFormat) -> screenx_core::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match format {
        ExportFormat::Png => {
            PngEncoder::new(Cursor::new(&mut bytes))
                .write_image(
                    &image.rgba,
                    image.width,
                    image.height,
                    ExtendedColorType::Rgba8,
                )
                .map_err(|error| ScreenxError::Other(format!("png encode: {error}")))?;
        }
        ExportFormat::Webp => {
            use image::ImageEncoder;
            image::codecs::webp::WebPEncoder::new_lossless(Cursor::new(&mut bytes))
                .write_image(
                    &image.rgba,
                    image.width,
                    image.height,
                    ExtendedColorType::Rgba8,
                )
                .map_err(|error| ScreenxError::Other(format!("webp encode: {error}")))?;
        }
        ExportFormat::Jpeg => {
            let mut flattened = image.clone();
            for pixel in flattened.rgba.as_chunks_mut::<4>().0 {
                let alpha = pixel[3] as f32 / 255.0;
                for value in pixel.iter_mut().take(3) {
                    *value = clamp_u8(*value as f32 * alpha + 255.0 * (1.0 - alpha));
                }
            }
            let rgb: Vec<u8> = flattened
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
                .collect();
            JpegEncoder::new_with_quality(Cursor::new(&mut bytes), 92)
                .write_image(&rgb, image.width, image.height, ExtendedColorType::Rgb8)
                .map_err(|error| ScreenxError::Other(format!("jpeg encode: {error}")))?;
        }
    }
    Ok(bytes)
}

fn parse_color(raw: &str) -> [u8; 4] {
    let hex = raw.trim_start_matches('#');
    let parse = |range: std::ops::Range<usize>, fallback: u8| {
        hex.get(range)
            .and_then(|slice| u8::from_str_radix(slice, 16).ok())
            .unwrap_or(fallback)
    };
    match hex.len() {
        6 => [parse(0..2, 0), parse(2..4, 0), parse(4..6, 0), 255],
        8 => [
            parse(0..2, 0),
            parse(2..4, 0),
            parse(4..6, 0),
            parse(6..8, 255),
        ],
        _ => [255, 255, 255, 255],
    }
}

fn gamma_tables() -> &'static ([f32; 256], [u8; 8193]) {
    static TABLES: OnceLock<([f32; 256], [u8; 8193])> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut to_linear = [0.0f32; 256];
        for (value, slot) in to_linear.iter_mut().enumerate() {
            let c = value as f32 / 255.0;
            *slot = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
        }
        let mut from_linear = [0u8; 8193];
        for (index, slot) in from_linear.iter_mut().enumerate() {
            let linear = index as f32 / 8192.0;
            let srgb = if linear <= 0.003_130_8 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            *slot = (srgb.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        (to_linear, from_linear)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Effect;

    fn noise(width: u32, height: u32) -> CanvasImage {
        let mut image = CanvasImage::filled(width, height, [0, 0, 0, 255]);
        let mut state = 0x1234_5678u32;
        for y in 0..height {
            for x in 0..width {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let value = (state >> 24) as u8;
                image.set_pixel(x, y, [value, value.wrapping_add(40), value / 2, 255]);
            }
        }
        image
    }

    fn variance(image: &CanvasImage, rect: Rect) -> f32 {
        let mut sum = 0.0f32;
        let mut sum_sq = 0.0f32;
        let mut count = 0.0f32;
        for y in rect.y.max(0) as u32..rect.bottom().min(image.height as i64) as u32 {
            for x in rect.x.max(0) as u32..rect.right().min(image.width as i64) as u32 {
                let value = image.pixel(x, y).unwrap()[0] as f32;
                sum += value;
                sum_sq += value * value;
                count += 1.0;
            }
        }
        if count == 0.0 {
            return 0.0;
        }
        sum_sq / count - (sum / count).powi(2)
    }

    #[test]
    fn blur_reduces_variance_inside_the_region() {
        let mut image = noise(64, 64);
        let inside = Rect::new(8, 8, 32, 32);
        let before = variance(&image, inside);
        gaussian_blur(&mut image, inside, 12.0);
        let after = variance(&image, inside);
        assert!(after < before * 0.5, "before={before} after={after}");
    }

    #[test]
    fn pixelate_makes_each_block_uniform() {
        let mut image = noise(40, 40);
        let rect = Rect::new(4, 4, 24, 24);
        pixelate(&mut image, rect, 8.0);
        let first = image.pixel(4, 4).unwrap();
        for y in 4..12 {
            for x in 4..12 {
                assert_eq!(image.pixel(x, y).unwrap(), first);
            }
        }
        let second = image.pixel(12, 4).unwrap();
        assert_ne!(first, second, "adjacent blocks should differ");
    }

    #[test]
    fn composite_paints_transparent_overlay_pixels() {
        let mut base = CanvasImage::filled(4, 4, [0, 0, 0, 255]);
        let mut overlay = CanvasImage::filled(4, 4, [0, 0, 0, 0]);
        overlay.set_pixel(1, 1, [255, 0, 0, 255]);
        composite(&mut base, &overlay);
        assert_eq!(base.pixel(1, 1).unwrap(), [255, 0, 0, 255]);
        assert_eq!(base.pixel(0, 0).unwrap(), [0, 0, 0, 255]);
    }

    #[test]
    fn export_crops_and_encodes() {
        let base = noise(32, 32);
        let mut document = Document::new(32, 32, "rev");
        document.effects.push(Effect::Crop {
            box_rect: Rect::new(4, 4, 16, 16),
        });
        let output = export_image(&base, &document, None, ExportFormat::Png).expect("export");
        assert_eq!((output.image.width, output.image.height), (16, 16));
        assert_eq!(&output.bytes[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn jpeg_export_starts_with_the_jpeg_marker() {
        let base = noise(16, 16);
        let document = Document::new(16, 16, "rev");
        let output = export_image(&base, &document, None, ExportFormat::Jpeg).expect("export");
        assert_eq!(&output.bytes[..2], [0xff, 0xd8]);
    }

    #[test]
    fn magnifier_scales_the_center_of_its_box() {
        let mut base = CanvasImage::filled(16, 16, [0, 0, 0, 255]);
        for y in 7..9 {
            for x in 7..9 {
                base.set_pixel(x, y, [255, 255, 255, 255]);
            }
        }
        let mut document = Document::new(16, 16, "rev");
        document.effects.push(Effect::Magnifier {
            box_rect: Rect::new(4, 4, 8, 8),
            zoom: 2.0,
        });
        let output = export_image(&base, &document, None, ExportFormat::Png).expect("export");
        let white = (4..12)
            .flat_map(|y| (4..12).map(move |x| (x, y)))
            .filter(|&(x, y)| output.image.pixel(x, y).unwrap() == [255, 255, 255, 255])
            .count();
        assert!(white >= 4, "expected the magnified dots, found {white}");
    }

    #[test]
    fn webp_export_is_a_riff_container() {
        let base = noise(16, 16);
        let document = Document::new(16, 16, "rev");
        let output = export_image(&base, &document, None, ExportFormat::Webp).expect("export");
        assert_eq!(&output.bytes[..4], b"RIFF");
        assert_eq!(&output.bytes[8..12], b"WEBP");
    }

    #[test]
    fn mismatched_overlay_size_is_rejected() {
        let base = noise(16, 16);
        let overlay = CanvasImage::filled(8, 8, [0, 0, 0, 255]);
        let document = Document::new(16, 16, "rev");
        assert!(export_image(&base, &document, Some(&overlay), ExportFormat::Png).is_err());
    }
}
