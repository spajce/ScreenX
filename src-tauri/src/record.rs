//! Screen recording sessions: pinray frames streamed into MP4 (hardware
//! H.264 through a bundled FFmpeg) or an animated GIF.
//!
//! The recorder deliberately streams instead of buffering: a clip costs one
//! frame of RAM, pause/resume is a flag, and a crash leaves a partial (still
//! watchable) file behind. MP4 is the default because the platform hardware
//! encoder (VideoToolbox, Media Foundation) keeps it off the CPU; GIF stays
//! available as an explicit short-clip option.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pinray::{
    AudioCapture, CaptureEvent, CaptureSession, CursorMode, PixelFormat, Rect as CaptureRect,
    SourceId, VideoCaptureTarget,
};
use screenx_capture::MonitorInfo;
use screenx_core::{Result, ScreenxError};
use screenx_record::{
    GIF_MAX_DURATION_SECS, GIF_MAX_EDGE, GifWriter, RecordingFormat, crop_and_scale, fit_rgba,
    trim_to_even,
};
use screenx_store::{CaptureKind, CaptureMode, NewCapture};
use serde::Serialize;
use tauri::{AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::capture::save;
use crate::capture::{CommitResult, ToastPayload, show_toast};
use crate::error::AppError;
use crate::mp4::{Mp4Encoder, locate_ffmpeg, remux_audio};
use crate::recorder_audio::AudioSink;
use crate::state::AppState;

const HUD_LABEL: &str = "recorder";
const FRAME_LABEL: &str = "recording-frame";
const MP4_MAX_EDGE: u32 = 1920;
const MP4_MAX_DURATION_SECS: u64 = 300;

fn format_label(format: RecordingFormat) -> &'static str {
    match format {
        RecordingFormat::Mp4 => "mp4",
        RecordingFormat::Gif => "gif",
    }
}

fn format_extension(format: RecordingFormat) -> &'static str {
    format_label(format)
}

fn format_max_edge(format: RecordingFormat) -> u32 {
    match format {
        RecordingFormat::Mp4 => MP4_MAX_EDGE,
        RecordingFormat::Gif => GIF_MAX_EDGE,
    }
}

fn format_cap_secs(format: RecordingFormat) -> u64 {
    match format {
        RecordingFormat::Mp4 => MP4_MAX_DURATION_SECS,
        RecordingFormat::Gif => GIF_MAX_DURATION_SECS,
    }
}

fn even_dims(width: u32, height: u32) -> (u32, u32) {
    ((width & !1).max(2), (height & !1).max(2))
}

/// MP4 encoders only take even dimensions. Frames that land on an odd pixel
/// grid (window grabs at fractional DPI scaling, odd region sizes) are cropped
/// by one pixel rather than scaled: Media Foundation, VideoToolbox and NVENC
/// all exit at the first frame otherwise, which closes the encoder's stdin and
/// surfaces as `The pipe has been ended`.
fn trim_frame(
    frame: screenx_record::ScaledFrame,
    format: RecordingFormat,
) -> screenx_record::ScaledFrame {
    if format == RecordingFormat::Mp4 {
        trim_to_even(frame)
    } else {
        frame
    }
}

/// Live state for the HUD. Elapsed time excludes paused spans.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub active: bool,
    pub paused: bool,
    pub elapsed_ms: u64,
    pub frames: u64,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub audio: bool,
    pub camera: bool,
    pub cursor: bool,
}

/// What the stop command hands back to the HUD.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingResult {
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub frames: u64,
}

type Completion = Arc<Mutex<Option<Outcome>>>;

#[derive(Debug)]
enum Outcome {
    Saved {
        path: PathBuf,
        width: u32,
        height: u32,
        bytes: u64,
        frames: u64,
    },
    Cancelled,
    Failed(String),
}

struct Active {
    /// The encoder's real frame size, updated by the worker with the first
    /// frame it keeps: window grabs and the requested rectangle rarely share
    /// exactly the same pixel grid.
    width: Arc<AtomicU32>,
    height: Arc<AtomicU32>,
    format: RecordingFormat,
    started: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
    audio: Arc<AtomicBool>,
    camera: bool,
    cursor: bool,
    done: Arc<Mutex<Option<Outcome>>>,
    handle: Option<JoinHandle<()>>,
}

/// Owns at most one recording. The worker thread is the only writer; commands
/// flip flags and wait for `done`.
#[derive(Default)]
pub struct RecordingRuntime {
    active: Mutex<Option<Active>>,
}

impl RecordingRuntime {
    fn elapsed(&self, active: &Active) -> Duration {
        let paused = active.paused_at.map(|at| at.elapsed()).unwrap_or_default();
        active
            .started
            .elapsed()
            .saturating_sub(active.paused_total)
            .saturating_sub(paused)
    }

    fn status(&self) -> RecordingStatus {
        let guard = self.active.lock().expect("recording lock");
        match guard.as_ref() {
            Some(active) => RecordingStatus {
                active: true,
                paused: active.paused.load(Ordering::Relaxed),
                elapsed_ms: self.elapsed(active).as_millis() as u64,
                frames: active.frames.load(Ordering::Relaxed),
                width: active.width.load(Ordering::Relaxed),
                height: active.height.load(Ordering::Relaxed),
                format: format_label(active.format).to_string(),
                audio: active.audio.load(Ordering::Relaxed),
                camera: active.camera,
                cursor: active.cursor,
            },
            None => RecordingStatus {
                active: false,
                paused: false,
                elapsed_ms: 0,
                frames: 0,
                width: 0,
                height: 0,
                format: String::new(),
                audio: false,
                camera: false,
                cursor: false,
            },
        }
    }

