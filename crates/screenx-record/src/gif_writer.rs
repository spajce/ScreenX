//! Streaming GIF encoding for the recorder.
//!
//! Frames are written as they arrive instead of being buffered in memory, so a
//! ten-second clip costs one frame of RAM and the file stays watchable even if
//! the app is killed mid-recording (the trailer is the only thing missing).

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use screenx_core::{Result, ScreenxError};

pub struct GifWriter {
    encoder: gif::Encoder<BufWriter<File>>,
    width: u16,
    height: u16,
    delay_centiseconds: u16,
    path: PathBuf,
    frames: u64,
}

impl GifWriter {
    /// Creates the encoder and its output file. `fps` becomes a fixed frame
    /// delay; the recorder keeps real time by duplicating frames when the
    /// display produces fewer than `fps` updates.
    pub fn create(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self> {
        if width < 2 || height < 2 || width > u16::MAX as u32 || height > u16::MAX as u32 {
            return Err(ScreenxError::InvalidInput(format!(
                "cannot write a {width} × {height} GIF"
            )));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                ScreenxError::Storage(format!("create {}: {error}", parent.display()))
            })?;
        }

        let file = File::create(path).map_err(|error| {
            ScreenxError::Storage(format!("create {}: {error}", path.display()))
        })?;
        let mut encoder = gif::Encoder::new(BufWriter::new(file), width as u16, height as u16, &[])
            .map_err(|error| ScreenxError::Storage(format!("start GIF: {error}")))?;
        encoder
            .set_repeat(gif::Repeat::Infinite)
            .map_err(|error| ScreenxError::Storage(format!("start GIF: {error}")))?;

        Ok(Self {
            encoder,
            width: width as u16,
            height: height as u16,
            delay_centiseconds: (100.0 / f64::from(fps.clamp(1, 50)))
                .round()
                .clamp(2.0, 655.35) as u16,
            path: path.to_path_buf(),
            frames: 0,
        })
    }

    pub fn width(&self) -> u32 {
        self.width as u32
    }

    pub fn height(&self) -> u32 {
        self.height as u32
    }

    /// How many frames fit a duration at this writer's delay.
    pub fn frames_for_seconds(&self, seconds: u64) -> u64 {
        (seconds * 1000) / (u64::from(self.delay_centiseconds) * 10)
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Quantizes one RGBA frame and appends it. The buffer is reused by the
    /// encoder, so pass a mutable slice.
    pub fn write_rgba(&mut self, rgba: &mut [u8]) -> Result<()> {
        self.write_rgba_with_delay(rgba, self.delay_centiseconds)
    }

    /// Writes a frame with its own delay (10 ms units), so playback follows
    /// wall-clock time even when encoder throughput varies.
    pub fn write_rgba_with_delay(
        &mut self,
        rgba: &mut [u8],
        delay_centiseconds: u16,
    ) -> Result<()> {
        let expected = self.width as usize * self.height as usize * 4;
        if rgba.len() < expected {
            return Err(ScreenxError::InvalidInput(format!(
                "GIF frame is {} bytes, expected {expected}",
                rgba.len()
            )));
        }
        let mut frame = gif::Frame::from_rgba_speed(self.width, self.height, rgba, 20);
        frame.delay = delay_centiseconds;
        frame.dispose = gif::DisposalMethod::Background;
        self.encoder
            .write_frame(&frame)
            .map_err(|error| ScreenxError::Storage(format!("write GIF frame: {error}")))?;
        self.frames += 1;
        Ok(())
    }

    /// Writes the trailer and returns the finished file size in bytes.
    pub fn finish(self) -> Result<(PathBuf, u64)> {
        let path = self.path;
        let mut writer = self
            .encoder
            .into_inner()
            .map_err(|error| ScreenxError::Storage(format!("finish GIF: {error}")))?;
        use std::io::Write;
        writer
            .flush()
            .map_err(|error| ScreenxError::Storage(format!("flush GIF: {error}")))?;
        let bytes = writer
            .get_ref()
            .metadata()
            .map(|meta| meta.len())
            .unwrap_or(0);
        Ok((path, bytes))
    }

    /// Drops the encoder without writing the trailer; the partial file is
    /// removed by the caller.
    pub fn abandon(self) -> PathBuf {
        drop(self.encoder);
        self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("screenx-gif-{name}-{}.gif", std::process::id()))
    }

    #[test]
    fn writes_a_playable_container() {
        let path = temp_path("playable");
        let mut writer = GifWriter::create(&path, 8, 6, 15).unwrap();
        let mut frame = vec![0u8; 8 * 6 * 4];
        for pixel in frame.as_chunks_mut::<4>().0 {
            *pixel = [255, 0, 0, 255];
        }
        writer.write_rgba(&mut frame).unwrap();
        writer.write_rgba(&mut frame).unwrap();
        let (path, bytes) = writer.finish().unwrap();
        let data = std::fs::read(&path).unwrap();
        assert!(data.starts_with(b"GIF89a"));
        assert_eq!(bytes as usize, data.len());
        assert!(data.len() > 100);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_tiny_canvases() {
        let path = temp_path("tiny");
        assert!(GifWriter::create(&path, 1, 1, 15).is_err());
        let _ = std::fs::remove_file(path);
    }
}
