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
    pub fn spawn(ffmpeg: &Path, path: &Path, width: u32, height: u32, fps: u32) -> Result<Self> {
        if width < 2 || height < 2 {
            return Err(ScreenxError::InvalidInput(
                "the recording area is too small".into(),
            ));
        }
        let mut args: Vec<String> = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-y".into(),
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "rgba".into(),
            "-s".into(),
            format!("{width}x{height}"),
            "-r".into(),
            fps.to_string(),
            "-i".into(),
            "-".into(),
            "-an".into(),
            "-c:v".into(),
            VIDEO_CODEC.into(),
            "-allow_sw".into(),
            "1".into(),
            "-b:v".into(),
            BITRATE.into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-movflags".into(),
            "+faststart".into(),
        ];
        args.push(path.display().to_string());
        let mut child = Command::new(ffmpeg)
            .args(&args)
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
        tracing::debug!(
            frames = self.frames,
            ?status,
            path = %self.path.display(),
            "mp4 encoder finished"
        );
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

/// Muxes a spooled WAV track into an already encoded video without re-encoding
/// the picture. FFmpeg's native AAC encoder is used, which keeps the build LGPL.
pub fn remux_audio(ffmpeg: &Path, video: &Path, audio: &Path) -> Result<PathBuf> {
    let muxed = video.with_extension("muxing.mp4");
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(video)
        .arg("-i")
        .arg(audio)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-shortest",
            "-movflags",
            "+faststart",
        ])
        .arg(&muxed)
        .output()
        .map_err(|error| ScreenxError::Other(format!("start the audio muxer: {error}")))?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&muxed);
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim().lines().last().unwrap_or("unknown error");
        return Err(ScreenxError::Other(format!(
            "could not mux the system audio: {detail}"
        )));
    }
    std::fs::rename(&muxed, video)
        .map_err(|error| ScreenxError::Storage(format!("replace the recording: {error}")))?;
    tracing::info!(?video, "system audio muxed into the recording");
    Ok(video.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::remux_audio;
    use std::io::Write;
    use std::path::PathBuf;

    fn ffmpeg() -> Option<PathBuf> {
        if let Ok(path) = std::env::var("SCREENX_FFMPEG") {
            let path = PathBuf::from(path);
            if path.is_file() {
                return Some(path);
            }
        }
        let home = std::env::var_os("HOME")?;
        let candidate =
            PathBuf::from(home).join("Library/Caches/app.screenx.desktop/tools/ffmpeg/bin/ffmpeg");
        candidate.is_file().then_some(candidate)
    }

    fn write_wav(path: &std::path::Path) {
        let rate = 48_000u32;
        let channels = 2u16;
        let frames = rate / 2;
        let data_len = frames * u32::from(channels) * 2;
        let mut file = std::fs::File::create(path).expect("create wav");
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + data_len).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16u32.to_le_bytes()).unwrap();
        file.write_all(&1u16.to_le_bytes()).unwrap();
        file.write_all(&channels.to_le_bytes()).unwrap();
        file.write_all(&rate.to_le_bytes()).unwrap();
        file.write_all(&(rate * u32::from(channels) * 2).to_le_bytes())
            .unwrap();
        file.write_all(&(channels * 2).to_le_bytes()).unwrap();
        file.write_all(&16u16.to_le_bytes()).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&data_len.to_le_bytes()).unwrap();
        let mut tone = Vec::with_capacity(data_len as usize);
        for index in 0..frames {
            let sample = ((index as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin()
                * 6000.0) as i16;
            tone.extend_from_slice(&sample.to_le_bytes());
            tone.extend_from_slice(&sample.to_le_bytes());
        }
        file.write_all(&tone).unwrap();
    }

    fn write_video(ffmpeg: &std::path::Path, path: &std::path::Path) {
        let mut child = std::process::Command::new(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-s",
                "320x240",
                "-r",
                "15",
                "-i",
                "-",
                "-c:v",
                "h264_videotoolbox",
                "-allow_sw",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(path)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("start test video encoder");
        let mut stdin = child.stdin.take().expect("stdin");
        let frame = vec![30u8; 320 * 240 * 3];
        for _ in 0..15 {
            stdin.write_all(&frame).expect("write frame");
        }
        drop(stdin);
        let status = child.wait().expect("wait for encoder");
        assert!(status.success(), "test video encode failed");
    }

    #[test]
    #[ignore = "requires the bundled FFmpeg build"]
    fn remuxes_audio_into_a_video() {
        let Some(ffmpeg) = ffmpeg() else {
            eprintln!("skipping: no FFmpeg found");
            return;
        };
        let dir = std::env::temp_dir().join("screenx-mux-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create test dir");
        let video = dir.join("clip.mp4");
        let wav = dir.join("clip.wav");

        write_video(&ffmpeg, &video);
        write_wav(&wav);
        assert!(std::fs::metadata(&video).expect("video").len() > 0);

        let output = remux_audio(&ffmpeg, &video, &wav).expect("remux should succeed");
        let probe = std::process::Command::new(&ffmpeg)
            .args(["-hide_banner", "-i"])
            .arg(&output)
            .output()
            .expect("probe output");
        let stderr = String::from_utf8_lossy(&probe.stderr);
        assert!(
            stderr.contains("Audio: aac"),
            "expected an AAC stream, got: {stderr}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