    fn set_paused(&self, paused: bool) -> RecordingStatus {
        let mut guard = self.active.lock().expect("recording lock");
        if let Some(active) = guard.as_mut() {
            let was_paused = active.paused.swap(paused, Ordering::Relaxed);
            match (was_paused, paused) {
                (false, true) => active.paused_at = Some(Instant::now()),
                (true, false) => {
                    if let Some(at) = active.paused_at.take() {
                        active.paused_total += at.elapsed();
                    }
                }
                _ => {}
            }
        }
        drop(guard);
        self.status()
    }

    fn request_stop(&self, cancel: bool) -> Option<(Arc<AtomicBool>, Completion)> {
        let guard = self.active.lock().expect("recording lock");
        let active = guard.as_ref()?;
        if cancel {
            active.cancel.store(true, Ordering::Relaxed);
        }
        active.stop.store(true, Ordering::Relaxed);
        Some((active.stop.clone(), active.done.clone()))
    }

    fn take(&self) -> Option<Active> {
        self.active.lock().expect("recording lock").take()
    }

    fn is_busy(&self) -> bool {
        self.active.lock().expect("recording lock").is_some()
    }
}

fn target_size(width: u32, height: u32, max_edge: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max_edge {
        return (width.max(2), height.max(2));
    }
    let ratio = max_edge as f32 / longest as f32;
    (
        ((width as f32 * ratio).round() as u32).max(2),
        ((height as f32 * ratio).round() as u32).max(2),
    )
}

/// The part of a delivered frame that belongs in the file.
///
/// Backends that honour the session's crop rectangle (the Windows display
/// backends do) hand back frames that are already clipped to the recording
/// area, so cropping them again walks off the frame and the encoder rejects
/// the strip. When the frame is the crop, the whole frame is the area.
fn recording_area(width: u32, height: u32, crop: Option<CaptureRect>) -> CaptureRect {
    crop.filter(|area| area.width != width || area.height != height)
        .unwrap_or(CaptureRect {
            x: 0,
            y: 0,
            width,
            height,
        })
}

/// Crop rectangle for the pinray session itself.
///
/// ScreenCaptureKit's `sourceRect` is in logical points while the crop we pass
/// is in physical pixels. Handing it a Retina crop makes SCK select the wrong
/// area and scale it into the full display output. Let the frame loop crop the
/// full display frame instead; Windows display backends still crop in-session.
fn session_crop(crop: Option<CaptureRect>) -> Option<CaptureRect> {
    #[cfg(target_os = "macos")]
    {
        let _ = crop;
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        crop
    }
}

fn output_path(
    app: &AppHandle,
    settings: &crate::settings::Settings,
    extension: &str,
) -> Result<PathBuf> {
    let directory = save::destination(app, settings)?;
    std::fs::create_dir_all(&directory).map_err(|error| {
        ScreenxError::Storage(format!("create {}: {error}", directory.display()))
    })?;
    Ok(save::unique_path_with(&directory, extension))
}

fn display_target(monitor: &MonitorInfo) -> VideoCaptureTarget {
    let sources = pinray::enumerate_sources().unwrap_or_default();
    // Source ids carry the platform display name, which is also what the
    // monitor list reports. Matching the name keeps two displays of the same
    // resolution apart; the size fallback only covers platforms that do not
    // name their displays.
    let matching = sources
        .iter()
        .find_map(|source| match source {
            pinray::CaptureSource::Display(display) if display.name == monitor.name => {
                Some(display.id.clone())
            }
            _ => None,
        })
        .or_else(|| {
            sources.iter().find_map(|source| match source {
                pinray::CaptureSource::Display(display)
                    if display.width == monitor.width && display.height == monitor.height =>
                {
                    Some(display.id.clone())
                }
                _ => None,
            })
        });
    VideoCaptureTarget::Display(matching.unwrap_or_else(|| SourceId::new("auto")))
}

