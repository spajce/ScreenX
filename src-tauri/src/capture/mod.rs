//! Capture sessions: freeze the displays once, drive the overlay, then crop,
//! copy, and persist the committed snapshot.
//!
//! The frozen frames are the only pixels ever cropped. Nothing here re-grabs a
//! display after the overlay is visible.

mod clipboard;
mod overlay;

pub(crate) use clipboard::copy_image;
pub(crate) use overlay::show_toast;
pub(crate) mod save;

/// Closes any open overlay and drops the capture session it was showing.
///
/// Recording entry points that skip the overlay's commit — the tray, the
/// overlay's own Display button, the window picker — must call this instead of
/// [`close`]: closing the windows alone leaves the slot `Open`, and every later
/// capture then fails with `CAPTURE_BUSY`.
pub(crate) fn close_and_release(app: &AppHandle) {
    overlay::close(app);
    let _ = app.state::<AppState>().capture.take();
}

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget, Manager, State};

use screenx_annotate::{CanvasImage, Document, ExportFormat, export_image};
use screenx_capture::{MonitorInfo, RasterImage, capture_frames, list_windows};
use screenx_core::{CaptureId, Rect, Result as ScreenxResult, ScreenxError};
use screenx_store::{CaptureKind, CaptureMode, NewCapture};

use crate::error::AppError;
use crate::state::AppState;

use overlay::OverlayBrief;

/// What the overlay should do when it commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayMode {
    Region,
    Window,
    Monitor,
    Fullscreen,
    Last,
    Record,
}

impl OverlayMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Window => "window",
            Self::Monitor => "monitor",
            Self::Fullscreen => "fullscreen",
            Self::Last => "last",
            Self::Record => "record",
        }
    }

    fn store_mode(self) -> CaptureMode {
        match self {
            Self::Region | Self::Last | Self::Record => CaptureMode::Region,
            Self::Window => CaptureMode::Window,
            Self::Monitor => CaptureMode::Monitor,
            Self::Fullscreen => CaptureMode::Fullscreen,
        }
    }
}

struct StoredFrame {
    monitor: MonitorInfo,
    image: RasterImage,
    path: PathBuf,
    scale: f32,
}

struct Session {
    id: CaptureId,
    mode: OverlayMode,
    frames: Vec<StoredFrame>,
    directory: PathBuf,
    opened: Instant,
}

enum Slot {
    Idle,
    Opening,
    Open(Session),
}

/// Owns the in-flight capture. One session at a time; a second hotkey press
/// while the overlay is up must not stack overlays.
pub struct CaptureRuntime {
    slot: Mutex<Slot>,
    last_regions: Mutex<HashMap<u32, Rect>>,
    toast: Mutex<Option<ToastPayload>>,
    hotkey_errors: Mutex<Vec<HotkeyConflict>>,
}

impl Default for CaptureRuntime {
    fn default() -> Self {
        Self {
            slot: Mutex::new(Slot::Idle),
            last_regions: Mutex::new(HashMap::new()),
            toast: Mutex::new(None),
            hotkey_errors: Mutex::new(Vec::new()),
        }
    }
}

