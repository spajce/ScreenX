//! Subject cutouts: keep the salient foreground and make the rest transparent.
//!
//! On macOS this uses Vision's foreground-instance mask (the same on-device
//! segmentation behind subject lifting), so it needs no downloaded model.
//! Everywhere else it runs a small U²-Net model through RTen (see
//! [`crate::segment`]), downloaded once on first use.

use std::path::Path;

use image::RgbaImage;
use screenx_core::{Result, ScreenxError};

/// Return the image with everything but detected subjects erased to alpha 0.
pub fn remove_background(image: &RgbaImage, models_dir: &Path) -> Result<RgbaImage> {
    if image.width() == 0 || image.height() == 0 {
        return Err(ScreenxError::InvalidInput("image is empty".into()));
    }
    #[cfg(target_os = "macos")]
    {
        let _ = models_dir;
        platform::subject_cutout(image)
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::segment::subject_cutout(image, models_dir)
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // Vision and Core Video interop is inherently unsafe.
mod platform {
    use std::io::Cursor;

    use image::{ImageFormat, RgbaImage};
    use objc2::AllocAnyThread;
    use objc2::rc::autoreleasepool;
    use objc2::runtime::AnyObject;
    use objc2_core_video::{
        CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
        CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
        CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_OneComponent8,
        kCVPixelFormatType_OneComponent32Float,
    };
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSString};
    use objc2_vision::{VNGenerateForegroundInstanceMaskRequest, VNImageRequestHandler, VNRequest};

    use screenx_core::{Result, ScreenxError};

    /// Ask Vision for one shot of foreground segmentation and apply the mask.
    pub(super) fn subject_cutout(image: &RgbaImage) -> Result<RgbaImage> {
        let mut png = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .map_err(|error| invalid(format!("prepare image for Vision: {error}")))?;

        // SAFETY: every object below is created and dropped inside this pool;
        // the returned image owns its pixels before the pool drains.
        autoreleasepool(|_| unsafe {
            let data = NSData::with_bytes(&png);
            let options = NSDictionary::<NSString, AnyObject>::new();
            let handler = VNImageRequestHandler::initWithData_options(
                VNImageRequestHandler::alloc(),
                &data,
                &options,
            );

            let request = VNGenerateForegroundInstanceMaskRequest::new();
            let request_ref: &VNRequest = &request;
            let requests = NSArray::from_slice(&[request_ref]);
            handler
                .performRequests_error(&requests)
                .map_err(|error| invalid(format!("Vision request failed: {}", describe(&error))))?;

            let results = request.results().ok_or_else(no_subject)?;
            let observation = results.iter().next().ok_or_else(no_subject)?;
            let instances = observation.allInstances();
            if instances.count() == 0 {
                return Err(no_subject());
            }
            let mask = observation
                .generateScaledMaskForImageForInstances_fromRequestHandler_error(
                    &instances, &handler,
                )
                .map_err(|error| invalid(format!("Vision mask failed: {}", describe(&error))))?;

            let coverage = read_mask(&mask)?;
            Ok(super::apply_mask(image, &coverage))
        })
    }

    /// One 0–255 coverage value per pixel, row-major.
    fn read_mask(mask: &objc2_core_video::CVPixelBuffer) -> Result<Vec<u8>> {
        let width = CVPixelBufferGetWidth(mask);
        let height = CVPixelBufferGetHeight(mask);
        let row_bytes = CVPixelBufferGetBytesPerRow(mask);
        let format = CVPixelBufferGetPixelFormatType(mask);
        if width == 0 || height == 0 {
            return Err(invalid("Vision returned an empty mask"));
        }
        if unsafe { CVPixelBufferLockBaseAddress(mask, CVPixelBufferLockFlags::ReadOnly) } != 0 {
            return Err(invalid("Vision mask could not be locked"));
        }
        let base = CVPixelBufferGetBaseAddress(mask) as *const u8;
        if base.is_null() {
            unsafe { CVPixelBufferUnlockBaseAddress(mask, CVPixelBufferLockFlags::ReadOnly) };
            return Err(invalid("Vision mask has no pixels"));
        }

        let mut coverage = vec![0u8; width * height];
        // SAFETY: the buffer is locked read-only for `width * height` pixels and
        // every read stays inside `row_bytes` of its row.
        unsafe {
            for y in 0..height {
                let row = std::slice::from_raw_parts(base.add(y * row_bytes), row_bytes);
                for x in 0..width {
                    coverage[y * width + x] = match format {
                        one if one == kCVPixelFormatType_OneComponent8 => row[x],
                        one if one == kCVPixelFormatType_OneComponent32Float => {
                            let value = f32::from_ne_bytes([
                                row[x * 4],
                                row[x * 4 + 1],
                                row[x * 4 + 2],
                                row[x * 4 + 3],
                            ]);
                            (value.clamp(0.0, 1.0) * 255.0).round() as u8
                        }
                        _ => {
                            CVPixelBufferUnlockBaseAddress(mask, CVPixelBufferLockFlags::ReadOnly);
                            return Err(invalid("Vision returned an unsupported mask format"));
                        }
                    };
                }
            }
        }
        unsafe { CVPixelBufferUnlockBaseAddress(mask, CVPixelBufferLockFlags::ReadOnly) };
        Ok(coverage)
    }

    fn describe(error: &NSError) -> String {
        error.localizedDescription().to_string()
    }

    fn invalid(message: impl Into<String>) -> ScreenxError {
        ScreenxError::InvalidInput(message.into())
    }

    fn no_subject() -> ScreenxError {
        ScreenxError::InvalidInput(
            "No clear subject found. Try a crop with one object against a plain background.".into(),
        )
    }
}

/// Multiply each pixel's alpha by its coverage value.
#[cfg(target_os = "macos")]
fn apply_mask(image: &RgbaImage, coverage: &[u8]) -> RgbaImage {
    let mut out = image.clone();
    for (index, pixel) in out.pixels_mut().enumerate() {
        let alpha = u32::from(pixel[3]) * u32::from(coverage[index]) / 255;
        *pixel = image::Rgba([pixel[0], pixel[1], pixel[2], alpha as u8]);
    }
    out
}

/// Corner test that the mask math keeps covered pixels and clears the rest.
#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    fn apply_alpha(image: &RgbaImage, mask: &[u8]) -> RgbaImage {
        let mut out = image.clone();
        for (index, pixel) in out.pixels_mut().enumerate() {
            let alpha = u32::from(pixel[3]) * u32::from(mask[index]) / 255;
            *pixel = Rgba([pixel[0], pixel[1], pixel[2], alpha as u8]);
        }
        out
    }

    /// Manual check against a real photo: `CUTOUT_IN=… CUTOUT_OUT=… cargo test
    /// -p screenx-vision manual_cutout -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn manual_cutout() {
        let input = std::env::var("CUTOUT_IN").expect("CUTOUT_IN");
        let output = std::env::var("CUTOUT_OUT").expect("CUTOUT_OUT");
        let models = std::env::var("CUTOUT_MODELS").expect("CUTOUT_MODELS");
        let image = image::open(&input).expect("open input").to_rgba8();
        let started = std::time::Instant::now();
        let cutout =
            super::remove_background(&image, std::path::Path::new(&models)).expect("cutout");
        let kept = cutout.pixels().filter(|pixel| pixel[3] > 0).count();
        println!(
            "cutout {}x{} kept {:.1}% in {:?}",
            cutout.width(),
            cutout.height(),
            100.0 * kept as f64 / f64::from(cutout.width() * cutout.height()),
            started.elapsed()
        );
        cutout.save(&output).expect("save");
    }

    #[test]
    fn mask_keeps_and_clears_alpha() {
        let image = RgbaImage::from_pixel(2, 1, Rgba([200, 100, 50, 255]));
        let out = apply_alpha(&image, &[255, 0]);
        assert_eq!(out.get_pixel(0, 0)[3], 255);
        assert_eq!(out.get_pixel(1, 0)[3], 0);
        assert_eq!(out.get_pixel(0, 0)[0], 200);
    }
}