/// Starts a recording for `rect` (physical pixels relative to `monitor`).
/// Returns the status the HUD shows immediately.
#[allow(clippy::too_many_arguments)]
pub fn start(
    app: AppHandle,
    monitor: MonitorInfo,
    rect: screenx_core::Rect,
    format: RecordingFormat,
    audio: bool,
    camera: bool,
    cursor: bool,
    mode: CaptureMode,
    window: Option<u32>,
) -> Result<RecordingStatus> {
    crate::permissions::ensure_screen_recording()?;
    let state = app.state::<AppState>();
    if state.recording.is_busy() {
        return Err(ScreenxError::Busy);
    }
    let settings = state.settings.get();
    let path = output_path(&app, &settings, format_extension(format))?;
    let (width, height) = target_size(rect.width, rect.height, format_max_edge(format));
    let (width, height) = if format == RecordingFormat::Mp4 {
        even_dims(width, height)
    } else {
        (width, height)
    };
    let ffmpeg = if format == RecordingFormat::Mp4 {
        Some(locate_ffmpeg(&app).ok_or_else(crate::mp4::missing_encoder_error)?)
    } else {
        None
    };
    let audio = audio && format == RecordingFormat::Mp4;
    let camera = camera && format == RecordingFormat::Mp4;
    let paused = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));
    let frames = Arc::new(AtomicU64::new(0));
    let done = Arc::new(Mutex::new(None));
    let width_cell = Arc::new(AtomicU32::new(width));
    let height_cell = Arc::new(AtomicU32::new(height));

    let worker_app = app.clone();
    let worker_stop = stop.clone();
    let worker_cancel = cancel.clone();
    let worker_paused = paused.clone();
    let worker_frames = frames.clone();
    let worker_done = done.clone();
    let worker_width = width_cell.clone();
    let worker_height = height_cell.clone();
    let worker_path = path.clone();
    let worker_format = format;
    let worker_ffmpeg = ffmpeg;
    let worker_audio = audio;
    // Cleared when the endpoint refuses the session, so the HUD can say the
    // recording is going out silent instead of claiming sound.
    let audio_live = Arc::new(AtomicBool::new(audio));
    let worker_audio_live = audio_live.clone();
    let worker_camera = camera;
    let worker_cursor = cursor;
    // Window recordings are grabbed through xcap per frame, but the pinray
    // session still targets the display because ScreenCaptureKit only provides
    // system audio alongside a display stream.
    let target = display_target(&monitor);
    // Window frames already arrive cropped to the window; a crop rectangle is
    // in display coordinates, so it must not be applied to that target. A
    // whole-display recording is the display itself, and its monitor bounds
    // are absolute screen coordinates, which a per-display backend rejects.
    // Region selections arrive relative to the monitor's own frame (the overlay
    // window covers exactly that monitor), which is what the backends crop.
    let crop = (window.is_none() && mode != CaptureMode::Monitor).then_some(CaptureRect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    });
    let monitor_name = monitor.name.clone();

    let handle = std::thread::Builder::new()
        .name("screenx-recorder".into())
        .spawn(move || {
            let outcome = record_loop(
                &worker_app,
                target,
                crop,
                &worker_path,
                worker_format,
                worker_ffmpeg.clone(),
                worker_audio,
                worker_audio_live,
                worker_camera,
                worker_cursor,
                &worker_width,
                &worker_height,
                worker_stop.clone(),
                worker_cancel.clone(),
                worker_paused.clone(),
                worker_frames.clone(),
                window,
            );
            let outcome = match outcome {
                Ok(Some(saved)) => {
                    let bytes = saved.1;
                    let frames = saved.2;
                    let file = worker_path.clone();
                    let width = worker_width.load(Ordering::Relaxed);
                    let height = worker_height.load(Ordering::Relaxed);
                    if worker_cancel.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_file(&file);
                        Outcome::Cancelled
                    } else {
                        let store = worker_app.state::<AppState>();
                        let kind = if format == RecordingFormat::Mp4 {
                            CaptureKind::Video
                        } else {
                            CaptureKind::Gif
                        };
                        let capture = NewCapture {
                            kind,
                            mode,
                            width,
                            height,
                            format: format_label(format).into(),
                            file_path: file.to_string_lossy().into_owned(),
                            thumb_path: None,
                            app_name: None,
                            monitor: Some(monitor_name.clone()),
                            bytes,
                            annotation_json: None,
                        };
                        match store.history.insert(&capture) {
                            Ok(row) => {
                                let payload = ToastPayload {
                                    title: "Recording saved".into(),
                                    body: format!(
                                        "{width} × {height} · {}",
                                        file.file_name()
                                            .map(|name| name.to_string_lossy().into_owned())
                                            .unwrap_or_default()
                                    ),
                                };
                                worker_app.state::<AppState>().capture.set_toast(payload);
                                if let Ok(monitors) = screenx_capture::list_monitors()
                                    && let Some(primary) = monitors.first()
                                {
                                    let _ = show_toast(&worker_app, primary);
                                }
                                let _ = worker_app.emit_to(
                                    EventTarget::labeled("main"),
                                    "capture://committed",
                                    CommitResult {
                                        id: row.id,
                                        file_path: file.to_string_lossy().into_owned(),
                                        width,
                                        height,
                                        bytes,
                                        copied: false,
                                    },
                                );
                                Outcome::Saved {
                                    path: file,
                                    width,
                                    height,
                                    bytes,
                                    frames,
                                }
                            }
                            Err(error) => {
                                let _ = std::fs::remove_file(&file);
                                Outcome::Failed(error.to_string())
                            }
                        }
                    }
                }
                Ok(None) => Outcome::Cancelled,
                Err(error) => {
                    tracing::warn!(%error, "recording failed");
                    Outcome::Failed(error.to_string())
                }
            };
            if matches!(outcome, Outcome::Cancelled | Outcome::Failed(_)) {
                let _ = std::fs::remove_file(&worker_path);
            }
            if let Some(window) = worker_app.get_webview_window(HUD_LABEL) {
                let _ = window.close();
            }
            if let Some(window) = worker_app.get_webview_window(FRAME_LABEL) {
                let _ = window.close();
            }
            *worker_done.lock().expect("recorder done") = Some(outcome);
        })
        .map_err(|error| ScreenxError::Other(format!("spawn recorder: {error}")))?;

    {
        let mut guard = state.recording.active.lock().expect("recording lock");
        *guard = Some(Active {
            width: width_cell.clone(),
            height: height_cell.clone(),
            format,
            started: Instant::now(),
            paused_at: None,
            paused_total: Duration::ZERO,
            paused,
            stop,
            cancel,
            frames,
            audio: audio_live,
            camera,
            cursor,
            done,
            handle: Some(handle),
        });
    }

    open_hud(&app, &monitor)
        .map_err(|error| ScreenxError::Other(format!("open recorder HUD: {error}")))?;
    if mode == CaptureMode::Region {
        // The selection is relative to the monitor's own frame; the guide
        // window lives in desktop coordinates, so it moves onto that monitor.
        let frame_rect = logical_frame_rect(&monitor, &rect);
        open_frame(&app, &frame_rect)
            .map_err(|error| ScreenxError::Other(format!("open record frame: {error}")))?;
    }
    tracing::info!(path = %path.display(), width, height, format = format_label(format), "recording started");
    Ok(state.recording.status())
}

