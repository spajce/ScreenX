//! File transforms used by the export-copy tools: load a capture, optionally
//! fit it to an edge, and encode it as PNG, JPEG, or WebP.
//!
//! These are deliberate one-shot operations on a single frame, not a pipeline;
//! scheduling and file naming belong to the caller.

use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType as ResizeFilter;
use image::{ExtendedColorType, ImageEncoder, RgbaImage};
use screenx_core::{Result, ScreenxError};

/// Downscale to fit `max_edge`, preserving aspect and gamma.
///
/// Used for history thumbnails; the result is a fresh image the caller owns.
pub fn thumbnail(image: &RgbaImage, max_edge: u32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let edge = width.max(height);
    if edge <= max_edge {
        return image.clone();
    }
    let scale = f64::from(max_edge) / f64::from(edge);
    let target_width = ((f64::from(width) * scale).round() as u32).max(1);
    let target_height = ((f64::from(height) * scale).round() as u32).max(1);
    image::imageops::resize(image, target_width, target_height, ResizeFilter::Triangle)
}

/// Output containers the editor and tools can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Png,
    Jpeg,
    Webp,
}

impl OutputFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "png" => Ok(Self::Png),
            "jpeg" | "jpg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            other => Err(ScreenxError::InvalidInput(format!(
                "Unsupported format “{other}”. Use PNG, JPEG, or WebP."
            ))),
        }
    }
}

/// Decodes a file into RGBA pixels, returning a friendly error for unreadable
/// inputs.
pub fn load(path: &Path) -> Result<RgbaImage> {
    let image = image::open(path)
        .map_err(|error| ScreenxError::InvalidInput(format!("open {}: {error}", path.display())))?;
    Ok(image.to_rgba8())
}

/// Downscales so the longest edge is at most `max_edge`; never upscales.
pub fn fit_to_edge(image: RgbaImage, max_edge: u32) -> RgbaImage {
    let max_edge = max_edge.max(64);
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    if longest <= max_edge {
        return image;
    }

    let ratio = max_edge as f32 / longest as f32;
    let next_width = ((width as f32 * ratio).round() as u32).max(1);
    let next_height = ((height as f32 * ratio).round() as u32).max(1);
    image::imageops::resize(&image, next_width, next_height, ResizeFilter::Lanczos3)
}

/// Encodes the pixels; JPEG flattens transparency onto white because it has no
/// alpha channel.
pub fn encode(image: &RgbaImage, format: OutputFormat) -> Result<Vec<u8>> {
    let (width, height) = image.dimensions();
    let mut bytes = Vec::new();

    match format {
        OutputFormat::Png => {
            PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Sub)
                .write_image(image.as_raw(), width, height, ExtendedColorType::Rgba8)
                .map_err(|error| ScreenxError::Storage(format!("encode PNG: {error}")))?;
        }
        OutputFormat::Jpeg => {
            let mut flattened = Vec::with_capacity((width * height * 3) as usize);
            for pixel in image.pixels() {
                let alpha = u16::from(pixel[3]);
                let mix = |channel: u8| -> u8 {
                    ((u16::from(channel) * alpha + 255 * (255 - alpha)) / 255) as u8
                };
                flattened.extend_from_slice(&[mix(pixel[0]), mix(pixel[1]), mix(pixel[2])]);
            }
            JpegEncoder::new_with_quality(&mut bytes, 92)
                .encode(&flattened, width, height, ExtendedColorType::Rgb8)
                .map_err(|error| ScreenxError::Storage(format!("encode JPEG: {error}")))?;
        }
        OutputFormat::Webp => {
            WebPEncoder::new_lossless(&mut bytes)
                .write_image(image.as_raw(), width, height, ExtendedColorType::Rgba8)
                .map_err(|error| ScreenxError::Storage(format!("encode WebP: {error}")))?;
        }
    }

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn thumbnail_fits_the_long_edge() {
        let image = RgbaImage::from_pixel(1600, 900, Rgba([9, 8, 7, 255]));
        let thumb = thumbnail(&image, 320);
        assert_eq!(thumb.dimensions(), (320, 180));
        let small = RgbaImage::from_pixel(100, 80, Rgba([1, 2, 3, 255]));
        assert_eq!(thumbnail(&small, 320).dimensions(), (100, 80));
    }

    #[test]
    fn fit_to_edge_preserves_aspect_and_never_upscales() {
        let wide = RgbaImage::from_pixel(2000, 1000, Rgba([1, 2, 3, 255]));
        let fitted = fit_to_edge(wide, 800);
        assert_eq!(fitted.dimensions(), (800, 400));

        let small = RgbaImage::from_pixel(120, 60, Rgba([1, 2, 3, 255]));
        assert_eq!(fit_to_edge(small, 800).dimensions(), (120, 60));
    }

    #[test]
    fn encodes_png_jpeg_and_webp() {
        let image = RgbaImage::from_pixel(32, 24, Rgba([10, 20, 30, 200]));

        let png = encode(&image, OutputFormat::Png).expect("png");
        assert_eq!(&png[..4], b"\x89PNG");

        let jpeg = encode(&image, OutputFormat::Jpeg).expect("jpeg");
        assert_eq!(&jpeg[..2], [0xff, 0xd8]);

        let webp = encode(&image, OutputFormat::Webp).expect("webp");
        assert_eq!(&webp[..4], b"RIFF");
        assert_eq!(&webp[8..12], b"WEBP");
    }

    #[test]
    fn parses_format_names() {
        assert_eq!(OutputFormat::parse("JPG").expect("jpg"), OutputFormat::Jpeg);
        assert_eq!(
            OutputFormat::parse("webp").expect("webp"),
            OutputFormat::Webp
        );
        assert!(OutputFormat::parse("bmp").is_err());
    }
}
