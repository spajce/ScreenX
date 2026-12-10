use std::time::Duration;

use screenx_core::{Result, ScreenxError, Size};

pub mod frame;
pub mod gif_writer;

pub use frame::{ScaledFrame, crop_and_scale, fit_rgba, trim_to_even};
pub use gif_writer::GifWriter;

pub const MAX_DURATION_SECS: u64 = 30 * 60;
pub const MAX_FPS: u32 = 60;
pub const MAX_EDGE: u32 = 7_680;

/// GIF has hard caps so the file stays shareable and the encoder stays under a
/// few seconds; the UI offers "convert to video" instead of a spinning wheel.
pub const GIF_MAX_DURATION_SECS: u64 = 10;
pub const GIF_MAX_EDGE: u32 = 800;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordingFormat {
    Mp4,
    Gif,
}

impl RecordingFormat {
    /// MP4 is captured at 30 fps (a shareable 1080p frame rate); GIF keeps the
    /// smaller 15 fps budget because palette quantization is the bottleneck.
    pub fn frame_rate(self) -> u32 {
        match self {
            Self::Mp4 => 30,
            Self::Gif => 15,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncoderSettings {
    pub video_bitrate_kbps: u32,
    pub keyframe_interval_secs: u32,
}

impl EncoderSettings {
    /// Conservative defaults: 8 Mbps at 1080p scales with pixels, ~2 s GOPs.
    pub fn for_options(options: &RecordingOptions) -> Self {
        let pixels = u64::from(options.width) * u64::from(options.height);
        let bitrate = (pixels / 260).clamp(2_000, 40_000) as u32;
        Self {
            video_bitrate_kbps: match options.format {
                RecordingFormat::Mp4 => bitrate,
                // GIF is palette-based; the bitrate is informational only.
                RecordingFormat::Gif => 0,
            },
            keyframe_interval_secs: 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingOptions {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub max_duration_secs: u64,
    /// System-mix audio. Microphone capture is not exposed by the capture
    /// backend yet; the UI labels this toggle accordingly.
    pub capture_audio: bool,
    pub format: RecordingFormat,
}

impl RecordingOptions {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            fps: 30,
            max_duration_secs: MAX_DURATION_SECS,
            capture_audio: true,
            format: RecordingFormat::Mp4,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(ScreenxError::InvalidInput(
                "recording area must be non-empty".into(),
            ));
        }
        if self.width > MAX_EDGE || self.height > MAX_EDGE {
            return Err(ScreenxError::InvalidInput(format!(
                "recording area exceeds {MAX_EDGE}px"
            )));
        }
        if self.fps == 0 || self.fps > MAX_FPS {
            return Err(ScreenxError::InvalidInput(format!(
                "frame rate must be between 1 and {MAX_FPS}"
            )));
        }
        if self.max_duration_secs == 0 || self.max_duration_secs > MAX_DURATION_SECS {
            return Err(ScreenxError::InvalidInput(format!(
                "recording length must be between 1 and {MAX_DURATION_SECS} seconds"
            )));
        }
        Ok(())
    }

    /// H.264 encoders reject odd dimensions; the recorder pads up, never
    /// down, so the requested area is never clipped.
    pub fn even_dimensions(&self) -> Size {
        Size::new(self.width + self.width % 2, self.height + self.height % 2)
    }

    pub fn frame_interval(&self) -> Duration {
        if self.fps == 0 {
            return Duration::from_secs(1);
        }
        Duration::from_secs_f64(1.0 / f64::from(self.fps))
    }

    /// The pinray session delivers frames at no fixed cadence; the CFR adapter
    /// repeats or drops to hold this budget.
    pub fn gif_fits(&self) -> bool {
        self.max_duration_secs <= GIF_MAX_DURATION_SECS
            && self.width.max(self.height) <= GIF_MAX_EDGE
    }

    pub fn gif_warnings(&self) -> Vec<&'static str> {
        let mut warnings = Vec::new();
        if self.width.max(self.height) > GIF_MAX_EDGE {
            warnings.push("GIF output is capped at 800px on the long edge");
        }
        if self.max_duration_secs > GIF_MAX_DURATION_SECS {
            warnings.push("GIF output is capped at 10 seconds");
        }
        warnings
    }
}

impl Default for RecordingOptions {
    fn default() -> Self {
        Self::new(1920, 1080)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        RecordingOptions::default().validate().expect("valid");
    }

    #[test]
    fn rejects_out_of_range_inputs() {
        let options = RecordingOptions {
            fps: 0,
            ..Default::default()
        };
        assert_eq!(options.validate().unwrap_err().code(), "INVALID_INPUT");

        let options = RecordingOptions {
            fps: 144,
            ..Default::default()
        };
        assert!(options.validate().is_err());

        let options = RecordingOptions {
            max_duration_secs: MAX_DURATION_SECS + 1,
            ..Default::default()
        };
        assert!(options.validate().is_err());

        let options = RecordingOptions {
            width: 0,
            ..Default::default()
        };
        assert!(options.validate().is_err());
    }

    #[test]
    fn rounds_dimensions_up_to_even() {
        let options = RecordingOptions::new(1919, 1081);
        assert_eq!(options.even_dimensions(), Size::new(1920, 1082));
        let even = RecordingOptions::new(1920, 1080);
        assert_eq!(even.even_dimensions(), Size::new(1920, 1080));
    }

    #[test]
    fn frame_budget_matches_fps() {
        let options = RecordingOptions {
            fps: 30,
            ..Default::default()
        };
        // 1/30s = 33.33ms; the adapter compares with a tolerance, not equality.
        let interval = options.frame_interval();
        assert!(interval > Duration::from_millis(33));
        assert!(interval < Duration::from_millis(34));
    }

    #[test]
    fn gif_caps_are_enforced() {
        let mut options = RecordingOptions {
            format: RecordingFormat::Gif,
            ..Default::default()
        };
        assert!(!options.gif_fits());

        options.width = 800;
        options.height = 600;
        options.max_duration_secs = 10;
        assert!(options.gif_fits());
        assert!(options.gif_warnings().is_empty());

        options.max_duration_secs = 11;
        assert_eq!(options.gif_warnings().len(), 1);
    }

    #[test]
    fn bitrate_scales_with_pixels() {
        let small = EncoderSettings::for_options(&RecordingOptions::new(1280, 720));
        let large = EncoderSettings::for_options(&RecordingOptions::new(3840, 2160));
        assert!(large.video_bitrate_kbps > small.video_bitrate_kbps);
        assert!(small.video_bitrate_kbps >= 2_000);
    }
}