fn open_hud(app: &AppHandle, monitor: &MonitorInfo) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window(HUD_LABEL) {
        let _ = existing.close();
    }
    let width = 460.0_f64;
    let height = 72.0_f64;
    let x = monitor.x as f64 + f64::from(monitor.width) - width - 24.0;
    let y = (monitor.y + monitor.height as i32) as f64 - height - 110.0;
    // Focusing the bar on macOS activates ScreenX and takes the menu bar away
    // from the app being recorded. It is safe to focus when the user started
    // the recording from ScreenX itself; a capture hotkey from another app must
    // leave that app frontmost. A click still focuses it (accept-first-mouse).
    let app_active = app
        .webview_windows()
        .values()
        .any(|window| window.is_focused().unwrap_or(false));
    WebviewWindowBuilder::new(
        app,
        HUD_LABEL,
        WebviewUrl::App("index.html#recorder=1".into()),
    )
    .title("Recording")
    .inner_size(width, height)
    .position(x, y)
    .decorations(false)
    .transparent(true)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(cfg!(not(target_os = "macos")) || app_active)
    .accept_first_mouse(true)
    .build()?;
    if let Some(window) = app.get_webview_window(HUD_LABEL) {
        // The bar names the area and the footer lives next to the recording, so
        // it must never end up inside the file.
        exclude_from_capture(&window);
        tracing::debug!(
            ?width,
            ?height,
            ?x,
            ?y,
            outer = ?window.outer_position().ok(),
            outer_size = ?window.outer_size().ok(),
            "recorder HUD placed"
        );
    }
    Ok(())
}

/// The selection is physical pixels relative to its monitor, but Tauri places
/// the guide window in desktop logical points. On HiDPI displays (for example
/// a 2x Retina monitor) passing the physical rectangle straight through puts
/// the guide at twice the position and twice the size of the recorded area.
fn logical_frame_rect(monitor: &MonitorInfo, rect: &screenx_core::Rect) -> screenx_core::Rect {
    let scale = if monitor.scale_factor.is_finite() && monitor.scale_factor > 0.0 {
        f64::from(monitor.scale_factor)
    } else {
        1.0
    };
    let point = |value: i32| (f64::from(value) / scale).round() as i32;
    let size = |value: u32| (f64::from(value) / scale).round().max(1.0) as u32;
    screenx_core::Rect {
        x: monitor.x + point(rect.x),
        y: monitor.y + point(rect.y),
        width: size(rect.width),
        height: size(rect.height),
    }
}

/// A click-through border around the area being recorded. The window is
/// excluded from capture where the platform allows it, so the guide never
/// lands in the file.
fn open_frame(app: &AppHandle, rect: &screenx_core::Rect) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window(FRAME_LABEL) {
        let _ = existing.close();
    }
    WebviewWindowBuilder::new(
        app,
        FRAME_LABEL,
        WebviewUrl::App("index.html#frame=1".into()),
    )
    .title("Recording area")
    .inner_size(f64::from(rect.width), f64::from(rect.height))
    .position(f64::from(rect.x), f64::from(rect.y))
    .decorations(false)
    .transparent(true)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .shadow(false)
    .build()?;
    if let Some(window) = app.get_webview_window(FRAME_LABEL) {
        let _ = window.set_ignore_cursor_events(true);
        exclude_from_capture(&window);
    }
    Ok(())
}