impl CaptureRuntime {
    fn lock(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn is_idle(&self) -> bool {
        matches!(*self.lock(), Slot::Idle)
    }

    fn try_start(&self) -> ScreenxResult<()> {
        let mut slot = self.lock();
        match *slot {
            Slot::Idle => {
                *slot = Slot::Opening;
                Ok(())
            }
            _ => Err(ScreenxError::Busy),
        }
    }

    /// Called on every exit path: a half-started session becomes idle again,
    /// but an installed, open session is left alone for the overlay.
    fn release(&self) {
        let mut slot = self.lock();
        if matches!(*slot, Slot::Opening) {
            *slot = Slot::Idle;
        }
    }

    fn install(&self, session: Session) -> ScreenxResult<()> {
        let mut slot = self.lock();
        if !matches!(*slot, Slot::Opening) {
            return Err(ScreenxError::Other("capture slot is not opening".into()));
        }
        *slot = Slot::Open(session);
        Ok(())
    }

    fn take(&self) -> Option<Session> {
        let mut slot = self.lock();
        match std::mem::replace(&mut *slot, Slot::Idle) {
            Slot::Open(session) => Some(session),
            _ => None,
        }
    }

    fn remember_region(&self, monitor_id: u32, rect: Rect) {
        if let Ok(mut regions) = self.last_regions.lock() {
            regions.insert(monitor_id, rect);
        }
    }

    fn last_region(&self, monitor_id: u32) -> Option<Rect> {
        self.last_regions
            .lock()
            .ok()
            .and_then(|regions| regions.get(&monitor_id).copied())
    }

    pub(crate) fn set_toast(&self, payload: ToastPayload) {
        if let Ok(mut toast) = self.toast.lock() {
            *toast = Some(payload);
        }
    }

    fn toast(&self) -> Option<ToastPayload> {
        self.toast.lock().ok().and_then(|toast| toast.clone())
    }

    pub fn set_hotkey_errors(&self, errors: Vec<HotkeyConflict>) {
        if let Ok(mut slot) = self.hotkey_errors.lock() {
            *slot = errors;
        }
    }

    fn hotkey_errors(&self) -> Vec<HotkeyConflict> {
        self.hotkey_errors
            .lock()
            .ok()
            .map(|errors| errors.clone())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConflict {
    pub action: String,
    pub accelerator: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatus {
    pub hotkey_error: Option<String>,
    pub hotkey_conflicts: Vec<HotkeyConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastPayload {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FramePayload {
    pub capture_id: String,
    pub monitor: MonitorInfo,
    /// Absolute PNG path; the overlay converts this to an asset URL.
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub mode: OverlayMode,
    pub last_rect: Option<Rect>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowPayload {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub z: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitResult {
    pub id: String,
    pub file_path: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub copied: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<PhysicalRect> for Rect {
    fn from(rect: PhysicalRect) -> Self {
        Rect::new(rect.x, rect.y, rect.width, rect.height)
    }
}

/// Starts a capture on a worker thread: a hotkey must never block the event
/// loop while displays are frozen.
pub fn begin(app: AppHandle, mode: OverlayMode) {
    tracing::debug!(?mode, "capture requested");
    std::thread::spawn(move || {
        if let Err(error) = run_begin(&app, mode) {
            tracing::warn!(code = error.code(), message = %error, "capture failed");
            report_error(&app, error);
        }
        #[cfg(any(debug_assertions, feature = "dev-hooks"))]
        if mode == OverlayMode::Record && std::env::var_os("SCREENX_RECORD_AUTO").is_some() {
            auto_record(&app);
        }
    });
}

/// Dev-only: commit a fixed recording region after the overlay opens, stop it
/// after a few seconds, and log the result.
#[cfg(any(debug_assertions, feature = "dev-hooks"))]
fn auto_record(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let state = handle.state::<AppState>();
        let Some(session) = state.capture.take() else {
            tracing::warn!("auto record: no capture session");
            return;
        };
        overlay::close(&handle);
        let monitor = session
            .frames
            .first()
            .map(|frame| frame.monitor.clone())
            .or_else(|| {
                screenx_capture::list_monitors()
                    .ok()
                    .and_then(|list| list.into_iter().next())
            });
        let _ = std::fs::remove_dir_all(&session.directory);
        let Some(monitor) = monitor else {
            tracing::warn!("auto record: no monitor");
            return;
        };
        let rect = screenx_core::Rect {
            x: 240,
            y: 240,
            width: 1000,
            height: 640,
        };
        let start_app = handle.clone();
        let recording_format = match std::env::var("SCREENX_RECORD_FORMAT").as_deref() {
            Ok("gif") => screenx_record::RecordingFormat::Gif,
            _ => screenx_record::RecordingFormat::Mp4,
        };
        let _ = handle.run_on_main_thread(move || {
            if let Err(error) = crate::record::start(
                start_app,
                monitor,
                rect,
                recording_format,
                std::env::var("SCREENX_RECORD_AUDIO").as_deref() != Ok("0"),
                std::env::var("SCREENX_RECORD_CAMERA").as_deref() == Ok("1"),
                std::env::var("SCREENX_RECORD_CURSOR").as_deref() != Ok("0"),
                screenx_store::CaptureMode::Region,
                None,
            ) {
                tracing::warn!(%error, "auto record start failed");
            }
        });
        let seconds = std::env::var("SCREENX_RECORD_SECS")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(4.2);
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds.max(1.0)));
        match crate::record::recording_stop_blocking(&handle) {
            Ok(result) => tracing::info!(
                path = %result.path,
                frames = result.frames,
                bytes = result.bytes,
                "auto record finished"
            ),
            Err(error) => tracing::warn!(%error, "auto record stop failed"),
        }
    });
}

fn run_begin(app: &AppHandle, mode: OverlayMode) -> ScreenxResult<()> {
    crate::permissions::ensure_screen_recording()?;
    let state = app.state::<AppState>();
    state.capture.try_start()?;
    let outcome = prepare(app, &state, mode);
    state.capture.release();
    outcome
}

fn prepare(app: &AppHandle, state: &AppState, mode: OverlayMode) -> ScreenxResult<()> {
    let frames = capture_frames()?;
    if frames.is_empty() {
        return Err(ScreenxError::Capture("no displays available".into()));
    }

    let id = CaptureId::new();
    let directory = frame_directory(app, &id)?;
    std::fs::create_dir_all(&directory).map_err(|error| {
        ScreenxError::Storage(format!("create {}: {error}", directory.display()))
    })?;

    let mut stored = Vec::with_capacity(frames.len());
    for frame in frames {
        let path = directory.join(format!("{}.png", frame.monitor.id));
        if let Err(error) = frame.image.write_png(&path) {
            let _ = std::fs::remove_dir_all(&directory);
            return Err(error);
        }
        stored.push(StoredFrame {
            monitor: frame.monitor,
            image: frame.image,
            path,
            scale: frame.scale,
        });
    }

    let primary = primary_index(&stored);

    match mode {
        OverlayMode::Fullscreen => {
            let frame = stored.remove(primary);
            let rect = frame.image_bounds();
            let outcome = finish(app, state, frame, rect, mode, &directory, None);
            let _ = std::fs::remove_dir_all(&directory);
            outcome.map(|_| ())
        }
        OverlayMode::Last => {
            let monitor_id = stored[primary].monitor.id;
            if let Some(rect) = state.capture.last_region(monitor_id) {
                let frame = stored.remove(primary);
                let outcome = finish(app, state, frame, rect, mode, &directory, None);
                let _ = std::fs::remove_dir_all(&directory);
                outcome.map(|_| ())
            } else {
                open_session(app, state, stored, OverlayMode::Region, directory)
            }
        }
        _ => open_session(app, state, stored, mode, directory),
    }
}

fn open_session(
    app: &AppHandle,
    state: &AppState,
    frames: Vec<StoredFrame>,
    mode: OverlayMode,
    directory: PathBuf,
) -> ScreenxResult<()> {
    let briefs: Vec<OverlayBrief> = frames
        .iter()
        .map(|frame| OverlayBrief::new(&frame.monitor))
        .collect();
    let id = CaptureId::new();
    let monitor_bytes: usize = frames.iter().map(|frame| frame.image.rgba.len()).sum();

    state.capture.install(Session {
        id,
        mode,
        frames,
        directory: directory.clone(),
        opened: Instant::now(),
    })?;

    let mode_label = mode.as_str().to_string();
    let handle = app.clone();
    let scheduled = app.run_on_main_thread(move || {
        if let Err(error) = overlay::open(&handle, &briefs, &mode_label) {
            if let Some(session) = handle.state::<AppState>().capture.take() {
                let _ = std::fs::remove_dir_all(session.directory);
            }
            report_error(
                &handle,
                ScreenxError::Capture(format!("overlay failed: {error}")),
            );
        }
    });

    if let Err(error) = scheduled {
        if let Some(session) = state.capture.take() {
            let _ = std::fs::remove_dir_all(session.directory);
        }
        return Err(ScreenxError::Other(format!("schedule overlay: {error}")));
    }

    tracing::debug!(
        mode = mode.as_str(),
        bytes = monitor_bytes,
        "capture session open"
    );

    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    if std::env::var_os("SCREENX_AUTOCAPTURE_CANCEL").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1600));
            overlay::close(&handle);
            if let Some(session) = handle.state::<AppState>().capture.take() {
                let _ = std::fs::remove_dir_all(&session.directory);
                tracing::info!("auto capture cancelled");
            }
        });
    }

    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    if std::env::var_os("SCREENX_AUTOCAPTURE_COMMIT").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1600));
            let state = handle.state::<AppState>();
            let Some(session) = state.capture.take() else {
                return;
            };
            overlay::close(&handle);
            let Session {
                mode,
                frames,
                directory,
                ..
            } = session;
            if let Some(frame) = frames.into_iter().next() {
                let rect = Rect::new(
                    0,
                    0,
                    frame.image.width.min(900),
                    frame.image.height.min(700),
                );
                match finish(&handle, &state, frame, rect, mode, &directory, None) {
                    Ok(result) => tracing::info!(
                        file = %result.file_path,
                        copied = result.copied,
                        "auto capture committed"
                    ),
                    Err(error) => tracing::warn!(%error, "auto capture commit failed"),
                }
            }
            let _ = std::fs::remove_dir_all(&directory);
        });
    }

    Ok(())
}

