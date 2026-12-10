//! Screen recording sessions: pinray frames streamed into an animated GIF.
//!
//! The recorder deliberately streams instead of buffering: a ten-second clip
//! costs one frame of RAM, pause/resume is a flag, and a crash leaves a partial
//! (still watchable) file behind. An FFmpeg/H.264 path lands later; until then
//! the GIF encoder is the only backend, so the UI never promises a format the
//! build cannot produce.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pinray::{
    CaptureEvent, CaptureSession, PixelFormat, Rect as CaptureRect, SourceId, VideoCaptureTarget,
};
use screenx_capture::MonitorInfo;
use screenx_core::{Result, ScreenxError};
use screenx_record::{GIF_MAX_DURATION_SECS, GIF_MAX_EDGE, GifWriter, crop_and_scale};
use screenx_store::{CaptureKind, CaptureMode, NewCapture};
use serde::Serialize;
use tauri::{AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::capture::save;
use crate::capture::{CommitResult, ToastPayload, show_toast};
use crate::error::AppError;
use crate::state::AppState;

const HUD_LABEL: &str = "recorder";
const FRAMES_PER_SECOND: u32 = 15;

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
    width: u32,
    height: u32,
    started: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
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
                width: active.width,
                height: active.height,
            },
            None => RecordingStatus {
                active: false,
                paused: false,
                elapsed_ms: 0,
                frames: 0,
                width: 0,
                height: 0,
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

fn target_size(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= GIF_MAX_EDGE {
        return (width.max(2), height.max(2));
    }
    let ratio = GIF_MAX_EDGE as f32 / longest as f32;
    (
        ((width as f32 * ratio).round() as u32).max(2),
        ((height as f32 * ratio).round() as u32).max(2),
    )
}

fn output_path(app: &AppHandle, settings: &crate::settings::Settings) -> Result<PathBuf> {
    let directory = save::destination(app, settings)?;
    std::fs::create_dir_all(&directory).map_err(|error| {
        ScreenxError::Storage(format!("create {}: {error}", directory.display()))
    })?;
    Ok(save::unique_path_with(&directory, "gif"))
}

fn display_target(monitor: &MonitorInfo) -> VideoCaptureTarget {
    let matching = pinray::enumerate_sources().ok().and_then(|sources| {
        sources.into_iter().find_map(|source| match source {
            pinray::CaptureSource::Display(display)
                if display.width == monitor.width && display.height == monitor.height =>
            {
                Some(display.id)
            }
            _ => None,
        })
    });
    VideoCaptureTarget::Display(matching.unwrap_or_else(|| SourceId::new("auto")))
}

/// Starts a recording for `rect` (physical pixels relative to `monitor`).
/// Returns the status the HUD shows immediately.
pub fn start(
    app: AppHandle,
    monitor: MonitorInfo,
    rect: screenx_core::Rect,
) -> Result<RecordingStatus> {
    let state = app.state::<AppState>();
    if state.recording.is_busy() {
        return Err(ScreenxError::Busy);
    }
    let settings = state.settings.get();
    let path = output_path(&app, &settings)?;
    let (width, height) = target_size(rect.width, rect.height);
    let paused = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));
    let frames = Arc::new(AtomicU64::new(0));
    let done = Arc::new(Mutex::new(None));

    let worker_app = app.clone();
    let worker_stop = stop.clone();
    let worker_cancel = cancel.clone();
    let worker_paused = paused.clone();
    let worker_frames = frames.clone();
    let worker_done = done.clone();
    let worker_path = path.clone();
    let display = display_target(&monitor);
    let monitor_name = monitor.name.clone();

    let handle = std::thread::Builder::new()
        .name("screenx-recorder".into())
        .spawn(move || {
            let outcome = record_loop(
                &worker_app,
                display,
                rect,
                &worker_path,
                worker_stop.clone(),
                worker_cancel.clone(),
                worker_paused.clone(),
                worker_frames.clone(),
            );
            let outcome = match outcome {
                Ok(Some(saved)) => {
                    let bytes = saved.1;
                    let frames = saved.2;
                    let file = worker_path.clone();
                    if worker_cancel.load(Ordering::Relaxed) {
                        let _ = std::fs::remove_file(&file);
                        Outcome::Cancelled
                    } else {
                        let store = worker_app.state::<AppState>();
                        let capture = NewCapture {
                            kind: CaptureKind::Gif,
                            mode: CaptureMode::Region,
                            width,
                            height,
                            format: "gif".into(),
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
                Err(error) => Outcome::Failed(error.to_string()),
            };
            if matches!(outcome, Outcome::Cancelled | Outcome::Failed(_)) {
                let _ = std::fs::remove_file(&worker_path);
            }
            if let Some(window) = worker_app.get_webview_window(HUD_LABEL) {
                let _ = window.close();
            }
            *worker_done.lock().expect("recorder done") = Some(outcome);
        })
        .map_err(|error| ScreenxError::Other(format!("spawn recorder: {error}")))?;

    {
        let mut guard = state.recording.active.lock().expect("recording lock");
        *guard = Some(Active {
            width,
            height,
            started: Instant::now(),
            paused_at: None,
            paused_total: Duration::ZERO,
            paused,
            stop,
            cancel,
            frames,
            done,
            handle: Some(handle),
        });
    }

    open_hud(&app, &monitor)
        .map_err(|error| ScreenxError::Other(format!("open recorder HUD: {error}")))?;
    tracing::info!(path = %path.display(), width, height, "recording started");
    Ok(state.recording.status())
}

fn open_hud(app: &AppHandle, monitor: &MonitorInfo) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window(HUD_LABEL) {
        let _ = existing.close();
    }
    let width = 384.0_f64;
    let height = 72.0_f64;
    let x = monitor.x as f64 + f64::from(monitor.width) - width - 24.0;
    let y = (monitor.y + monitor.height as i32) as f64 - height - 110.0;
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
    .focused(true)
    .build()?;
    if let Some(window) = app.get_webview_window(HUD_LABEL) {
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

#[allow(clippy::too_many_arguments)]
fn record_loop(
    app: &AppHandle,
    display: VideoCaptureTarget,
    rect: screenx_core::Rect,
    path: &std::path::Path,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
) -> Result<Option<(PathBuf, u64, u64)>> {
    let mut session = CaptureSession::builder()
        .video_target(display)
        .crop_rect(Some(CaptureRect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }))
        .frame_rate(Some(FRAMES_PER_SECOND))
        .pixel_format(PixelFormat::Bgra8888)
        .build()
        .map_err(|error| ScreenxError::Capture(format!("start recorder: {error}")))?;
    session
        .start()
        .map_err(|error| ScreenxError::Capture(format!("start recorder: {error}")))?;

    let mut writer: Option<GifWriter> = None;
    let mut last_rgba: Option<(Vec<u8>, u32, u32)> = None;
    let mut written: u64 = 0;
    let mut last_write: Option<Instant> = None;
    let mut was_paused = false;
    let started = Instant::now();
    let mut paused_total = Duration::ZERO;
    let mut last_tick_sec = u64::MAX;
    let mut pause_started: Option<Instant> = None;
    let frame_duration = Duration::from_millis(u64::from((1000 / FRAMES_PER_SECOND).max(1)));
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
            if active_time.as_secs() >= GIF_MAX_DURATION_SECS {
                tracing::info!("recording reached the GIF duration cap");
                break;
            }

            match session.next_event(Some(Duration::from_millis(15))) {
                Ok(CaptureEvent::Video(frame)) => {
                    if !paused.load(Ordering::Relaxed) {
                        let scaled = crop_and_scale(
                            &frame,
                            CaptureRect {
                                x: rect.x,
                                y: rect.y,
                                width: rect.width,
                                height: rect.height,
                            },
                            GIF_MAX_EDGE,
                        )?;
                        last_rgba = Some((scaled.rgba, scaled.width, scaled.height));
                    }
                }
                Ok(CaptureEvent::Gap(gap)) => tracing::debug!(?gap, "recorder gap"),
                Ok(CaptureEvent::End) => {
                    tracing::warn!(written, "recorder stream ended");
                    break;
                }
                Ok(_) => {}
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
                if writer.is_none() {
                    writer = Some(GifWriter::create(
                        path,
                        *frame_width,
                        *frame_height,
                        FRAMES_PER_SECOND,
                    )?);
                }
                let gif = writer.as_mut().expect("writer was just created");
                gif.write_rgba_with_delay(rgba, delay)?;
                written += 1;
                frames.store(written, Ordering::Relaxed);
                if written >= gif.frames_for_seconds(GIF_MAX_DURATION_SECS) {
                    tracing::info!("recording reached the GIF frame cap");
                    break 'stream;
                }
            }
        }
        let _ = session.stop();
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
    let _ = app;
    result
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
    use super::target_size;

    #[test]
    fn caps_the_long_edge_for_gifs() {
        assert_eq!(target_size(1470, 804), (800, 438));
        assert_eq!(target_size(400, 300), (400, 300));
        assert_eq!(target_size(1600, 2000), (640, 800));
    }
}
