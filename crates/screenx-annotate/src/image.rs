//! A plain RGBA image buffer owned by the annotation pipeline.
//!
//! The capture crate has its own buffer type; conversion happens at the
//! command boundary so this crate stays independent of the capture backends.

use screenx_core::{Rect, ScreenxError};

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl CanvasImage {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> screenx_core::Result<Self> {
        let expected = width as usize * height as usize * 4;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err(ScreenxError::InvalidInput(
                "image dimensions do not match the pixel buffer".into(),
            ));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn filled(width: u32, height: u32, color: [u8; 4]) -> Self {
        let mut rgba = vec![0; width as usize * height as usize * 4];
        for pixel in rgba.as_chunks_mut::<4>().0 {
            *pixel = color;
        }
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba
            .get(index..index + 4)
            .map(|pixel| [pixel[0], pixel[1], pixel[2], pixel[3]])
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x < self.width && y < self.height {
            let index = (y as usize * self.width as usize + x as usize) * 4;
            self.rgba[index..index + 4].copy_from_slice(&color);
        }
    }

    /// Crop to `rect` (clamped to the image).
    pub fn cropped(&self, rect: Rect) -> screenx_core::Result<Self> {
        let rect = rect
            .intersect(&self.bounds())
            .filter(|rect| !rect.is_empty())
            .ok_or_else(|| ScreenxError::InvalidInput("crop lies outside the image".into()))?;
        let mut rgba = Vec::with_capacity(rect.width as usize * rect.height as usize * 4);
        for y in 0..rect.height {
            let source_y = rect.y as u32 + y;
            let start = ((source_y as usize * self.width as usize) + rect.x as usize) * 4;
            rgba.extend_from_slice(&self.rgba[start..start + rect.width as usize * 4]);
        }
        Ok(Self {
            width: rect.width,
            height: rect.height,
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(width: u32, height: u32) -> CanvasImage {
        let mut image = CanvasImage::filled(width, height, [0, 0, 0, 255]);
        for y in 0..height {
            for x in 0..width {
                let value = if (x / 4 + y / 4) % 2 == 0 { 240 } else { 10 };
                image.set_pixel(x, y, [value, value, value, 255]);
            }
        }
        image
    }

    #[test]
    fn new_rejects_mismatched_buffers() {
        assert!(CanvasImage::new(2, 2, vec![0; 15]).is_err());
        assert!(CanvasImage::new(2, 2, vec![0; 16]).is_ok());
    }

    #[test]
    fn crop_returns_the_requested_region() {
        let image = checker(8, 8);
        let crop = image.cropped(Rect::new(2, 2, 4, 4)).expect("crop");
        assert_eq!((crop.width, crop.height), (4, 4));
        assert_eq!(crop.pixel(0, 0), image.pixel(2, 2));
        assert_eq!(crop.pixel(3, 3), image.pixel(5, 5));
    }

    #[test]
    fn crop_outside_the_image_is_rejected() {
        let image = checker(4, 4);
        assert!(image.cropped(Rect::new(10, 10, 4, 4)).is_err());
    }
}