#[cfg(windows)]
fn exclude_from_capture(window: &tauri::WebviewWindow) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
    }
    // WDA_EXCLUDEFROMCAPTURE keeps the window out of screen captures.
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
    if let Ok(hwnd) = window.hwnd() {
        // SAFETY: the handle belongs to a window this process owns and the
        // call only changes capture affinity.
        unsafe {
            let _ = SetWindowDisplayAffinity(hwnd.0 as isize, WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

#[cfg(target_os = "macos")]
fn exclude_from_capture(window: &tauri::WebviewWindow) {
    // Window-server content protection maps to NSWindowSharingType::None,
    // which removes the window from ScreenCaptureKit's display stream. It also
    // hides it from ordinary screenshots, which is the intended behavior.
    if let Err(error) = window.set_content_protected(true) {
        tracing::warn!(%error, "could not exclude recorder window from capture");
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn exclude_from_capture(_window: &tauri::WebviewWindow) {}

#[allow(clippy::too_many_arguments)]
fn record_loop(
    app: &AppHandle,
    display: VideoCaptureTarget,
    crop: Option<CaptureRect>,
    path: &std::path::Path,
    format: RecordingFormat,
    ffmpeg: Option<PathBuf>,
    audio: bool,
    audio_live: Arc<AtomicBool>,
    camera: bool,
    cursor: bool,
    width_cell: &Arc<AtomicU32>,
    height_cell: &Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
    window: Option<u32>,
) -> Result<Option<(PathBuf, u64, u64)>> {
    let build = |with_audio: bool| -> Result<CaptureSession> {
        let mut builder = CaptureSession::builder()
            .video_target(display.clone())
            .crop_rect(session_crop(crop))
            .frame_rate(Some(format.frame_rate()))
            .pixel_format(PixelFormat::Bgra8888)
            // Windows display capture only draws the pointer through the WGC
            // backend; the DXGI path ignores the request.
            .cursor_mode(if cursor {
                CursorMode::Embedded
            } else {
                CursorMode::Hidden
            })
            // Audio shares this queue with video; a slow frame conversion must
            // not drop system-audio packets, so keep a deep buffer.
            //
            // WGC turns the same number into frame-pool buffers, and the pool
            // rejects anything near this size ("The parameter is incorrect"),
            // so the pointer path gets a small pool instead.
            .queue_depth(if cursor { 4 } else { 256 });
        if with_audio {
            builder = builder.audio(AudioCapture::SystemMix);
        }
        #[cfg(windows)]
        if cursor {
            // The DXGI backend cannot draw the pointer, so asking for it has to
            // move display capture onto WGC as well.
            builder = builder.backend_preference(pinray::BackendPreference::WindowsWgc);
        }
        let mut session = builder
            .build()
            .map_err(|error| ScreenxError::Capture(format!("start recorder: {error}")))?;
        session
            .start()
            .map_err(|error| ScreenxError::Capture(format!("start recorder: {error}")))?;
        Ok(session)
    };
    let mut session = match build(audio) {
        Ok(session) => session,
        Err(error) if audio => {
            tracing::warn!(%error, "system audio refused; recording without it");
            audio_live.store(false, Ordering::Relaxed);
            build(false)?
        }
        Err(error) => return Err(error),
    };

    let camera_feed = if camera {
        match ffmpeg.as_deref() {
            Some(ffmpeg) => match crate::camera::CameraFeed::start(ffmpeg) {
                Ok(feed) => {
                    crate::camera::wait_first_frame(&feed, Duration::from_millis(700));
                    Some(feed)
                }
                Err(error) => {
                    tracing::warn!(%error, "camera unavailable, recording without a bubble");
                    None
                }
            },
            None => None,
        }
    } else {
        None
    };

    // Hold one window handle for the whole recording: re-listing every window
    // for each frame is the difference between a smooth window capture and a
    // slideshow on macOS.
    let window_grabber = match window {
        Some(window_id) => Some(screenx_capture::WindowGrabber::new(window_id)?),
        None => None,
    };

    // Keep stdio slots early so we can drop stdin before waiting on the child.
    let mut mp4_encoder: Option<Mp4Encoder> = None;
    let mut writer: Option<GifWriter> = None;
    let mut audio_sink: Option<AudioSink> = None;
    let mut first_video_ns: Option<i64> = None;
    let mut last_rgba: Option<(Vec<u8>, u32, u32)> = None;
    let max_edge = format_max_edge(format);
    let cap_secs = format_cap_secs(format);
    let mut written: u64 = 0;
    let mut last_write: Option<Instant> = None;
    let mut last_window_grab: Option<Instant> = None;
    let mut window_misses = 0_u8;
    let mut was_paused = false;
    let started = Instant::now();
    let mut paused_total = Duration::ZERO;
    let mut last_tick_sec = u64::MAX;
    let mut pause_started: Option<Instant> = None;
    let frame_duration = Duration::from_millis(u64::from((1000 / format.frame_rate()).max(1)));
    let result: Result<Option<(PathBuf, u64, u64)>> = (|| {
        'stream: loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if paused.load(Ordering::Relaxed) {
                was_paused = true;
                pause_started.get_or_insert_with(Instant::now);
            } else if let Some(at) = pause_started.take() {
                paused_total += at.elapsed();
                // Resume pacing from now; the paused span must not become a
                // long frame delay.
                last_write = None;
            }

            let active_time = started.elapsed().saturating_sub(paused_total);
            if active_time.as_secs() >= cap_secs {
                tracing::info!(cap_secs, "recording reached the duration cap");
                break;
            }

            match session.next_event(Some(Duration::from_millis(15))) {
                Ok(CaptureEvent::Audio(frame)) => {
                    if !paused.load(Ordering::Relaxed) {
                        if audio_sink.is_none() {
                            let directory =
                                path.parent().unwrap_or_else(|| std::path::Path::new("."));
                            let stem = path
                                .file_stem()
                                .and_then(|stem| stem.to_str())
                                .unwrap_or("recording");
                            match AudioSink::create(directory, stem) {
                                Ok(sink) => audio_sink = Some(sink),
                                Err(error) => {
                                    tracing::warn!(%error, "could not spool system audio")
                                }
                            }
                        }
                        if let Some(sink) = audio_sink.as_mut()
                            && !sink.push(&frame)
                        {
                            tracing::warn!("unsupported audio packet; continuing without sound");
                            audio_sink = None;
                        }
                    }
                }
                Ok(CaptureEvent::Video(frame)) => {
                    first_video_ns.get_or_insert(frame.stream_time_ns);
                    if window.is_some() {
                        // The window grab loop below owns the pixels.
                    } else if !paused.load(Ordering::Relaxed) {
                        // A window target arrives pre-cropped to the window, so
                        // the crop rectangle only applies to display captures.
                        // Windows display backends also honour `crop_rect` and
                        // deliver frames already clipped to the recording area;
                        // cropping those a second time walks off the frame.
                        let area = recording_area(frame.width, frame.height, crop);
                        let mut scaled = crop_and_scale(&frame, area, max_edge)?;
                        if let Some(feed) = &camera_feed
                            && let Some(bubble) = feed.latest()
                        {
                            crate::camera::composite_bubble(&mut scaled, &bubble);
                        }
                        scaled = trim_frame(scaled, format);
                        width_cell.store(scaled.width, Ordering::Relaxed);
                        height_cell.store(scaled.height, Ordering::Relaxed);
                        last_rgba = Some((scaled.rgba, scaled.width, scaled.height));
                    }
                }
                Ok(CaptureEvent::Gap(gap)) => tracing::debug!(?gap, "recorder gap"),
                Ok(CaptureEvent::End) => {
                    tracing::warn!(written, "recorder stream ended");
                    break;
                }
                Err(pinray::PinrayError::Timeout(_)) => {}
                Err(error) => {
                    tracing::warn!(%error, "recorder event error");
                }
            }

            if paused.load(Ordering::Relaxed) {
                continue;
            }
            if was_paused {
                was_paused = false;
                last_write = None;
            }
            // Window mode: pull the window's own pixels at the recording rate.
            // This follows the window's content even when it is partly covered,
            // which is the point of a window capture over a region capture.
            if let Some(window_id) = window
                && let Some(grabber) = window_grabber.as_ref()
                && !paused.load(Ordering::Relaxed)
                && last_window_grab.is_none_or(|at| at.elapsed() >= frame_duration)
            {
                last_window_grab = Some(Instant::now());
                match grabber.grab() {
                    Ok(image) => {
                        window_misses = 0;
                        let (raw_width, raw_height, raw_rgba) =
                            (image.width, image.height, image.rgba);
                        match fit_rgba(raw_width, raw_height, raw_rgba, max_edge) {
                            Ok(mut scaled) => {
                                if let Some(feed) = &camera_feed
                                    && let Some(bubble) = feed.latest()
                                {
                                    crate::camera::composite_bubble(&mut scaled, &bubble);
                                }
                                scaled = trim_frame(scaled, format);
                                width_cell.store(scaled.width, Ordering::Relaxed);
                                height_cell.store(scaled.height, Ordering::Relaxed);
                                last_rgba = Some((scaled.rgba, scaled.width, scaled.height));
                            }
                            Err(error) => tracing::warn!(%error, "could not scale window frame"),
                        }
                    }
                    Err(ScreenxError::NotFound) => {
                        tracing::info!(window_id, "recorded window closed");
                        break 'stream;
                    }
                    Err(error) => {
                        window_misses += 1;
                        tracing::warn!(window_id, %error, window_misses, "window grab failed");
                        if window_misses >= 5 {
                            tracing::warn!("giving up on the recorded window");
                            break 'stream;
                        }
                    }
                }
            }

            if active_time.as_secs() != last_tick_sec {
                last_tick_sec = active_time.as_secs();
                tracing::debug!(
                    written,
                    elapsed_ms = active_time.as_millis() as u64,
                    "recorder tick"
                );
            }

            // Paced output: write the latest frame at about 15 fps and give it
            // a delay that reflects the real time since the previous write, so
            // playback stays in sync even when encoding is slower than realtime.
            if let Some((rgba, frame_width, frame_height)) = last_rgba.as_mut() {
                let due = last_write.is_none_or(|at| at.elapsed() >= frame_duration);
                if !due {
                    continue;
                }
                let now = Instant::now();
                let delay = last_write
                    .map(|at| ((now - at).as_millis() / 10).clamp(2, 655) as u16)
                    .unwrap_or(7);
                last_write = Some(now);
                if format == RecordingFormat::Mp4 {
                    if mp4_encoder.is_none() {
                        let ffmpeg = ffmpeg.as_deref().ok_or_else(|| {
                            ScreenxError::Other("the MP4 encoder is not available".into())
                        })?;
                        mp4_encoder = Some(Mp4Encoder::spawn(
                            ffmpeg,
                            path,
                            *frame_width,
                            *frame_height,
                            format.frame_rate(),
                        )?);
                    }
                    // CFR input: FFmpeg timestamps every frame at 1/fps s, so a
                    // slow event loop must be caught up with duplicates or the
                    // clip ends up shorter than the wall-clock recording.
                    let target = (active_time.as_millis() as u64 * u64::from(format.frame_rate())
                        / 1000)
                        .max(1);
                    let encoder = mp4_encoder.as_mut().expect("encoder was just created");
                    // Catch fully up to the wall clock. Duplicating the latest
                    // scaled frame is cheap compared to capture, and a slow
                    // frame must not shorten the clip or drift against audio.
                    let mut burst = 0;
                    while written < target && burst < 120 {
                        encoder.write_frame(rgba)?;
                        written += 1;
                        burst += 1;
                    }
                } else {
                    if writer.is_none() {
                        writer = Some(GifWriter::create(
                            path,
                            *frame_width,
                            *frame_height,
                            format.frame_rate(),
                        )?);
                    }
                    let gif = writer.as_mut().expect("writer was just created");
                    gif.write_rgba_with_delay(rgba, delay)?;
                    written += 1;
                }
                frames.store(written, Ordering::Relaxed);
                if format == RecordingFormat::Gif
                    && let Some(gif) = writer.as_ref()
                    && written >= gif.frames_for_seconds(GIF_MAX_DURATION_SECS)
                {
                    tracing::info!("recording reached the GIF frame cap");
                    break 'stream;
                }
            }
        }
        let _ = session.stop();
        if format == RecordingFormat::Mp4 {
            return match mp4_encoder {
                Some(encoder) if cancel.load(Ordering::Relaxed) || encoder.frames() == 0 => {
                    encoder.abort();
                    if let Some(sink) = audio_sink.take()
                        && let Ok(Some(track)) = sink.finish(None, None)
                    {
                        let _ = std::fs::remove_file(&track.wav_path);
                    }
                    Ok(None)
                }
                Some(encoder) => {
                    let frames_written = encoder.frames();
                    tracing::debug!(frames_written, "mp4 encoder closing");
                    let (finished, mut bytes) = encoder.finish()?;
                    if let Some(sink) = audio_sink.take() {
                        match sink.finish(first_video_ns, Some(started.elapsed())) {
                            Ok(Some(track)) => {
                                let ffmpeg = ffmpeg.as_deref().ok_or_else(|| {
                                    ScreenxError::Other(
                                        "the MP4 encoder is not available for audio muxing".into(),
                                    )
                                })?;
                                match remux_audio(ffmpeg, &finished, &track.wav_path) {
                                    Ok(path) => {
                                        bytes = std::fs::metadata(&path)
                                            .map(|meta| meta.len())
                                            .unwrap_or(bytes);
                                    }
                                    Err(error) => {
                                        tracing::warn!(%error, "system audio was not muxed")
                                    }
                                }
                                let _ = std::fs::remove_file(&track.wav_path);
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::warn!(%error, "could not finish the audio spool")
                            }
                        }
                    }
                    Ok(Some((finished, bytes, written)))
                }
                None => Ok(None),
            };
        }
        match writer {
            Some(writer) => {
                if cancel.load(Ordering::Relaxed) || writer.frames() == 0 {
                    let file = writer.abandon();
                    let _ = std::fs::remove_file(file);
                    return Ok(None);
                }
                let (finished, bytes) = writer.finish()?;
                Ok(Some((finished, bytes, written)))
            }
            None => Ok(None),
        }
    })();

    if let Err(error) = &result {
        tracing::error!(%error, "recording failed");
    }
    crate::camera::stop_quietly(&camera_feed);
    let _ = app;
    result
}

/// Records one whole display without opening the overlay. The rect is the
/// monitor's physical bounds, so the clip matches what the display shows.
#[tauri::command]
pub async fn record_monitor(
    app: AppHandle,
    monitor_id: Option<u32>,
) -> std::result::Result<RecordingStatus, crate::error::AppError> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::capture::close_and_release(&handle);
        let monitors = screenx_capture::list_monitors().map_err(crate::error::AppError::from)?;
        let monitor = monitor_id
            .and_then(|id| monitors.iter().find(|monitor| monitor.id == id).cloned())
            .or_else(|| {
                let cursor = handle.cursor_position().ok()?;
                let x = cursor.x.round() as i32;
                let y = cursor.y.round() as i32;
                monitors
                    .iter()
                    .find(|monitor| {
                        let right = monitor.x + monitor.width as i32;
                        let bottom = monitor.y + monitor.height as i32;
                        x >= monitor.x && x < right && y >= monitor.y && y < bottom
                    })
                    .cloned()
            })
            .or_else(|| monitors.first().cloned())
            .ok_or_else(|| crate::error::AppError::other("No display is available to record."))?;
        let scale = if monitor.scale_factor > 0.0 {
            monitor.scale_factor
        } else {
            1.0
        };
        let rect = screenx_core::Rect {
            x: (f64::from(monitor.x) * f64::from(scale)).round() as i32,
            y: (f64::from(monitor.y) * f64::from(scale)).round() as i32,
            width: ((f64::from(monitor.width) * f64::from(scale)).round() as u32).max(2),
            height: ((f64::from(monitor.height) * f64::from(scale)).round() as u32).max(2),
        };
        start(
            handle,
            monitor,
            rect,
            RecordingFormat::Mp4,
            true,
            false,
            true,
            CaptureMode::Monitor,
            None,
        )
        .map_err(crate::error::AppError::from)
    })
    .await
    .map_err(|error| crate::error::AppError::other(format!("recorder thread: {error}")))?
}