impl StoredFrame {
    fn image_bounds(&self) -> Rect {
        Rect::new(0, 0, self.image.width, self.image.height)
    }
}

fn primary_index(frames: &[StoredFrame]) -> usize {
    frames
        .iter()
        .position(|frame| frame.monitor.is_primary)
        .unwrap_or(0)
}

fn frame_directory(app: &AppHandle, id: &CaptureId) -> ScreenxResult<PathBuf> {
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|error| ScreenxError::Storage(format!("resolve cache folder: {error}")))?;
    Ok(cache.join("frames").join(id.as_str()))
}

fn finish(
    app: &AppHandle,
    state: &AppState,
    frame: StoredFrame,
    rect: Rect,
    mode: OverlayMode,
    _directory: &std::path::Path,
    annotations: Option<(String, Option<String>)>,
) -> ScreenxResult<CommitResult> {
    let image = frame
        .image
        .crop(rect)
        .ok_or_else(|| ScreenxError::InvalidInput("selection is empty".into()))?;
    if image.width == 0 || image.height == 0 {
        return Err(ScreenxError::InvalidInput("selection is empty".into()));
    }

    let width = image.width;
    let height = image.height;
    let settings = state.settings.get();
    let (saved, clipboard_image, annotation_json, thumb_source) = match annotations {
        Some((json, overlay_png)) => {
            let document = Document::from_json(&json)?;
            let overlay = match overlay_png.filter(|raw| !raw.is_empty()) {
                Some(raw) => Some(crate::editor::decode_overlay(&raw)?),
                None => None,
            };
            let base = CanvasImage::new(image.width, image.height, image.rgba.clone())?;
            let exported = export_image(&base, &document, overlay.as_ref(), ExportFormat::Png)?;
            let saved = save::save_bytes(app, &settings, &exported.bytes, "png")?;
            let decoded = image::load_from_memory(&exported.bytes)
                .map_err(|error| {
                    ScreenxError::InvalidInput(format!("decode annotated capture: {error}"))
                })?
                .to_rgba8();
            let thumb = decoded.clone();
            let clipboard =
                RasterImage::new(decoded.width(), decoded.height(), decoded.into_raw())?;
            (saved, clipboard, Some(json), thumb)
        }
        None => {
            let saved = save::save_png(app, &settings, &image)?;
            let thumb = image::RgbaImage::from_raw(image.width, image.height, image.rgba.clone())
                .ok_or_else(|| {
                ScreenxError::InvalidInput("capture bytes are misaligned".into())
            })?;
            (saved, image, None, thumb)
        }
    };
    let thumb_path = save::save_thumb(&state.paths.thumbs_dir, &thumb_source, 320);
    let summary = state.history.insert(&NewCapture {
        kind: CaptureKind::Image,
        mode: mode.store_mode(),
        width,
        height,
        format: "png".into(),
        file_path: saved.path.display().to_string(),
        thumb_path,
        app_name: None,
        monitor: Some(frame.monitor.name.clone()),
        bytes: saved.bytes,
        annotation_json,
    })?;

    state.capture.remember_region(frame.monitor.id, rect);

    let copied = if settings.clipboard_after_capture {
        match clipboard::copy_image(app, clipboard_image) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(%error, "clipboard write failed");
                false
            }
        }
    } else {
        false
    };

    let title = if copied {
        "Copied to clipboard"
    } else {
        "Capture saved"
    };
    let body = format!(
        "{} × {} · {}",
        summary.width,
        summary.height,
        saved
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    );
    let payload = ToastPayload {
        title: title.to_string(),
        body,
    };
    state.capture.set_toast(payload.clone());
    if let Err(error) = overlay::show_toast(app, &frame.monitor) {
        tracing::warn!(%error, "toast failed");
    }

    let result = CommitResult {
        id: summary.id,
        file_path: summary.file_path,
        width: summary.width,
        height: summary.height,
        bytes: summary.bytes,
        copied,
    };
    use tauri::Emitter;
    let _ = app.emit_to("main", "capture://committed", &result);
    Ok(result)
}

