//! MP4 encoding through a bundled FFmpeg, with the platform's hardware encoder
//! when the build exposes one.
//!
//! The encoder is an FFmpeg child process fed raw RGBA frames on stdin. The
//! codec is the best LGPL-safe encoder this build exposes: VideoToolbox on
//! macOS, Media Foundation on Windows, NVENC on Linux, and FFmpeg's native
//! `mpeg4` whenever no hardware encoder is available. FFmpeg is deliberately a
//! separate binary so its license (LGPL, built without `--enable-gpl`) is an
//! arm's-length dependency rather than something linked into the app.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::OnceLock;
use std::thread::JoinHandle;

use screenx_core::{Result, ScreenxError};
use tauri::{AppHandle, Manager};

const BITRATE: &str = "6M";

/// Preferred video encoders per platform, most capable first. Every entry is
/// LGPL in a build without `--enable-gpl`: the hardware encoders ship with
/// FFmpeg itself and `mpeg4` is FFmpeg's own MPEG-4 Part 2 encoder. `mpeg4` is
/// the last resort because it is always compiled in, so a recording never fails
/// for want of an encoder.
#[cfg(target_os = "macos")]
const PREFERRED_CODECS: &[&str] = &["h264_videotoolbox", "mpeg4"];
#[cfg(target_os = "windows")]
const PREFERRED_CODECS: &[&str] = &["h264_mf", "mpeg4"];
#[cfg(all(unix, not(target_os = "macos")))]
const PREFERRED_CODECS: &[&str] = &["h264_nvenc", "h264_vaapi", "mpeg4"];

fn executable_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

/// FFmpeg runs headless: without this flag Windows flashes a console window for
/// every encoder, probe, and mux.
pub fn ffmpeg_command(ffmpeg: &Path) -> Command {
    #[cfg(windows)]
    let mut command = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let command = Command::new(ffmpeg);
    command
}

/// The encoder this build will use, resolved once by asking the binary what it
/// lists. Probing beats a compiled-in guess: a build without Media Foundation
/// still records with `mpeg4` instead of failing at the first frame.
pub fn video_codec(ffmpeg: &Path) -> &'static str {
    static CHOSEN: OnceLock<&'static str> = OnceLock::new();
    CHOSEN.get_or_init(|| {
        let listed = list_encoders(ffmpeg);
        for candidate in PREFERRED_CODECS {
            if listed.iter().any(|name| name == candidate) {
                tracing::info!(encoder = candidate, "using video encoder");
                return *candidate;
            }
        }
        tracing::warn!("no preferred encoder listed; recording with mpeg4");
        "mpeg4"
    })
}

fn list_encoders(ffmpeg: &Path) -> Vec<String> {
    let Ok(output) = ffmpeg_command(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1).map(str::to_owned))
        .collect()
}

