//! Editor window lifecycle and export commands.
//!
//! The webview owns the annotation document and renders the vector preview;
//! this module decodes the frozen source, applies the Rust effect pass,
//! composites the annotation raster, and owns files, history, and clipboard.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use screenx_annotate::{CanvasImage, Document, ExportFormat, export_image};
use screenx_core::{Result as ScreenxResult, ScreenxError};
use screenx_store::{CaptureMode, NewCapture};

use crate::capture::{ToastPayload, copy_image, show_toast};
use crate::error::AppError;
use crate::state::AppState;

pub const EDITOR_LABEL: &str = "editor";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorLoad {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub image_path: String,
    pub draft_json: Option<String>,
    pub file_name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedImage {
    pub path: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub copied: bool,
    pub capture_id: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportAction {
    Copy,
    Save,
}

/// Open (or focus) the editor window for a capture.
pub(crate) fn open_window(app: &AppHandle, capture_id: &str) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    state.history.get(capture_id).map_err(AppError::from)?;

    if let Some(window) = app.get_webview_window(EDITOR_LABEL) {
        window.show().map_err(AppError::from)?;
        window.set_focus().map_err(AppError::from)?;
        return Ok(());
    }

    // Dev-only demo/export flags; ignored in normal builds.
    #[allow(unused_mut)]
    let mut route = format!("index.html#editor={capture_id}");
    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    {
        if std::env::var_os("SCREENX_EDITOR_DEMO").is_some() {
            route.push_str("&demo=1");
        }
        if let Ok(format) = std::env::var("SCREENX_EDITOR_FORMAT") {
            route.push_str(&format!("&format={format}"));
        }
        if let Ok(selection) = std::env::var("SCREENX_EDITOR_SELECT") {
            route.push_str(&format!("&select={selection}"));
        }
        if let Ok(action) = std::env::var("SCREENX_EDITOR_EXPORT") {
            route.push_str(if action == "save" {
                "&export=save"
            } else {
                "&export=copy"
            });
        }
    }

    WebviewWindowBuilder::new(app, EDITOR_LABEL, WebviewUrl::App(route.into()))
        .title("ScreenX Editor")
        .inner_size(1280.0, 800.0)
        .min_inner_size(980.0, 640.0)
        .resizable(true)
        .build()
        .map_err(AppError::from)?;

    Ok(())
}

#[tauri::command]
pub async fn editor_open(app: AppHandle, capture_id: String) -> Result<(), AppError> {
    open_window(&app, &capture_id)
}

#[tauri::command]
pub fn editor_close(app: AppHandle) -> Result<(), AppError> {
    if let Some(window) = app.get_webview_window(EDITOR_LABEL) {
        window.close().map_err(AppError::from)?;
    }
    Ok(())
}

/// Load everything the editor needs. The base image is copied into the cache
/// once so the asset protocol can serve it.
#[tauri::command]
pub async fn editor_load(app: AppHandle, capture_id: String) -> Result<EditorLoad, AppError> {
    let state = app.state::<AppState>();
    let summary = state.history.get(&capture_id).map_err(AppError::from)?;
    if summary.kind != screenx_store::CaptureKind::Image {
        return Err(AppError::from(ScreenxError::InvalidInput(
            "This capture is a recording, not an image.".into(),
        )));
    }

    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|error| AppError::from(ScreenxError::Other(error.to_string())))?
        .join("editor");
    std::fs::create_dir_all(&cache_dir).map_err(|error| AppError::other(error.to_string()))?;
    let image_path = cache_dir.join(format!("{capture_id}.png"));

    if !image_path.exists() {
        let source = Path::new(&summary.file_path);
        let decoded = image::open(source)
            .map_err(|error| AppError::other(format!("could not open the capture: {error}")))?;
        decoded
            .to_rgba8()
            .save_with_format(&image_path, image::ImageFormat::Png)
            .map_err(|error| AppError::other(format!("could not cache the capture: {error}")))?;
    }

    let draft_path = draft_path(&app, &capture_id);
    let draft_json = std::fs::read_to_string(&draft_path).ok();
    let file_name = Path::new(&summary.file_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("{capture_id}.png"));

    Ok(EditorLoad {
        id: capture_id,
        width: summary.width,
        height: summary.height,
        image_path: image_path.to_string_lossy().into_owned(),
        draft_json,
        file_name,
    })
}

fn draft_path(app: &AppHandle, capture_id: &str) -> PathBuf {
    app.state::<AppState>()
        .paths
        .drafts_dir
        .join(format!("{capture_id}.json"))
}

#[tauri::command]
pub fn editor_save_draft(
    app: AppHandle,
    capture_id: String,
    document: String,
) -> Result<(), AppError> {
    Document::from_json(&document)?;
    let path = draft_path(&app, &capture_id);
    let directory = path
        .parent()
        .ok_or_else(|| AppError::other("invalid draft path"))?;
    std::fs::create_dir_all(directory).map_err(|error| AppError::other(error.to_string()))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, document).map_err(|error| AppError::other(error.to_string()))?;
    std::fs::rename(&temporary, &path).map_err(|error| AppError::other(error.to_string()))?;
    Ok(())
}