pub(crate) fn report_app_error(app: &AppHandle, payload: AppError) {
    let _ = app.emit_to("main", "capture://error", payload.clone());
    if payload.code == "CAPTURE_PERMISSION_DENIED" {
        crate::show_main(app);
    }
}

fn report_error(app: &AppHandle, error: ScreenxError) {
    report_app_error(app, AppError::from(error));
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn begin_capture(app: AppHandle, mode: OverlayMode) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    if !state.capture.is_idle() {
        return Err(AppError::from(ScreenxError::Busy));
    }
    begin(app, mode);
    Ok(())
}

#[tauri::command]
pub fn overlay_frame(
    state: State<'_, AppState>,
    monitor_id: u32,
) -> Result<FramePayload, AppError> {
    let slot = state.capture.lock();
    let Slot::Open(session) = &*slot else {
        return Err(AppError::from(ScreenxError::InvalidInput(
            "no capture is open".into(),
        )));
    };
    let frame = session
        .frames
        .iter()
        .find(|frame| frame.monitor.id == monitor_id)
        .ok_or(ScreenxError::MonitorNotFound(monitor_id))?;

    Ok(FramePayload {
        capture_id: session.id.as_str().to_string(),
        monitor: frame.monitor.clone(),
        path: frame.path.display().to_string(),
        width: frame.image.width,
        height: frame.image.height,
        scale: frame.scale,
        mode: session.mode,
        last_rect: state.capture.last_region(monitor_id),
    })
}