pub fn locate_ffmpeg(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("SCREENX_FFMPEG") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }

    let name = executable_name();
    if let Ok(cache) = app.path().app_cache_dir() {
        for relative in ["tools/ffmpeg/bin", "tools/ffmpeg"] {
            let candidate = cache.join(relative).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if let Ok(resources) = app.path().resource_dir() {
        // The staging scripts map `resources/ffmpeg` to a bundle directory, so
        // the binary sits one level down; older builds put it at the root.
        for relative in ["ffmpeg", "ffmpeg/bin"] {
            let candidate = resources.join(relative).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let flat = resources.join(name);
        if flat.is_file() {
            return Some(flat);
        }
    }

    None
}

/// The error a start or trim surfaces when no FFmpeg build can be found.
pub fn missing_encoder_error() -> ScreenxError {
    ScreenxError::Other(
        "The MP4 encoder is not installed. Set SCREENX_FFMPEG to an LGPL FFmpeg build that includes an H.264 encoder."
            .into(),
    )
}

pub struct Mp4Encoder {
    child: Child,
    stdin: Option<ChildStdin>,
    errors: Option<JoinHandle<String>>,
    codec: &'static str,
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
        let codec = video_codec(ffmpeg);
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
            codec.into(),
        ];
        if codec == "h264_videotoolbox" {
            // Let VideoToolbox fall back to a software encoder when the
            // machine has no hardware unit.
            args.push("-allow_sw".into());
            args.push("1".into());
        }
        args.extend([
            "-b:v".into(),
            BITRATE.into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-movflags".into(),
            "+faststart".into(),
        ]);
        args.push(path.display().to_string());
        let mut child = ffmpeg_command(ffmpeg)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| ScreenxError::Other(format!("start the MP4 encoder: {error}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ScreenxError::Other("the MP4 encoder has no stdin".into()))?;
        // Drain stderr on its own thread: FFmpeg reports encoder failures there
        // and a full pipe would otherwise stall the child mid-recording.
        let errors = child.stderr.take().map(|mut stderr| {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = stderr.read_to_string(&mut text);
                text
            })
        });
        tracing::debug!(?ffmpeg, ?path, width, height, codec, "mp4 encoder started");
        Ok(Self {
            child,
            stdin: Some(stdin),
            errors,
            codec,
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

    /// Everything FFmpeg wrote to stderr. The last line names the cause when
    /// the encoder dies, so it travels with the error instead of being dropped.
    fn take_errors(&mut self) -> String {
        self.errors
            .take()
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default()
    }

    pub fn finish(mut self) -> Result<(PathBuf, u64)> {
        drop(self.stdin.take());
        let status = self
            .child
            .wait()
            .map_err(|error| ScreenxError::Other(format!("wait for the encoder: {error}")))?;
        let errors = self.take_errors();
        tracing::debug!(
            frames = self.frames,
            ?status,
            path = %self.path.display(),
            codec = self.codec,
            "mp4 encoder finished"
        );
        if !status.success() {
            let _ = std::fs::remove_file(&self.path);
            let detail = errors
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .map(str::trim)
                .unwrap_or("no output");
            return Err(ScreenxError::Other(format!(
                "the {} encoder exited with {status}: {detail}",
                self.codec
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
        let _ = self.take_errors();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Muxes a spooled WAV track into an already encoded video without re-encoding
/// the picture. FFmpeg's native AAC encoder is used, which keeps the build LGPL.
pub fn remux_audio(ffmpeg: &Path, video: &Path, audio: &Path) -> Result<PathBuf> {
    let muxed = video.with_extension("muxing.mp4");
    let output = ffmpeg_command(ffmpeg)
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
        let name = super::executable_name();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let candidate = PathBuf::from(local)
                .join("app.screenx.desktop")
                .join("tools/ffmpeg/bin")
                .join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let home = std::env::var_os("HOME")?;
        let candidate = PathBuf::from(home)
            .join("Library/Caches/app.screenx.desktop/tools/ffmpeg/bin")
            .join(name);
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
        let codec = super::video_codec(ffmpeg);
        let mut command = super::ffmpeg_command(ffmpeg);
        command.args([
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
            codec,
        ]);
        if codec == "h264_videotoolbox" {
            command.args(["-allow_sw", "1"]);
        }
        let mut child = command
            .args(["-pix_fmt", "yuv420p"])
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
        let probe = super::ffmpeg_command(&ffmpeg)
            .args(["-hide_banner", "-i"])
            .arg(&output)
            .output()
            .expect("probe output");
        let stderr = String::from_utf8_lossy(&probe.stderr);
        let codec = super::video_codec(&ffmpeg);
        let picture = if codec.starts_with("h264") {
            "Video: h264"
        } else {
            "Video: mpeg4"
        };
        assert!(
            stderr.contains(picture),
            "expected {codec} video, got: {stderr}"
        );
        assert!(
            stderr.contains("Audio: aac"),
            "expected an AAC stream, got: {stderr}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
