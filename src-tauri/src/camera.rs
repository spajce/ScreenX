//! Camera bubble: a tiny child FFmpeg process feeding the last frame into the
//! recorder loop. This is deliberately not a second encoder stream — the frame
//! is composited onto the screen frame before it reaches the hardware encoder,
//! so camera and picture stay in lockstep.
//!
//! Each host uses the backend FFmpeg already speaks: AVFoundation on macOS,
//! DirectShow on Windows, V4L2 elsewhere. macOS attributes the camera TCC
//! prompt to the FFmpeg binary, not ScreenX. If the user (or a locked screen)
//! denies it, or no camera is attached, the child exits quietly and the
//! recording continues without a bubble.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tracing::{debug, warn};

use screenx_record::ScaledFrame;

const CAPTURE_WIDTH: u32 = 640;
const CAPTURE_HEIGHT: u32 = 480;
const FRAME_BYTES: usize = (CAPTURE_WIDTH * CAPTURE_HEIGHT * 4) as usize;
const BUBBLE_MARGIN: u32 = 24;
const RING_PX: u32 = 3;

#[cfg(target_os = "macos")]
const BACKEND: &str = "avfoundation";
#[cfg(windows)]
const BACKEND: &str = "dshow";
#[cfg(all(unix, not(target_os = "macos")))]
const BACKEND: &str = "v4l2";

#[derive(Clone)]
pub struct CameraFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct CameraFeed {
    frame: Arc<Mutex<Option<CameraFrame>>>,
    stop: Arc<AtomicBool>,
    child: Mutex<Option<Child>>,
}

impl CameraFeed {
    /// Spawns the camera child for the host backend and drains its raw RGBA
    /// output. Fails with actionable copy when there is nothing to open.
    pub fn start(ffmpeg: &Path) -> Result<Self, String> {
        let device = camera_device(ffmpeg)?;
        let size = format!("{CAPTURE_WIDTH}x{CAPTURE_HEIGHT}");
        let mut child = crate::mp4::ffmpeg_command(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                BACKEND,
                "-framerate",
                "15",
                "-video_size",
            ])
            .arg(&size)
            .arg("-i")
            .arg(&device)
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Could not start the camera: {error}"))?;

        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            return Err("The camera process has no output pipe.".into());
        };

        // FFmpeg explains a refused camera on stderr; keep it so a silent
        // stream can say why instead of just stopping.
        let errors = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr) = child.stderr.take() {
            let sink = errors.clone();
            std::thread::spawn(move || {
                let mut text = String::new();
                if stderr.read_to_string(&mut text).is_ok()
                    && let Ok(mut guard) = sink.lock()
                {
                    *guard = text;
                }
            });
        }

        let frame = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let reader = frame.clone();
        let should_stop = stop.clone();
        let reason = errors.clone();
        std::thread::spawn(move || {
            let mut buffer = vec![0u8; FRAME_BYTES];
            while !should_stop.load(Ordering::Relaxed) {
                if stdout.read_exact(&mut buffer).is_err() {
                    let detail = reason
                        .lock()
                        .map(|guard| guard.trim().to_string())
                        .unwrap_or_default();
                    if detail.is_empty() {
                        debug!("camera stream ended");
                    } else {
                        warn!(%detail, "camera stream ended");
                    }
                    break;
                }
                let mut guard = match reader.lock() {
                    Ok(guard) => guard,
                    Err(_) => break,
                };
                if guard.is_none() {
                    debug!("camera stream ready");
                }
                *guard = Some(CameraFrame {
                    width: CAPTURE_WIDTH,
                    height: CAPTURE_HEIGHT,
                    rgba: buffer.clone(),
                });
            }
        });

        Ok(Self {
            frame,
            stop,
            child: Mutex::new(Some(child)),
        })
    }

    pub fn latest(&self) -> Option<CameraFrame> {
        self.frame.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let mut guard = match self.child.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for CameraFeed {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The device FFmpeg should open. `SCREENX_CAMERA` wins so a machine with
/// several cameras (or a virtual one) can pick a specific feed; otherwise the
/// backend's first capture device is used.
fn camera_device(ffmpeg: &Path) -> Result<String, String> {
    if let Ok(explicit) = std::env::var("SCREENX_CAMERA") {
        let explicit = explicit.trim();
        if !explicit.is_empty() {
            return Ok(explicit.to_string());
        }
    }
    platform_device(ffmpeg)
}

/// AVFoundation addresses capture devices by index, and index 0 is the
/// built-in camera (or the only one).
#[cfg(target_os = "macos")]
fn platform_device(_ffmpeg: &Path) -> Result<String, String> {
    Ok("0".to_string())
}

/// DirectShow needs the device's friendly name. FFmpeg prints the list to
/// stderr and exits non-zero for the dummy input, which is expected.
#[cfg(windows)]
fn platform_device(ffmpeg: &Path) -> Result<String, String> {
    let listed = crate::mp4::ffmpeg_command(ffmpeg)
        .args([
            "-hide_banner",
            "-f",
            "dshow",
            "-list_devices",
            "true",
            "-i",
            "dummy",
        ])
        .output()
        .map_err(|error| format!("Could not list cameras: {error}"))?;
    let names = parse_dshow_devices(&String::from_utf8_lossy(&listed.stderr));
    match names.first() {
        Some(name) => Ok(format!("video={name}")),
        None => Err(no_camera()),
    }
}

/// V4L2 exposes cameras as device nodes.
#[cfg(all(unix, not(target_os = "macos")))]
fn platform_device(_ffmpeg: &Path) -> Result<String, String> {
    (0..=9)
        .map(|index| format!("/dev/video{index}"))
        .find(|node| Path::new(node).exists())
        .ok_or_else(no_camera)
}

#[cfg(not(target_os = "macos"))]
fn no_camera() -> String {
    "No camera was found. Connect one, set SCREENX_CAMERA, or turn the bubble off.".to_string()
}

/// Pulls the friendly names out of FFmpeg's DirectShow listing. Each device is
/// a `"<name>" (<kind>)` line followed by an `Alternative name` line; only
/// `(video)` entries can be opened as a camera.
#[cfg(windows)]
fn parse_dshow_devices(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once("] \"")?;
            let (name, rest) = rest.split_once("\" (")?;
            let kind = rest.split(')').next()?.trim();
            (kind == "video").then(|| name.to_string())
        })
        .collect()
}