/// A window offered by the "Record window" picker.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSummary {
    id: u32,
    app_name: String,
    title: String,
    width: u32,
    height: u32,
}

#[tauri::command]
pub async fn windows_list() -> std::result::Result<Vec<WindowSummary>, AppError> {
    tauri::async_runtime::spawn_blocking(|| {
        screenx_capture::list_windows(std::process::id())
            .map(|windows| {
                windows
                    .into_iter()
                    .filter(|window| window.width >= 120 && window.height >= 80)
                    .filter(|window| {
                        !matches!(
                            window.app_name.as_str(),
                            "Window Server" | "Dock" | "Notification Center"
                        ) && !window.title.starts_with("Menubar")
                    })
                    .map(|window| WindowSummary {
                        id: window.id,
                        app_name: window.app_name,
                        title: window.title,
                        width: window.width,
                        height: window.height,
                    })
                    .collect()
            })
            .map_err(AppError::from)
    })
    .await
    .map_err(|error| AppError::other(format!("window list thread: {error}")))?
}

/// Starts recording a single window, following it while it stays alive.
#[tauri::command]
pub async fn record_window(
    app: AppHandle,
    window_id: u32,
) -> std::result::Result<RecordingStatus, AppError> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::capture::close_and_release(&handle);
        let windows = screenx_capture::list_windows(std::process::id()).map_err(AppError::from)?;
        let window = windows
            .into_iter()
            .find(|window| window.id == window_id)
            .ok_or_else(|| AppError::other("That window is no longer available."))?;
        let monitors = screenx_capture::list_monitors().map_err(AppError::from)?;
        let centre_x = window.x + window.width as i32 / 2;
        let centre_y = window.y + window.height as i32 / 2;
        let monitor = monitors
            .iter()
            .find(|monitor| {
                let right = monitor.x + monitor.width as i32;
                let bottom = monitor.y + monitor.height as i32;
                centre_x >= monitor.x
                    && centre_x < right
                    && centre_y >= monitor.y
                    && centre_y < bottom
            })
            .cloned()
            .or_else(|| monitors.first().cloned())
            .ok_or_else(|| AppError::other("No display is available to record."))?;
        let scale = if monitor.scale_factor > 0.0 {
            monitor.scale_factor
        } else {
            1.0
        };
        let rect = screenx_core::Rect {
            x: ((window.x - monitor.x) as f64 * f64::from(scale)).round() as i32,
            y: ((window.y - monitor.y) as f64 * f64::from(scale)).round() as i32,
            width: ((window.width as f64 * f64::from(scale)).round() as u32).max(2),
            height: ((window.height as f64 * f64::from(scale)).round() as u32).max(2),
        };
        start(
            handle,
            monitor,
            rect,
            RecordingFormat::Mp4,
            true,
            false,
            true,
            CaptureMode::Window,
            Some(window.id),
        )
        .map_err(AppError::from)
    })
    .await
    .map_err(|error| AppError::other(format!("window recorder thread: {error}")))?
}

