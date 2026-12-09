use std::path::Path;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use xcap::Monitor;

use screenx_core::{Rect, Result, ScreenxError};

/// Raw RGBA8 pixels, top-left origin, no row padding.
#[derive(Clone, PartialEq, Eq)]
pub struct RasterImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for RasterImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RasterImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.rgba.len())
            .finish()
    }
}

impl RasterImage {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self> {
        let expected = usize::try_from(width)
            .ok()
            .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| ScreenxError::InvalidInput("image dimensions overflow".into()))?;

        if rgba.len() != expected {
            return Err(ScreenxError::InvalidInput(format!(
                "expected {expected} RGBA bytes, got {}",
                rgba.len()
            )));
        }

        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// Crops in image-local physical pixels; out-of-bounds rects are clamped,
    /// fully-outside rects yield `None`.
    pub fn crop(&self, rect: Rect) -> Option<RasterImage> {
        let bounds = Rect::new(0, 0, self.width, self.height);
        let rect = rect.intersect(&bounds)?;
        if rect.is_empty() {
            return None;
        }

        let row_bytes = usize::try_from(self.width).ok()? * 4;
        let mut out = Vec::with_capacity(rect.width as usize * rect.height as usize * 4);

        for row in 0..rect.height {
            let source_y = u32::try_from(rect.y).ok()? + row;
            let start = source_y as usize * row_bytes + rect.x as usize * 4;
            let end = start + rect.width as usize * 4;
            out.extend_from_slice(&self.rgba[start..end]);
        }

        RasterImage::new(rect.width, rect.height, out).ok()
    }

    /// Encodes PNG with a fast setting: overlay frames are short-lived and the
    /// user is waiting on this write, so speed wins over a few saved bytes.
    pub fn write_png(&self, path: &Path) -> Result<()> {
        let file = std::fs::File::create(path).map_err(|error| {
            ScreenxError::Storage(format!("create {}: {error}", path.display()))
        })?;
        let encoder = PngEncoder::new_with_quality(
            std::io::BufWriter::new(file),
            CompressionType::Fast,
            FilterType::Sub,
        );
        encoder
            .write_image(
                &self.rgba,
                self.width,
                self.height,
                ExtendedColorType::Rgba8,
            )
            .map_err(|error| ScreenxError::Storage(format!("write {}: {error}", path.display())))
    }

    /// One RGBA pixel in image-local physical coordinates.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba
            .get(index..index + 4)
            .map(|pixel| [pixel[0], pixel[1], pixel[2], pixel[3]])
    }
}

/// Grabs a monitor once. The overlay keeps this frame; it must not re-grab.
pub fn capture_monitor(id: u32) -> Result<RasterImage> {
    let monitors = Monitor::all().map_err(|error| ScreenxError::Capture(error.to_string()))?;
    let monitor = monitors
        .into_iter()
        .find(|monitor| monitor.id().is_ok_and(|candidate| candidate == id))
        .ok_or(ScreenxError::MonitorNotFound(id))?;

    let image = monitor
        .capture_image()
        .map_err(|error| ScreenxError::Capture(error.to_string()))?;

    let width = image.width();
    let height = image.height();
    RasterImage::new(width, height, image.into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkerboard(width: u32, height: u32) -> RasterImage {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let value = (x * 10 + y) as u8;
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        RasterImage::new(width, height, rgba).expect("valid image")
    }

    #[test]
    fn rejects_wrong_buffer_length() {
        let error = RasterImage::new(2, 2, vec![0; 15]).unwrap_err();
        assert_eq!(error.code(), "INVALID_INPUT");
    }

    #[test]
    fn crop_reads_row_major_pixels() {
        let image = checkerboard(4, 3);
        let cropped = image.crop(Rect::new(1, 1, 2, 2)).expect("crop");
        assert_eq!((cropped.width, cropped.height), (2, 2));
        assert_eq!(cropped.rgba.len(), 16);
        // (1,1) -> 11; (2,1) -> 21; (1,2) -> 12; (2,2) -> 22
        assert_eq!(&cropped.rgba[0..4], &[11, 11, 11, 255]);
        assert_eq!(&cropped.rgba[4..8], &[21, 21, 21, 255]);
        assert_eq!(&cropped.rgba[8..12], &[12, 12, 12, 255]);
    }

    #[test]
    fn crop_clamps_and_rejects_outside() {
        let image = checkerboard(4, 3);
        let clamped = image.crop(Rect::new(2, 2, 10, 10)).expect("clamped");
        assert_eq!((clamped.width, clamped.height), (2, 1));
        assert!(image.crop(Rect::new(4, 0, 2, 2)).is_none());
    }

    #[test]
    fn pixel_is_bounds_checked() {
        let image = checkerboard(4, 3);
        assert_eq!(image.pixel(1, 1), Some([11, 11, 11, 255]));
        assert_eq!(image.pixel(4, 0), None);
    }
}
