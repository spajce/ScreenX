//! Pinned captures: small always-on-top windows showing one image.
//!
//! Pins are plain webview windows tagged `pin-<capture id>`, so creating a pin
//! twice focuses the existing window instead of stacking duplicates. The window
//! itself is transparent-free and sized to the capture's logical dimensions, so
//! a pin keeps the on-screen size of what it shows.

use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::AppError;
use crate::state::AppState;

pub const PIN_PREFIX: &str = "pin-";
const MAX_LOGICAL_WIDTH: f64 = 1200.0;
const MIN_LOGICAL_WIDTH: f64 = 96.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinPayload {
    pub id: String,
    pub image_path: String,
    pub file_name: String,
    /// Logical size the window should use, honoring the capture's pixel density.
    pub logical_width: f64,
    pub logical_height: f64,
}

fn label_for(capture_id: &str) -> String {
    format!("{PIN_PREFIX}{capture_id}")
}

fn payload(app: &AppHandle, capture_id: &str) -> Result<PinPayload, AppError> {
    let state = app.state::<AppState>();
    let row = state.history.get(capture_id).map_err(AppError::from)?;
    if !Path::new(&row.file_path).is_file() {
        return Err(AppError::other("The capture file is missing from disk."));
    }

    let source = Path::new(&row.file_path);
    let extension = source
        .extension()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "png".into());
    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|error| AppError::other(format!("No cache directory: {error}")))?
        .join("pins");
    std::fs::create_dir_all(&cache_dir).map_err(|error| AppError::other(error.to_string()))?;
    let cached = cache_dir.join(format!("{}.{}", row.id, extension));
    std::fs::copy(&row.file_path, &cached)
        .map_err(|error| AppError::other(format!("Could not stage the pin image: {error}")))?;

    let monitor_scale = app
        .get_webview_window("main")
        .and_then(|window| window.current_monitor().ok().flatten())
        .map(|monitor| monitor.scale_factor())
        .unwrap_or(1.0)
        .max(1.0);

    let mut logical_width = row.width as f64 / monitor_scale;
    if logical_width > MAX_LOGICAL_WIDTH {
        logical_width = MAX_LOGICAL_WIDTH;
    }
    logical_width = logical_width.max(MIN_LOGICAL_WIDTH);
    let logical_height = logical_width * (row.height as f64 / row.width.max(1) as f64);

    Ok(PinPayload {
        id: row.id.clone(),
        image_path: cached.to_string_lossy().into_owned(),
        file_name: Path::new(&row.file_path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        logical_width: logical_width.round(),
        logical_height: logical_height.round(),
    })
}

#[tauri::command]
pub fn pin_payload(app: AppHandle, capture_id: String) -> Result<PinPayload, AppError> {
    payload(&app, &capture_id)
}

/// Create (or focus) a pin window. Shared by the command, the capture intent,
/// and history actions.
pub(crate) fn open_pin(app: &AppHandle, capture_id: &str) -> Result<PinPayload, AppError> {
    let pin = payload(app, capture_id)?;
    if let Some(existing) = app.get_webview_window(&label_for(capture_id)) {
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(pin);
    }

    let route = format!("index.html#pin={capture_id}");
    // `cursor_position` is physical; window placement is logical. Clamp the pin
    // inside the display so a cursor near the edge does not push it off-screen.
    let scale = app
        .get_webview_window("main")
        .and_then(|window| window.current_monitor().ok().flatten())
        .map(|monitor| monitor.scale_factor())
        .unwrap_or(1.0)
        .max(1.0);
    let (x, y) = app
        .cursor_position()
        .map(|point| (point.x / scale + 24.0, point.y / scale + 24.0))
        .unwrap_or((160.0, 160.0));
    let (x, y) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| {
            let bounds = monitor.size().to_logical::<f64>(monitor.scale_factor());
            let origin = monitor.position().to_logical::<f64>(monitor.scale_factor());
            (
                x.min(origin.x + bounds.width - pin.logical_width - 16.0)
                    .max(origin.x + 16.0),
                y.min(origin.y + bounds.height - pin.logical_height - 16.0)
                    .max(origin.y + 16.0),
            )
        })
        .unwrap_or((x, y));

    let builder =
        WebviewWindowBuilder::new(app, label_for(capture_id), WebviewUrl::App(route.into()))
            .title("ScreenX Pin")
            .inner_size(pin.logical_width, pin.logical_height)
            .position(x, y)
            .decorations(false)
            .shadow(true)
            .resizable(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .min_inner_size(pin.logical_width.min(MIN_LOGICAL_WIDTH), 48.0);
    // Pins are meant to float above the desktop; on macOS that includes every
    // Space, not just the one they were opened on.
    let builder = if cfg!(target_os = "macos") {
        builder.visible_on_all_workspaces(true)
    } else {
        builder
    };
    builder
        .build()
        .map_err(|error| AppError::other(format!("Could not open the pin: {error}")))?;

    let _ = app.emit_to(
        tauri::EventTarget::labeled(label_for(capture_id)),
        "pin://opened",
        &pin,
    );
    Ok(pin)
}

#[tauri::command]
pub async fn pin_capture(app: AppHandle, capture_id: String) -> Result<PinPayload, AppError> {
    // Async on purpose: a sync command runs on the main thread, and building a
    // webview window there deadlocks the event loop on Windows (the command
    // never returns and the pin never appears).
    open_pin(&app, &capture_id)
}

#[tauri::command]
pub fn pin_close(app: AppHandle, capture_id: String) -> Result<(), AppError> {
    if let Some(window) = app.get_webview_window(&label_for(&capture_id)) {
        window
            .close()
            .map_err(|error| AppError::other(format!("Could not close the pin: {error}")))?;
    }
    if let Ok(cache_dir) = app.path().app_cache_dir() {
        for extension in ["png", "jpg", "jpeg", "webp"] {
            let _ = std::fs::remove_file(
                cache_dir
                    .join("pins")
                    .join(format!("{capture_id}.{extension}")),
            );
        }
    }
    Ok(())
}

/// Copy the pinned image back to the clipboard without touching the source file.
#[tauri::command]
pub fn pin_copy(app: AppHandle, capture_id: String) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    let row = state.history.get(&capture_id).map_err(AppError::from)?;
    let image = image::open(&row.file_path)
        .map_err(|error| AppError::other(format!("Could not read the capture: {error}")))?
        .to_rgba8();
    let raster = screenx_capture::RasterImage::new(image.width(), image.height(), image.into_raw())
        .map_err(AppError::from)?;
    crate::capture::copy_image(&app, raster).map_err(|error| AppError::other(error.to_string()))?;
    Ok(())
}

/// Resize a pin in place while preserving the image aspect ratio.
#[tauri::command]
pub fn pin_zoom(app: AppHandle, capture_id: String, factor: f64) -> Result<(), AppError> {
    let Some(window) = app.get_webview_window(&label_for(&capture_id)) else {
        return Err(AppError::not_found("That pin is no longer open."));
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
    let current = window
        .inner_size()
        .map_err(|error| AppError::other(error.to_string()))?;
    let current_logical = current.width as f64 / scale;
    let width = (current_logical * factor.clamp(0.5, 2.0)).clamp(MIN_LOGICAL_WIDTH, 2400.0);
    let ratio = current.height as f64 / current.width.max(1) as f64;
    window
        .set_size(tauri::LogicalSize::new(width, (width * ratio).max(48.0)))
        .map_err(|error| AppError::other(error.to_string()))?;
    Ok(())
}