/// Draws the latest camera frame into the lower-right of the screen frame with
/// a circular crop and a soft white ring.
pub fn composite_bubble(screen: &mut ScaledFrame, camera: &CameraFrame) {
    if screen.width < 64 || screen.height < 64 || camera.width == 0 || camera.height == 0 {
        return;
    }
    let diameter = screen
        .width
        .min(screen.height)
        .saturating_mul(22)
        .saturating_div(100)
        .clamp(140, 280)
        .min(screen.width.saturating_sub(2 * BUBBLE_MARGIN))
        .min(screen.height.saturating_sub(2 * BUBBLE_MARGIN));
    if diameter <= RING_PX * 3 {
        return;
    }
    let resized = match resize_camera(camera, diameter) {
        Some(resized) => resized,
        None => return,
    };
    let origin_x = screen.width - diameter - BUBBLE_MARGIN;
    let origin_y = screen.height - diameter - BUBBLE_MARGIN;
    let radius = diameter as f32 / 2.0;
    let centre = radius;

    for y in 0..diameter {
        for x in 0..diameter {
            let dx = x as f32 + 0.5 - centre;
            let dy = y as f32 + 0.5 - centre;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance > radius {
                continue;
            }
            let source = ((y * diameter + x) * 4) as usize;
            let target_x = origin_x + x;
            let target_y = origin_y + y;
            if target_x >= screen.width || target_y >= screen.height {
                continue;
            }
            let target = ((target_y * screen.width + target_x) * 4) as usize;
            if distance > radius - RING_PX as f32 {
                // Ring: white with a slight shadow falloff.
                screen.rgba[target..target + 4].copy_from_slice(&[255, 255, 255, 255]);
                continue;
            }
            screen.rgba[target..target + 4].copy_from_slice(&resized[source..source + 4]);
        }
    }
}