#[tauri::command]
pub async fn overlay_windows(
    app: AppHandle,
    monitor_id: u32,
) -> Result<Vec<WindowPayload>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let monitor = {
            let slot = state.capture.lock();
            let Slot::Open(session) = &*slot else {
                return Err(ScreenxError::InvalidInput("no capture is open".into()));
            };
            session
                .frames
                .iter()
                .find(|frame| frame.monitor.id == monitor_id)
                .map(|frame| frame.monitor.clone())
                .ok_or(ScreenxError::MonitorNotFound(monitor_id))?
        };

        let bounds = monitor.bounds();
        let mut windows = list_windows(std::process::id())?
            .into_iter()
            .filter(|window| !window.title.is_empty() || !window.app_name.is_empty())
            .filter_map(|window| {
                let rect = Rect::new(window.x, window.y, window.width, window.height);
                let overlap = rect.intersect(&bounds)?;
                if overlap.width < 2 || overlap.height < 2 {
                    return None;
                }
                Some(WindowPayload {
                    id: window.id,
                    app_name: window.app_name,
                    title: window.title,
                    x: window.x - monitor.x,
                    y: window.y - monitor.y,
                    width: window.width,
                    height: window.height,
                    z: window.z,
                })
            })
            .collect::<Vec<_>>();

        windows.sort_by_key(|window| window.z);
        Ok(windows)
    })
    .await
    .map_err(|error| {
        AppError::new(
            "CAPTURE_FAILED",
            format!("window enumeration failed: {error}"),
            None,
        )
    })?
    .map_err(AppError::from)
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureIntent {
    Editor,
    Pin,
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn overlay_commit(
    app: AppHandle,
    monitor_id: u32,
    rect: PhysicalRect,
    intent: Option<CaptureIntent>,
    document: Option<String>,
    overlay_png: Option<String>,
    format: Option<String>,
    audio: Option<bool>,
    camera: Option<bool>,
    cursor: Option<bool>,
) -> Result<CommitResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        overlay::close(&app);
        let app_for_intent = app.clone();
        let state = app.state::<AppState>();
        let session = state
            .capture
            .take()
            .ok_or(ScreenxError::InvalidInput("no capture is open".into()))?;
        tracing::debug!(
            elapsed_ms = session.opened.elapsed().as_millis() as u64,
            "overlay commit"
        );
        let Session {
            mode,
            frames,
            directory,
            ..
        } = session;

        let recording_format = match format.as_deref() {
            Some("gif") => screenx_record::RecordingFormat::Gif,
            _ => screenx_record::RecordingFormat::Mp4,
        };
        let annotations = document
            .filter(|json| !json.trim().is_empty())
            .map(|json| (json, overlay_png));
        let selection: Rect = rect.into();
        let result = match frames
            .into_iter()
            .find(|frame| frame.monitor.id == monitor_id)
        {
            Some(frame) if mode == OverlayMode::Record => {
                let monitor = frame.monitor.clone();
                let start_app = app.clone();
                let started = app.run_on_main_thread(move || {
                    if let Err(error) = crate::record::start(
                        start_app.clone(),
                        monitor,
                        selection,
                        recording_format,
                        audio.unwrap_or(true),
                        camera.unwrap_or(false),
                        cursor.unwrap_or(true),
                        screenx_store::CaptureMode::Region,
                        None,
                    ) {
                        tracing::warn!(%error, "could not start recording");
                        let _ = start_app.emit_to(
                            EventTarget::labeled("main"),
                            "capture://error",
                            error.to_string(),
                        );
                    }
                });
                if let Err(error) = started {
                    Err(ScreenxError::Other(format!(
                        "start recording window: {error}"
                    )))
                } else {
                    Ok(CommitResult {
                        id: String::new(),
                        file_path: String::new(),
                        width: selection.width,
                        height: selection.height,
                        bytes: 0,
                        copied: false,
                    })
                }
            }
            Some(frame) => finish(
                &app,
                &state,
                frame,
                selection,
                mode,
                &directory,
                annotations,
            ),
            None => Err(ScreenxError::MonitorNotFound(monitor_id)),
        };
        let _ = std::fs::remove_dir_all(&directory);
        let committed = result.map_err(AppError::from)?;
        if let Some(intent) = intent {
            let capture_id = committed.id.clone();
            let main_app = app_for_intent.clone();
            let _ = app_for_intent.run_on_main_thread(move || match intent {
                CaptureIntent::Editor => {
                    if let Err(error) = crate::editor::open_window(&main_app, &capture_id) {
                        tracing::warn!("could not open the editor: {error}");
                    }
                }
                CaptureIntent::Pin => {
                    if let Err(error) = crate::pin::open_pin(&main_app, &capture_id) {
                        tracing::warn!("could not open the pin: {error}");
                    }
                }
            });
        }
        Ok(committed)
    })
    .await
    .map_err(|error| AppError::new("CAPTURE_FAILED", format!("commit failed: {error}"), None))?
}