/// Opens (or focuses) the window picker.
pub fn open_window_picker(app: &AppHandle) -> std::result::Result<(), AppError> {
    crate::permissions::ensure_screen_recording()?;
    if let Some(window) = app.get_webview_window("windows") {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        "windows",
        WebviewUrl::App("index.html#windows=1".into()),
    )
    .title("Record a window")
    .inner_size(460.0, 560.0)
    .min_inner_size(380.0, 360.0)
    .center()
    .always_on_top(true)
    .build()
    .map_err(|error| AppError::other(format!("window picker: {error}")))?;
    Ok(())
}

#[tauri::command]
pub fn windows_picker_open(app: AppHandle) -> std::result::Result<(), AppError> {
    // The picker is reached from the record overlay's own bar, so the overlay has
    // to go before the picker can own the screen. Tearing a webview down and
    // building another one in the same tick leaves the new window unpainted on
    // Windows (blank white, no document), so cancel now and create it once the
    // event loop has settled.
    crate::capture::overlay_cancel(app.clone())?;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if let Err(error) = open_window_picker(&app) {
            tracing::warn!(%error, "window picker: could not open");
        }
    });
    Ok(())
}

#[tauri::command]
pub fn windows_picker_close(app: AppHandle) {
    if let Some(window) = app.get_webview_window("windows") {
        let _ = window.close();
    }
}