fn resize_camera(camera: &CameraFrame, diameter: u32) -> Option<Vec<u8>> {
    let image = image::RgbaImage::from_raw(camera.width, camera.height, camera.rgba.clone())?;
    let square = image::imageops::resize(
        &image,
        diameter,
        diameter,
        image::imageops::FilterType::Triangle,
    );
    Some(square.into_raw())
}

/// Best-effort stop used by the recorder on cancel/finish.
pub fn stop_quietly(feed: &Option<CameraFeed>) {
    if let Some(feed) = feed {
        feed.stop();
        debug!("camera stopped");
    }
}

/// Waits until the first camera frame is available or the timeout expires.
pub fn wait_first_frame(feed: &CameraFeed, timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if feed.latest().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    warn!("camera produced no frames before recording started");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> ScaledFrame {
        ScaledFrame {
            width: 400,
            height: 300,
            rgba: [10, 10, 10, 255].repeat(400 * 300),
        }
    }

    fn camera_frame() -> CameraFrame {
        CameraFrame {
            width: 4,
            height: 4,
            rgba: [200, 40, 40, 255].repeat(16),
        }
    }

    #[test]
    fn draws_a_circle_in_the_corner() {
        let mut frame = screen();
        composite_bubble(&mut frame, &camera_frame());
        let diameter = (300_u32 * 22 / 100).clamp(140, 280);
        let origin_x = 400 - diameter - BUBBLE_MARGIN;
        let origin_y = 300 - diameter - BUBBLE_MARGIN;
        let centre_x = origin_x + diameter / 2;
        let centre_y = origin_y + diameter / 2;
        let centre = ((centre_y * frame.width + centre_x) * 4) as usize;
        assert_eq!(frame.rgba[centre], 200, "camera pixel lands in the middle");
        assert_eq!(frame.rgba[0], 10, "top-left corner stays untouched");
    }

    #[test]
    fn ignores_a_tiny_screen() {
        let mut tiny = ScaledFrame {
            width: 40,
            height: 40,
            rgba: vec![0; 40 * 40 * 4],
        };
        composite_bubble(&mut tiny, &camera_frame());
        assert!(tiny.rgba.iter().all(|byte| *byte == 0));
    }

    #[cfg(windows)]
    #[test]
    fn reads_capture_devices_from_the_dshow_listing() {
        let listing = concat!(
            "[in#0 @ 0000019c21d03540] \"REDRAGON Live Camera\" (video)\n",
            "[in#0 @ 0000019c21d03540]   Alternative name \"@device_pnp_\\\\?\\usb#vid_0c45\"\n",
            "[in#0 @ 0000019c21d03540] \"OBS Virtual Camera\" (none)\n",
            "[in#0 @ 0000019c21d03540] \"Microphone (Razer BlackShark V2 X USB)\" (audio)\n",
            "[in#0 @ 0000019c21d03540]   Alternative name \"@device_cm_{33D9A762}\"\n",
        );
        assert_eq!(parse_dshow_devices(listing), vec!["REDRAGON Live Camera"]);
    }

    #[cfg(windows)]
    #[test]
    fn reports_no_camera_when_nothing_is_listed() {
        assert!(parse_dshow_devices("Could not enumerate devices.\n").is_empty());
    }

    /// Opens whatever camera the host has; opt in with
    /// `cargo test -p screenx captures_frames -- --ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "opens the real camera"]
    fn captures_frames_from_the_host_camera() {
        let ffmpeg = std::env::var_os("SCREENX_FFMPEG")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let base = std::env::var_os("LOCALAPPDATA")?;
                let candidate = std::path::PathBuf::from(base)
                    .join("app.screenx.desktop")
                    .join("tools")
                    .join("ffmpeg")
                    .join("bin")
                    .join("ffmpeg.exe");
                candidate.exists().then_some(candidate)
            })
            .expect("set SCREENX_FFMPEG to an FFmpeg build");
        let feed = CameraFeed::start(&ffmpeg).expect("the camera should open");
        assert!(
            wait_first_frame(&feed, Duration::from_secs(5)),
            "no frame arrived within five seconds"
        );
        let frame = feed.latest().expect("a frame");
        assert_eq!((frame.width, frame.height), (CAPTURE_WIDTH, CAPTURE_HEIGHT));
        assert_eq!(frame.rgba.len(), FRAME_BYTES);
    }
}