#[tauri::command]
pub fn editor_import_image(app: AppHandle, path: String) -> Result<ImportedImage, AppError> {
    let image = image::open(&path)
        .map_err(|error| AppError::other(format!("Could not read that image: {error}")))?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let directory = app
        .path()
        .app_cache_dir()
        .map_err(|error| AppError::other(format!("No cache directory: {error}")))?
        .join("editor")
        .join("imports");
    std::fs::create_dir_all(&directory).map_err(|error| AppError::other(error.to_string()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let staged = directory.join(format!("{stamp}.png"));
    image
        .save_with_format(&staged, image::ImageFormat::Png)
        .map_err(|error| AppError::other(error.to_string()))?;
    Ok(ImportedImage {
        path: staged.to_string_lossy().into_owned(),
        width,
        height,
    })
}

#[tauri::command]
pub fn editor_discard_draft(app: AppHandle, capture_id: String) -> Result<(), AppError> {
    let path = draft_path(&app, &capture_id);
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(AppError::other(error.to_string())),
    }
}

/// Run the effect pass, composite the annotation PNG, save, index, and copy.
#[tauri::command]
pub async fn editor_export(
    app: AppHandle,
    capture_id: String,
    document: String,
    overlay_png: Option<String>,
    format: ExportFormat,
    action: ExportAction,
) -> Result<ExportResult, AppError> {
    let state = app.state::<AppState>();
    let summary = state.history.get(&capture_id).map_err(AppError::from)?;
    let document = Document::from_json(&document)?;

    let base = decode_base(&summary.file_path)?;

    let overlay = match overlay_png.as_deref() {
        Some(raw) if !raw.is_empty() => Some(decode_overlay(raw)?),
        _ => None,
    };

    let exported = export_image(&base, &document, overlay.as_ref(), format)?;

    let settings = state.settings.get();
    let extension = match format {
        ExportFormat::Png => "png",
        ExportFormat::Jpeg => "jpg",
        ExportFormat::Webp => "webp",
    };
    let directory = save_directory(&app, &settings);
    std::fs::create_dir_all(&directory).map_err(|error| AppError::other(error.to_string()))?;
    let stem = Path::new(&summary.file_path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "ScreenX".into());
    let path = unique_path(&directory, &format!("{stem}-annotated"), extension);
    std::fs::write(&path, &exported.bytes).map_err(|error| AppError::other(error.to_string()))?;

    let width = exported.image.width;
    let height = exported.image.height;
    let bytes = exported.bytes.len() as u64;
    state
        .history
        .insert(&NewCapture {
            kind: screenx_store::CaptureKind::Image,
            mode: CaptureMode::Region,
            width,
            height,
            format: extension.to_string(),
            file_path: path.to_string_lossy().into_owned(),
            thumb_path: None,
            app_name: summary.app_name.clone(),
            monitor: summary.monitor.clone(),
            bytes,
            annotation_json: Some(document.to_json().unwrap_or_default()),
        })
        .map_err(AppError::from)?;

    let copied = match action {
        ExportAction::Copy => {
            let copied =
                screenx_capture::RasterImage::new(width, height, exported.image.rgba.clone())
                    .map(|image| copy_image(&app, image).is_ok())
                    .unwrap_or(false);
            if !copied {
                tracing::warn!("clipboard copy after export failed");
            }
            copied
        }
        ExportAction::Save => false,
    };

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let state = app.state::<AppState>();
    state.capture.set_toast(ToastPayload {
        title: if copied {
            "Copied".into()
        } else {
            "Saved".into()
        },
        body: format!("{width} × {height} · {file_name}"),
    });
    if let Some(monitor) = pick_monitor(summary.monitor.as_deref()) {
        let _ = show_toast(&app, &monitor);
    }

    let _ = app.emit_to(
        tauri::EventTarget::labeled("main"),
        "capture://committed",
        &path.to_string_lossy().into_owned(),
    );

    Ok(ExportResult {
        file_name,
        path: path.to_string_lossy().into_owned(),
        width,
        height,
        bytes,
        copied,
        capture_id,
    })
}

fn save_directory(app: &AppHandle, settings: &crate::settings::Settings) -> PathBuf {
    let configured = settings.save_directory.trim();
    if !configured.is_empty() {
        return PathBuf::from(configured);
    }
    app.path()
        .picture_dir()
        .map(|dir| dir.join("ScreenX"))
        .unwrap_or_else(|_| app.state::<AppState>().paths.captures_dir.clone())
}

fn unique_path(directory: &Path, stem: &str, extension: &str) -> PathBuf {
    let mut candidate = directory.join(format!("{stem}.{extension}"));
    let mut suffix = 2;
    while candidate.exists() {
        candidate = directory.join(format!("{stem} {suffix}.{extension}"));
        suffix += 1;
    }
    candidate
}

fn decode_base(path: &str) -> ScreenxResult<CanvasImage> {
    let decoded =
        image::open(path).map_err(|error| ScreenxError::Other(format!("decode: {error}")))?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    CanvasImage::new(width, height, rgba.into_raw())
}

pub(crate) fn decode_overlay(raw: &str) -> ScreenxResult<CanvasImage> {
    let payload = raw
        .split_once("base64,")
        .map(|(_, payload)| payload)
        .unwrap_or(raw);
    let bytes = STANDARD
        .decode(payload)
        .map_err(|error| ScreenxError::InvalidInput(format!("annotation layer: {error}")))?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|error| ScreenxError::InvalidInput(format!("annotation layer: {error}")))?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    CanvasImage::new(width, height, rgba.into_raw())
}

fn pick_monitor(name: Option<&str>) -> Option<screenx_capture::MonitorInfo> {
    let monitors = screenx_capture::list_monitors().ok()?;
    monitors
        .iter()
        .find(|monitor| Some(monitor.name.as_str()) == name)
        .cloned()
        .or_else(|| monitors.into_iter().next())
}
