//! QR scanning and generation.
//!
//! Detection uses rxing's decoders over a luminance copy of the pixels. Because
//! captures are usually large, callers should crop to the region they care
//! about first; a full 4K frame decodes but costs more than it needs to.

use image::{Rgba, RgbaImage};
use rxing::BarcodeFormat;
use rxing::Writer;
use screenx_core::{Result, ScreenxError};

/// A single decoded QR symbol.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrDetection {
    pub text: String,
    /// Barcode format reported by the decoder, e.g. `QR_CODE`.
    pub format: String,
}

/// Decodes the first QR symbol in `image`.
///
/// Returns `Ok(None)` when the image contains no readable symbol; errors are
/// reserved for inputs the decoder cannot handle at all.
pub fn scan(image: &RgbaImage) -> Result<Option<QrDetection>> {
    let (width, height) = image.dimensions();
    if width < 16 || height < 16 {
        return Ok(None);
    }

    let luma: Vec<u8> = image::DynamicImage::ImageRgba8(image.clone())
        .to_luma8()
        .into_raw();

    match rxing::helpers::detect_in_luma(luma, width, height, Some(BarcodeFormat::QR_CODE)) {
        Ok(result) => Ok(Some(QrDetection {
            text: result.getText().to_owned(),
            format: "QR_CODE".to_owned(),
        })),
        Err(_) => Ok(None),
    }
}

/// Renders `text` as an opaque black-on-white QR PNG-friendly image.
pub fn generate(text: &str, size: u32) -> Result<RgbaImage> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ScreenxError::InvalidInput(
            "Enter some text or a link to encode.".into(),
        ));
    }

    let size = size.clamp(128, 2048);
    let matrix = rxing::qrcode::QRCodeWriter
        .encode(text, &BarcodeFormat::QR_CODE, size as i32, size as i32)
        .map_err(|error| ScreenxError::Other(format!("could not encode the QR code: {error}")))?;

    let (width, height) = (matrix.width(), matrix.height());
    let mut image = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]));
    for y in 0..height {
        for x in 0..width {
            if matrix.get(x, y) {
                image.put_pixel(x, y, Rgba([18, 18, 22, 255]));
            }
        }
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_codes_scan_back() {
        let image = generate("https://screenx.app/hello?x=1", 320).expect("generate");
        let detection = scan(&image).expect("scan").expect("a symbol");
        assert_eq!(detection.text, "https://screenx.app/hello?x=1");
        assert_eq!(detection.format, "QR_CODE");
    }

    #[test]
    fn blank_frames_have_no_symbol() {
        let image = RgbaImage::from_pixel(320, 320, Rgba([255, 255, 255, 255]));
        assert!(scan(&image).expect("scan").is_none());
    }

    #[test]
    fn rejects_empty_text() {
        assert!(generate("   ", 256).is_err());
    }

    #[test]
    fn clamps_generation_size() {
        let image = generate("x", 1).expect("generate");
        assert!(image.width() >= 128);
    }
}
