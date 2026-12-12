//! Trim an existing recording into a new clip.
//!
//! Trimming reuses the encoder-free path: FFmpeg rewraps the selected span
//! (`-c copy`) so a cut takes milliseconds and never re-encodes the picture.
//! Cuts therefore land on the nearest keyframe, which is the trade every
//! lightweight trimmer makes; the UI says so next to the Save button.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget, Manager};

use crate::capture::{CommitResult, ToastPayload, show_toast};
use crate::error::AppError;
use crate::mp4::locate_ffmpeg;
use crate::state::AppState;
use screenx_core::{Result as CoreResult, ScreenxError};
use screenx_store::{CaptureKind, NewCapture};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrimRequest {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrimResult {
    pub capture_id: String,
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub duration_ms: u64,
}

const MIN_SPAN_MS: u64 = 200;

fn unique_path(directory: &Path, stem: &str) -> PathBuf {
    let mut candidate = directory.join(format!("{stem}.mp4"));
    let mut index = 2;
    while candidate.exists() {
        candidate = directory.join(format!("{stem} {index}.mp4"));
        index += 1;
    }
    candidate
}

/// Copy the `[start_ms, end_ms)` span into a new MP4 next to the source.
pub fn trim(app: &AppHandle, request: &TrimRequest) -> CoreResult<(PathBuf, u64, u64)> {
    let state = app.state::<AppState>();
    let row = state.history.get(&request.id)?;
    if row.kind != CaptureKind::Video {
        return Err(ScreenxError::InvalidInput(
            "Only MP4 recordings can be trimmed.".into(),
        ));
    }
    if request.end_ms <= request.start_ms + MIN_SPAN_MS {
        return Err(ScreenxError::InvalidInput(
            "The selected span is too short to save.".into(),
        ));
    }
    let source = PathBuf::from(&row.file_path);
    if !source.is_file() {
        return Err(ScreenxError::NotFound);
    }
    let ffmpeg = locate_ffmpeg(app).ok_or_else(crate::mp4::missing_encoder_error)?;
    let directory = source.parent().unwrap_or_else(|| Path::new("."));
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("recording");
    let output = unique_path(directory, &format!("{stem}-trimmed"));
    let start = request.start_ms as f64 / 1000.0;
    let end = request.end_ms as f64 / 1000.0;
    let result = crate::mp4::ffmpeg_command(&ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            &format!("{start:.3}"),
            "-to",
            &format!("{end:.3}"),
            "-i",
        ])
        .arg(&source)
        .args(["-map", "0", "-c", "copy", "-movflags", "+faststart"])
        .arg(&output)
        .output()
        .map_err(|error| ScreenxError::Other(format!("start the trimmer: {error}")))?;
    if !result.status.success() {
        let _ = std::fs::remove_file(&output);
        let detail = String::from_utf8_lossy(&result.stderr);
        let detail = detail.trim().lines().last().unwrap_or("unknown error");
        return Err(ScreenxError::Other(format!(
            "could not trim the recording: {detail}"
        )));
    }
    let bytes = std::fs::metadata(&output)
        .map_err(|error| ScreenxError::Storage(error.to_string()))?
        .len();
    Ok((output, bytes, request.end_ms - request.start_ms))
}

#[tauri::command]
pub async fn recording_trim(
    app: AppHandle,
    request: TrimRequest,
) -> std::result::Result<TrimResult, AppError> {
    let handle = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let row = state.history.get(&request.id).map_err(AppError::from)?;
        let (path, bytes, duration_ms) = trim(&handle, &request).map_err(AppError::from)?;
        let capture = NewCapture {
            kind: CaptureKind::Video,
            mode: row.mode,
            width: row.width,
            height: row.height,
            format: "mp4".into(),
            file_path: path.to_string_lossy().into_owned(),
            thumb_path: None,
            app_name: row.app_name.clone(),
            monitor: row.monitor.clone(),
            bytes,
            annotation_json: None,
        };
        let inserted = state.history.insert(&capture).map_err(AppError::from)?;
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let payload = ToastPayload {
            title: "Trim saved".into(),
            body: format!("{} × {} · {file_name}", row.width, row.height),
        };
        state.capture.set_toast(payload);
        if let Ok(monitors) = screenx_capture::list_monitors()
            && let Some(primary) = monitors.first()
        {
            let _ = show_toast(&handle, primary);
        }
        let _ = handle.emit_to(
            EventTarget::labeled("main"),
            "capture://committed",
            CommitResult {
                id: inserted.id.clone(),
                file_path: path.to_string_lossy().into_owned(),
                width: row.width,
                height: row.height,
                bytes,
                copied: false,
            },
        );
        if let Some(window) = handle.get_webview_window("trim") {
            let _ = window.close();
        }
        tracing::info!(file = %file_name, bytes, "trim saved");
        Ok::<_, AppError>(TrimResult {
            capture_id: inserted.id,
            path: path.to_string_lossy().into_owned(),
            file_name,
            width: row.width,
            height: row.height,
            bytes,
            duration_ms,
        })
    })
    .await
    .map_err(|error| AppError::other(format!("trim thread: {error}")))??;
    Ok(outcome)
}

#[tauri::command]
pub fn trim_close(app: AppHandle) {
    if let Some(window) = app.get_webview_window("trim") {
        let _ = window.close();
    }
}

#[tauri::command]
pub async fn trim_open(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), AppError> {
    let row = state.history.get(&id).map_err(AppError::from)?;
    if row.kind != CaptureKind::Video {
        return Err(AppError::new(
            "INVALID_INPUT",
            "Only recordings can be trimmed.",
            Some("Images are edited with the annotation editor."),
        ));
    }
    if !PathBuf::from(&row.file_path).is_file() {
        return Err(AppError::new(
            "NOT_FOUND",
            "This recording's file is missing.",
            Some("It may have been moved or deleted outside ScreenX."),
        ));
    }
    if let Some(existing) = app.get_webview_window("trim") {
        let _ = existing.set_focus();
        return Ok(());
    }
    // Async on purpose: a sync command runs on the main thread, and building a
    // webview window there leaves the new webview stuck on `about:blank` on
    // Windows (the same teardown-in-the-same-tick trap the window picker hit).
    tauri::WebviewWindowBuilder::new(
        &app,
        "trim",
        tauri::WebviewUrl::App(format!("index.html#trim={id}").into()),
    )
    .title("Trim recording")
    .inner_size(720.0, 560.0)
    .min_inner_size(520.0, 420.0)
    .build()
    .map_err(|error| AppError::other(format!("open the trim window: {error}")))?;
    Ok(())
}
