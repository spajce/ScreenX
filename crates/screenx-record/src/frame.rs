//! Frame extraction for the GIF recorder.
//!
//! pinray hands back display-sized BGRA frames; the recorder keeps only the
//! committed selection and scales it so a ten-second clip stays a few
//! megabytes. The conversion is deliberately plain: crop, RGBA, resize.

use pinray::{PixelFormat, Rect, VideoFrame};

use screenx_core::{Result, ScreenxError};

/// A frame cropped and scaled to the recorder's output size.
pub struct ScaledFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// H.264 wants even dimensions on both axes. Dropping the last column/row is
/// the cheapest honest crop: every remaining pixel keeps its position.
pub fn trim_to_even(frame: ScaledFrame) -> ScaledFrame {
    let width = (frame.width & !1).max(2);
    let height = (frame.height & !1).max(2);
    if width == frame.width && height == frame.height {
        return frame;
    }
    let row_len = frame.width as usize * 4;
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for row in frame.rgba.chunks_exact(row_len).take(height as usize) {
        rgba.extend_from_slice(&row[..width as usize * 4]);
    }
    ScaledFrame {
        width,
        height,
        rgba,
    }
}

/// Converts a pinray frame into a tight RGBA buffer, limited to `crop` and
/// scaled down so its longest edge is at most `max_edge`.
pub fn crop_and_scale(frame: &VideoFrame, crop: Rect, max_edge: u32) -> Result<ScaledFrame> {
    if frame.pixel_format != PixelFormat::Bgra8888 {
        return Err(ScreenxError::Capture(format!(
            "unsupported capture pixel format: {:?}",
            frame.pixel_format
        )));
    }

    let bytes = frame
        .to_tight_bytes()
        .ok_or_else(|| ScreenxError::Capture("capture frame was not host memory".into()))?;

    let left = crop.x.max(0) as u32;
    let top = crop.y.max(0) as u32;
    let right = (crop.x + crop.width as i32)
        .min(frame.width as i32)
        .max(left as i32);
    let bottom = (crop.y + crop.height as i32)
        .min(frame.height as i32)
        .max(top as i32);
    let width = right - left as i32;
    let height = bottom - top as i32;
    if width < 2 || height < 2 {
        return Err(ScreenxError::InvalidInput(
            "recording area is outside the display".into(),
        ));
    }

    let (crop_width, crop_height) = (width as u32, height as u32);
    let mut rgba = Vec::with_capacity(crop_width as usize * crop_height as usize * 4);
    for row in 0..crop_height {
        let source_row = (top + row) as usize * frame.width as usize;
        for column in 0..crop_width {
            let offset = (source_row + (left + column) as usize) * 4;
            rgba.extend_from_slice(&[bytes[offset + 2], bytes[offset + 1], bytes[offset], 255]);
        }
    }

    let longest = crop_width.max(crop_height);
    if longest <= max_edge {
        return Ok(trim_to_even(ScaledFrame {
            width: crop_width,
            height: crop_height,
            rgba,
        }));
    }

    let ratio = max_edge as f32 / longest as f32;
    // Even dimensions keep H.264 (yuv420p) happy for every frame, not just
    // the first one.
    let scaled_width = (((crop_width as f32 * ratio).round() as u32).max(2)) & !1;
    let scaled_height = (((crop_height as f32 * ratio).round() as u32).max(2)) & !1;
    let image = image::RgbaImage::from_raw(crop_width, crop_height, rgba)
        .ok_or_else(|| ScreenxError::Capture("crop buffer was the wrong length".into()))?;
    let resized = image::imageops::resize(
        &image,
        scaled_width,
        scaled_height,
        image::imageops::FilterType::Triangle,
    );
    Ok(ScaledFrame {
        width: scaled_width,
        height: scaled_height,
        rgba: resized.into_raw(),
    })
}

