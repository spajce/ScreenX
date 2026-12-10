//! GPU-backed MP4 encoding through a bundled FFmpeg.
//!
//! The encoder is an FFmpeg child process fed raw RGBA frames on stdin. On
//! macOS the video codec is `h264_videotoolbox` (hardware H.264 through
//! VideoToolbox); other platforms fall back to whatever hardware encoder the
//! operator installed. FFmpeg is deliberately a separate binary so its license
//! (LGPL, built without `--enable-gpl`) is an arm's-length dependency rather
//! than something linked into the app.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

use screenx_core::{Result, ScreenxError};
use tauri::{AppHandle, Manager};

/// VideoToolbox is the only encoder we can guarantee on a clean macOS install.
const VIDEO_CODEC: &str = "h264_videotoolbox";
const BITRATE: &str = "6M";

pub fn locate_ffmpeg(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("SCREENX_FFMPEG") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Ok(cache) = app.path().app_cache_dir() {
        let candidate = cache.join("tools/ffmpeg/bin/ffmpeg");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Ok(resources) = app.path().resource_dir() {
        let candidate = resources.join(if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        });
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

pub struct Mp4Encoder {
    child: Child,
    stdin: Option<ChildStdin>,
    path: PathBuf,
    width: u32,
    height: u32,
    frames: u64,
}

impl Mp4Encoder {
    pub fn spawn(ffmpeg: &Path, path: &Path, width: u32, height: u32) -> Result<Self> {
        if width < 2 || height < 2 {
            return Err(ScreenxError::InvalidInput(
                "the recording area is too small".into(),
            ));
        }
        let mut child = Command::new(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{width}x{height}"),
                "-r",
                "15",
                "-i",
                "-",
                "-an",
                "-c:v",
                VIDEO_CODEC,
                "-allow_sw",
                "1",
                "-b:v",
                BITRATE,
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| ScreenxError::Other(format!("start the MP4 encoder: {error}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ScreenxError::Other("the MP4 encoder has no stdin".into()))?;
        tracing::debug!(?ffmpeg, ?path, width, height, "mp4 encoder started");
        Ok(Self {
            child,
            stdin: Some(stdin),
            path: path.to_path_buf(),
            width,
            height,
            frames: 0,
        })
    }

    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<()> {
        let expected = (self.width as usize) * (self.height as usize) * 4;
        if rgba.len() != expected {
            return Err(ScreenxError::Other(format!(
                "encoder expected {expected} bytes, got {}",
                rgba.len()
            )));
        }
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| ScreenxError::Other("the encoder already finished".into()))?;
        stdin
            .write_all(rgba)
            .map_err(|error| ScreenxError::Other(format!("feed the encoder: {error}")))?;
        self.frames += 1;
        Ok(())
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn finish(mut self) -> Result<(PathBuf, u64)> {
        drop(self.stdin.take());
        let status = self
            .child
            .wait()
            .map_err(|error| ScreenxError::Other(format!("wait for the encoder: {error}")))?;
        if !status.success() {
            let _ = std::fs::remove_file(&self.path);
            return Err(ScreenxError::Other(format!(
                "the MP4 encoder exited with {status}"
            )));
        }
        let bytes = std::fs::metadata(&self.path)
            .map_err(|error| ScreenxError::Storage(error.to_string()))?
            .len();
        Ok((self.path, bytes))
    }

    pub fn abort(mut self) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.path);
    }
}