#[tauri::command]
pub fn overlay_cancel(app: AppHandle) -> Result<(), AppError> {
    overlay::close(&app);
    if let Some(session) = app.state::<AppState>().capture.take() {
        let _ = std::fs::remove_dir_all(session.directory);
    }
    Ok(())
}

#[tauri::command]
pub fn overlay_copy_color(app: AppHandle, hex: String) -> Result<(), AppError> {
    let normalized = hex.trim().to_ascii_uppercase();
    let valid = normalized.len() == 7
        && normalized.starts_with('#')
        && normalized[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return Err(AppError::from(ScreenxError::InvalidInput(
            "color swatches are written as #RRGGBB".into(),
        )));
    }
    clipboard::copy_text(&app, normalized)
        .map_err(|error| AppError::new("UNKNOWN", error, Some("Check clipboard permissions.")))
}

#[tauri::command]
pub fn overlay_color(
    state: State<'_, AppState>,
    monitor_id: u32,
    x: u32,
    y: u32,
) -> Result<String, AppError> {
    let slot = state.capture.lock();
    let Slot::Open(session) = &*slot else {
        return Err(AppError::from(ScreenxError::InvalidInput(
            "no capture is open".into(),
        )));
    };
    let frame = session
        .frames
        .iter()
        .find(|frame| frame.monitor.id == monitor_id)
        .ok_or(ScreenxError::MonitorNotFound(monitor_id))?;
    let [red, green, blue, _] = frame
        .image
        .pixel(x, y)
        .ok_or_else(|| ScreenxError::InvalidInput("sample point is outside the frame".into()))?;
    Ok(format!("#{red:02X}{green:02X}{blue:02X}"))
}