/// Scales a tightly packed RGBA image down to `max_edge` on its longest side.
///
/// Window grabs arrive as RGBA at physical resolution, so they skip the BGRA
/// conversion that [`crop_and_scale`] performs.
pub fn fit_rgba(width: u32, height: u32, rgba: Vec<u8>, max_edge: u32) -> Result<ScaledFrame> {
    if width < 2 || height < 2 {
        return Err(ScreenxError::InvalidInput(
            "a window frame must be at least 2x2 pixels".into(),
        ));
    }
    let longest = width.max(height);
    if longest <= max_edge {
        return Ok(ScaledFrame {
            width,
            height,
            rgba,
        });
    }

    let ratio = f64::from(max_edge) / f64::from(longest);
    let target_width = ((f64::from(width) * ratio).round() as u32).max(2) & !1;
    let target_height = ((f64::from(height) * ratio).round() as u32).max(2) & !1;
    let source = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| ScreenxError::InvalidInput("window frame buffer is too short".into()))?;
    let resized = image::imageops::resize(
        &source,
        target_width,
        target_height,
        image::imageops::FilterType::Triangle,
    );
    Ok(ScaledFrame {
        width: target_width,
        height: target_height,
        rgba: resized.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use pinray::{FrameData, VideoFrame};

    use super::*;

    fn frame(width: u32, height: u32, fill: [u8; 4]) -> VideoFrame {
        let mut data = Vec::new();
        for _ in 0..width * height {
            data.extend_from_slice(&fill);
        }
        VideoFrame {
            stream_time_ns: 0,
            sequence: 0,
            width,
            height,
            stride: width * 4,
            pixel_format: PixelFormat::Bgra8888,
            color_space: None,
            data: FrameData::Host(data),
            damage: None,
        }
    }

    #[test]
    fn crops_and_swaps_channels() {
        let frame = frame(4, 4, [10, 20, 30, 255]);
        let scaled = crop_and_scale(
            &frame,
            Rect {
                x: 1,
                y: 1,
                width: 2,
                height: 2,
            },
            800,
        )
        .unwrap();
        assert_eq!((scaled.width, scaled.height), (2, 2));
        assert_eq!(&scaled.rgba[..4], &[30, 20, 10, 255]);
    }

    #[test]
    fn clamps_crop_to_the_frame() {
        let frame = frame(8, 6, [0, 0, 0, 255]);
        let scaled = crop_and_scale(
            &frame,
            Rect {
                x: -4,
                y: 2,
                width: 40,
                height: 40,
            },
            800,
        )
        .unwrap();
        assert_eq!((scaled.width, scaled.height), (8, 4));
    }

    #[test]
    fn fits_window_frames_to_even_dimensions() {
        let source = vec![255_u8; 1001 * 501 * 4];
        let scaled = fit_rgba(1001, 501, source, 800).expect("scale");
        assert_eq!((scaled.width, scaled.height), (800, 400));
        assert_eq!(scaled.rgba.len(), 800 * 400 * 4);

        let small = fit_rgba(2, 2, vec![0_u8; 16], 800).expect("no-op");
        assert_eq!((small.width, small.height), (2, 2));
    }

    #[test]
    fn trims_odd_frames_to_even_dimensions() {
        let rgba: Vec<u8> = (0..15).flat_map(|_| [9u8, 8, 7, 255]).collect();
        let even = trim_to_even(ScaledFrame {
            rgba,
            width: 5,
            height: 3,
        });
        assert_eq!((even.width, even.height), (4, 2));
        assert_eq!(even.rgba.len(), 4 * 2 * 4);
        assert_eq!(&even.rgba[..4], &[9, 8, 7, 255]);
    }

    #[test]
    fn scales_down_to_the_edge_limit() {
        let frame = frame(400, 200, [0, 0, 0, 255]);
        let scaled = crop_and_scale(
            &frame,
            Rect {
                x: 0,
                y: 0,
                width: 400,
                height: 200,
            },
            200,
        )
        .unwrap();
        assert_eq!((scaled.width, scaled.height), (200, 100));
        assert_eq!(scaled.rgba.len(), 200 * 100 * 4);
    }
}