#[tauri::command]
pub fn recording_status(state: tauri::State<'_, AppState>) -> RecordingStatus {
    state.recording.status()
}

#[tauri::command]
pub fn recording_pause(state: tauri::State<'_, AppState>, paused: bool) -> RecordingStatus {
    state.recording.set_paused(paused)
}

/// Waits for the worker to finish and returns what it saved.
pub fn recording_stop_blocking(app: &AppHandle) -> std::result::Result<RecordingResult, AppError> {
    wait_for_outcome(app, false)
}

pub fn recording_cancel_blocking(app: &AppHandle) -> std::result::Result<(), AppError> {
    wait_for_outcome(app, true).map(|_| ())
}

#[tauri::command]
pub async fn recording_stop(app: AppHandle) -> std::result::Result<RecordingResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || recording_stop_blocking(&app))
        .await
        .map_err(|error| AppError::other(format!("recorder thread: {error}")))?
}

#[tauri::command]
pub async fn recording_cancel(app: AppHandle) -> std::result::Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || recording_cancel_blocking(&app))
        .await
        .map_err(|error| AppError::other(format!("recorder thread: {error}")))?
}

fn wait_for_outcome(
    app: &AppHandle,
    cancel: bool,
) -> std::result::Result<RecordingResult, AppError> {
    let state = app.state::<AppState>();
    let Some((_stop, done)) = state.recording.request_stop(cancel) else {
        return Err(AppError::other("no recording is running"));
    };
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(outcome) = done.lock().expect("recorder done").take() {
            let active = state.recording.take();
            if let Some(active) = active
                && let Some(handle) = active.handle
            {
                let _ = handle.join();
            }
            return match outcome {
                Outcome::Saved {
                    path,
                    width,
                    height,
                    bytes,
                    frames,
                } => Ok(RecordingResult {
                    file_name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    path: path.to_string_lossy().into_owned(),
                    width,
                    height,
                    bytes,
                    frames,
                }),
                Outcome::Cancelled => Err(AppError::other("recording cancelled")),
                Outcome::Failed(message) => Err(AppError::other(message)),
            };
        }
        if Instant::now() > deadline {
            return Err(AppError::other("the recorder did not stop in time"));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[cfg(test)]
mod tests {
    use super::{even_dims, logical_frame_rect, recording_area, session_crop, target_size};
    use pinray::Rect as CaptureRect;
    use screenx_capture::MonitorInfo;
    use screenx_core::Rect;

    fn monitor(x: i32, y: i32, scale_factor: f32) -> MonitorInfo {
        MonitorInfo {
            id: 1,
            name: "test".into(),
            x,
            y,
            width: 1470,
            height: 956,
            scale_factor,
            is_primary: true,
        }
    }

    #[test]
    fn recording_guide_uses_logical_points_on_retina_displays() {
        let guide = logical_frame_rect(
            &monitor(0, 0, 2.0),
            &Rect {
                x: 800,
                y: 600,
                width: 800,
                height: 606,
            },
        );
        assert_eq!(
            (guide.x, guide.y, guide.width, guide.height),
            (400, 300, 400, 303)
        );
    }

    #[test]
    fn recording_guide_follows_monitor_origin_and_fractional_scaling() {
        let guide = logical_frame_rect(
            &monitor(1470, -120, 1.5),
            &Rect {
                x: 300,
                y: 150,
                width: 900,
                height: 450,
            },
        );
        assert_eq!(
            (guide.x, guide.y, guide.width, guide.height),
            (1670, -20, 600, 300)
        );
    }

    #[test]
    fn recording_guide_is_unchanged_without_scaling() {
        let guide = logical_frame_rect(
            &monitor(0, 0, 0.0),
            &Rect {
                x: 10,
                y: 20,
                width: 300,
                height: 200,
            },
        );
        assert_eq!(
            (guide.x, guide.y, guide.width, guide.height),
            (10, 20, 300, 200)
        );
    }

    #[test]
    fn a_frame_the_backend_already_cropped_is_recorded_whole() {
        let area = recording_area(
            500,
            300,
            Some(CaptureRect {
                x: 300,
                y: 300,
                width: 500,
                height: 300,
            }),
        );
        assert_eq!((area.x, area.y, area.width, area.height), (0, 0, 500, 300));
    }

    #[test]
    fn a_whole_display_frame_is_cropped_to_the_recording_area() {
        let area = recording_area(
            1920,
            1080,
            Some(CaptureRect {
                x: 100,
                y: 40,
                width: 800,
                height: 600,
            }),
        );
        assert_eq!(
            (area.x, area.y, area.width, area.height),
            (100, 40, 800, 600)
        );
    }

    #[test]
    fn without_a_crop_the_whole_frame_is_used() {
        let area = recording_area(1920, 1080, None);
        assert_eq!(
            (area.x, area.y, area.width, area.height),
            (0, 0, 1920, 1080)
        );
    }

    #[test]
    fn caps_the_long_edge_for_gifs() {
        assert_eq!(target_size(1470, 804, 800), (800, 438));
        assert_eq!(target_size(400, 300, 800), (400, 300));
        assert_eq!(target_size(1600, 2000, 800), (640, 800));
    }

    #[test]
    fn session_crop_avoids_sck_pixel_rects_on_macos() {
        let crop = Some(CaptureRect {
            x: 600,
            y: 500,
            width: 800,
            height: 600,
        });
        if cfg!(target_os = "macos") {
            assert!(session_crop(crop).is_none());
        } else {
            assert_eq!(session_crop(crop), crop);
        }
    }

    #[test]
    fn mp4_dimensions_are_even() {
        assert_eq!(even_dims(801, 701), (800, 700));
        assert_eq!(even_dims(800, 700), (800, 700));
        assert_eq!(even_dims(1, 1), (2, 2));
        assert_eq!(target_size(1470, 804, 1920), (1470, 804));
    }
}