#[tauri::command]
pub fn toast_payload(state: State<'_, AppState>) -> Option<ToastPayload> {
    state.capture.toast()
}

#[tauri::command]
pub fn capture_status(state: State<'_, AppState>) -> CaptureStatus {
    let conflicts = state.capture.hotkey_errors();
    CaptureStatus {
        hotkey_error: conflicts.first().map(|conflict| {
            format!(
                "{} is already used by another app. Pick a different shortcut in Settings.",
                conflict.accelerator
            )
        }),
        hotkey_conflicts: conflicts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_round_trip_through_serde() {
        for (mode, text) in [
            (OverlayMode::Region, "\"region\""),
            (OverlayMode::Window, "\"window\""),
            (OverlayMode::Monitor, "\"monitor\""),
            (OverlayMode::Fullscreen, "\"fullscreen\""),
            (OverlayMode::Last, "\"last\""),
        ] {
            assert_eq!(serde_json::to_string(&mode).expect("serialize"), text);
        }
    }

    #[test]
    fn last_commits_as_region() {
        assert_eq!(OverlayMode::Last.store_mode(), CaptureMode::Region);
    }

    #[test]
    fn physical_rect_needs_all_fields() {
        let parsed: PhysicalRect =
            serde_json::from_str(r#"{"x":1,"y":2,"width":30,"height":40}"#).expect("parse");
        assert_eq!(Rect::from(parsed), Rect::new(1, 2, 30, 40));
        assert!(serde_json::from_str::<PhysicalRect>(r#"{"x":1}"#).is_err());
    }
}
