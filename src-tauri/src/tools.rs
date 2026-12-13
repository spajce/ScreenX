//! Tool commands: QR scanning and generation.
//!
//! Commands stay thin: decode/encode lives in `screenx-vision`, file naming and
//! storage mirrors captures so tool output lands next to screenshots.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, State};

use crate::capture::save::destination;
use crate::error::AppError;
use crate::settings::Settings;
use crate::state::AppState;
use screenx_store::{CaptureKind, NewCapture};
use screenx_vision::OcrLine;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedQr {
    pub path: String,
    pub preview_path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
}

/// Decodes the first QR symbol in a capture. `None` means the picture has no
/// readable code, which is a normal result rather than an error.
#[tauri::command]
pub async fn qr_scan(
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<Option<screenx_vision::QrDetection>, AppError> {
    let path = PathBuf::from(state.history.get(&capture_id)?.file_path);
    tauri::async_runtime::spawn_blocking(move || scan_file(&path))
        .await
        .map_err(|error| AppError::other(format!("QR scan task failed: {error}")))?
}

/// Renders text as a QR PNG next to captures. Generated codes are not added to
/// history; the Tools surface shows a preview and can copy the file path.
#[tauri::command]
pub async fn qr_generate(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
    size: Option<u32>,
) -> Result<GeneratedQr, AppError> {
    let settings = state.settings.get();
    tauri::async_runtime::spawn_blocking(move || render_and_save(&app, &settings, &text, size))
        .await
        .map_err(|error| AppError::other(format!("QR encode task failed: {error}")))?
}

fn scan_file(path: &Path) -> Result<Option<screenx_vision::QrDetection>, AppError> {
    let image = image::open(path)
        .map_err(|error| AppError::other(format!("open {}: {error}", path.display())))?
        .to_rgba8();
    screenx_vision::scan_qr(&image).map_err(AppError::from)
}

fn render_and_save(
    app: &AppHandle,
    settings: &Settings,
    text: &str,
    size: Option<u32>,
) -> Result<GeneratedQr, AppError> {
    let image = screenx_vision::generate_qr(text, size.unwrap_or(512))?;
    let directory = destination(app, settings)?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| AppError::other(format!("create {}: {error}", directory.display())))?;

    let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    let mut path = directory.join(format!("QR {stamp}.png"));
    let mut counter = 2;
    while path.exists() {
        path = directory.join(format!("QR {stamp} {counter}.png"));
        counter += 1;
    }

    image
        .save(&path)
        .map_err(|error| AppError::other(format!("write {}: {error}", path.display())))?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    // The asset protocol is scoped to the cache directory and the thumbnail
    // tree, so stage a copy there for the in-app preview.
    let preview = app
        .path()
        .app_cache_dir()
        .map_err(|error| AppError::other(format!("resolve cache dir: {error}")))?
        .join("tools");
    std::fs::create_dir_all(&preview)
        .map_err(|error| AppError::other(format!("create {}: {error}", preview.display())))?;
    let preview_path = preview.join(format!("qr-{stamp}.png"));
    std::fs::copy(&path, &preview_path)
        .map_err(|error| AppError::other(format!("stage {}: {error}", preview_path.display())))?;

    tracing::info!(path = %path.display(), width = image.width(), height = image.height(), "qr generated");

    Ok(GeneratedQr {
        path: path.display().to_string(),
        preview_path: preview_path.display().to_string(),
        file_name,
        width: image.width(),
        height: image.height(),
    })
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundCutout {
    pub capture_id: String,
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

/// Removes the background of an image capture and files the cutout in history.
#[tauri::command]
pub async fn remove_background(
    app: AppHandle,
    state: State<'_, AppState>,
    capture_id: String,
) -> Result<BackgroundCutout, AppError> {
    let row = state.history.get(&capture_id)?;
    if row.kind != screenx_store::CaptureKind::Image {
        return Err(AppError::from(screenx_core::ScreenxError::InvalidInput(
            "Only images can be cut out.".into(),
        )));
    }
    let settings = state.settings.get();
    tauri::async_runtime::spawn_blocking(move || cutout_sync(&app, &row, &settings))
        .await
        .map_err(|error| AppError::other(format!("background task failed: {error}")))?
}

fn cutout_sync(
    app: &AppHandle,
    row: &screenx_store::CaptureSummary,
    settings: &Settings,
) -> Result<BackgroundCutout, AppError> {
    let source = PathBuf::from(&row.file_path);
    let image = screenx_capture::load_image(&source)?;
    let models_dir = app.state::<AppState>().paths.models_dir.clone();
    let cutout = screenx_vision::background::remove_background(&image, &models_dir)?;

    let directory = destination(app, settings)?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| AppError::other(format!("create {}: {error}", directory.display())))?;
    let stem = source
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "ScreenX".into());
    let base = format!("{stem} (cutout)");
    let mut path = directory.join(format!("{base}.png"));
    let mut counter = 2;
    while path.exists() {
        path = directory.join(format!("{base} {counter}.png"));
        counter += 1;
    }
    let bytes = screenx_capture::encode_image(&cutout, screenx_capture::OutputFormat::Png)?;
    std::fs::write(&path, &bytes)
        .map_err(|error| AppError::other(format!("write {}: {error}", path.display())))?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let state = app.state::<AppState>();
    let summary = state
        .history
        .insert(&NewCapture {
            kind: CaptureKind::Image,
            mode: row.mode,
            width: cutout.width(),
            height: cutout.height(),
            format: "png".into(),
            file_path: path.display().to_string(),
            thumb_path: crate::capture::save::save_thumb(&state.paths.thumbs_dir, &cutout, 320),
            app_name: row.app_name.clone(),
            monitor: row.monitor.clone(),
            bytes: bytes.len() as u64,
            annotation_json: None,
        })
        .map_err(AppError::from)?;
    tracing::info!(path = %path.display(), width = cutout.width(), height = cutout.height(), "background cutout saved");
    Ok(BackgroundCutout {
        capture_id: summary.id,
        path: path.display().to_string(),
        file_name,
        width: cutout.width(),
        height: cutout.height(),
        bytes: bytes.len() as u64,
    })
}

/// Dev-only round trip: generate a code, then scan the saved file.
#[cfg(any(debug_assertions, feature = "dev-hooks"))]
pub fn dev_roundtrip(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.settings.get();
    match render_and_save(app, &settings, "https://screenx.app/qr-demo", Some(512)) {
        Ok(generated) => match scan_file(Path::new(&generated.path)) {
            Ok(Some(detection)) => tracing::info!(
                path = %generated.path,
                preview = %generated.preview_path,
                text = %detection.text,
                "qr dev roundtrip ok"
            ),
            Ok(None) => tracing::warn!(path = %generated.path, "qr dev roundtrip: no symbol found"),
            Err(error) => tracing::warn!(%error, "qr dev roundtrip scan failed"),
        },
        Err(error) => tracing::warn!(%error, "qr dev roundtrip generate failed"),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedCopy {
    pub capture_id: String,
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub format: String,
}

/// Writes a resized, re-encoded copy of an image capture and files it in
/// history, so the result is browsable like any other capture.
#[tauri::command]
pub async fn export_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    capture_id: String,
    format: String,
    max_edge: Option<u32>,
) -> Result<ExportedCopy, AppError> {
    let row = state.history.get(&capture_id)?;
    if row.kind != CaptureKind::Image {
        return Err(AppError::other("Only images can be exported this way."));
    }
    let output_format = screenx_capture::OutputFormat::parse(&format)?;
    let settings = state.settings.get();

    tauri::async_runtime::spawn_blocking(move || {
        export_copy_sync(&app, &row, output_format, max_edge, &settings)
    })
    .await
    .map_err(|error| AppError::other(format!("export task failed: {error}")))?
}

fn export_copy_sync(
    app: &AppHandle,
    row: &screenx_store::CaptureSummary,
    output_format: screenx_capture::OutputFormat,
    max_edge: Option<u32>,
    settings: &Settings,
) -> Result<ExportedCopy, AppError> {
    let source = PathBuf::from(&row.file_path);
    let image = screenx_capture::load_image(&source)?;
    let image = match max_edge {
        Some(edge) if edge > 0 => screenx_capture::fit_to_edge(image, edge),
        _ => image,
    };
    let (width, height) = image.dimensions();
    let bytes = screenx_capture::encode_image(&image, output_format)?;

    let directory = destination(app, settings)?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| AppError::other(format!("create {}: {error}", directory.display())))?;

    let stem = source
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "ScreenX".into());
    let base = format!("{stem}-{width}x{height}");
    let mut path = directory.join(format!("{base}.{}", output_format.extension()));
    let mut counter = 2;
    while path.exists() {
        path = directory.join(format!("{base} {counter}.{}", output_format.extension()));
        counter += 1;
    }
    std::fs::write(&path, &bytes)
        .map_err(|error| AppError::other(format!("write {}: {error}", path.display())))?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let state = app.state::<AppState>();
    let summary = state
        .history
        .insert(&NewCapture {
            kind: CaptureKind::Image,
            mode: row.mode,
            width,
            height,
            format: output_format.extension().into(),
            file_path: path.display().to_string(),
            thumb_path: crate::capture::save::save_thumb(&state.paths.thumbs_dir, &image, 320),
            app_name: row.app_name.clone(),
            monitor: row.monitor.clone(),
            bytes: bytes.len() as u64,
            annotation_json: None,
        })
        .map_err(AppError::from)?;

    tracing::info!(path = %path.display(), width, height, "capture exported as a copy");

    Ok(ExportedCopy {
        capture_id: summary.id,
        path: path.display().to_string(),
        file_name,
        width,
        height,
        bytes: bytes.len() as u64,
        format: output_format.extension().into(),
    })
}

/// Dev-only: export the newest existing image as a 1024 px WebP.
#[cfg(any(debug_assertions, feature = "dev-hooks"))]
pub fn dev_export(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.settings.get();
    let rows = match state.history.list("", 20) {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(%error, "export demo: history failed");
            return;
        }
    };
    let Some(row) = rows
        .iter()
        .find(|row| row.kind == CaptureKind::Image && Path::new(&row.file_path).exists())
    else {
        tracing::warn!("export demo: no image capture available");
        return;
    };

    match export_copy_sync(
        app,
        row,
        screenx_capture::OutputFormat::Webp,
        Some(1024),
        &settings,
    ) {
        Ok(copy) => tracing::info!(
            path = %copy.path,
            width = copy.width,
            height = copy.height,
            bytes = copy.bytes,
            "export demo ok"
        ),
        Err(error) => tracing::warn!(%error, "export demo failed"),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResult {
    pub text: String,
    pub lines: Vec<OcrLine>,
    pub engine: String,
    pub duration_ms: u64,
}

/// Recognizes text in an image capture. Models download once into the app's
/// data directory; the engine is reused across calls.
#[tauri::command]
pub async fn ocr_scan(app: AppHandle, capture_id: String) -> Result<OcrResult, AppError> {
    let row = app.state::<AppState>().history.get(&capture_id)?;
    if row.kind != CaptureKind::Image {
        return Err(AppError::other("Only images can be read."));
    }
    let source = PathBuf::from(&row.file_path);

    tauri::async_runtime::spawn_blocking(move || {
        let started = std::time::Instant::now();
        let models_dir = app
            .path()
            .app_data_dir()
            .map_err(|error| AppError::other(format!("data directory: {error}")))?
            .join("models")
            .join("ocrs");
        let state = app.state::<AppState>();
        let mut guard = state
            .ocr
            .lock()
            .map_err(|_| AppError::other("OCR engine lock was poisoned."))?;
        if guard.is_none() {
            let models = screenx_vision::ensure_models(&models_dir)?;
            *guard = Some(screenx_vision::OcrRuntime::new(models));
        }
        let runtime = guard.as_ref().expect("runtime was just created");
        let image = screenx_capture::load_image(&source)?;
        let lines = runtime.recognize(&image)?;
        let text = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let duration_ms = started.elapsed().as_millis() as u64;
        tracing::info!(lines = lines.len(), duration_ms, "ocr finished");
        Ok::<OcrResult, AppError>(OcrResult {
            text,
            lines,
            engine: "ocrs".into(),
            duration_ms,
        })
    })
    .await
    .map_err(|error| AppError::other(format!("OCR task failed: {error}")))?
}

/// Dev-only: OCR the newest existing image capture.
#[cfg(any(debug_assertions, feature = "dev-hooks"))]
pub fn dev_ocr(app: &AppHandle) {
    let state = app.state::<AppState>();
    let rows = match state.history.list("", 20) {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(%error, "ocr demo: history failed");
            return;
        }
    };
    let explicit = std::env::var_os("SCREENX_OCR_FILE").map(PathBuf::from);
    let source = match explicit {
        Some(path) => path,
        None => match rows
            .iter()
            .find(|row| row.kind == CaptureKind::Image && Path::new(&row.file_path).exists())
        {
            Some(row) => PathBuf::from(&row.file_path),
            None => {
                tracing::warn!("ocr demo: no image capture available");
                return;
            }
        },
    };
    let handle = app.clone();
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let models_dir = match handle.path().app_data_dir() {
            Ok(dir) => dir.join("models").join("ocrs"),
            Err(error) => {
                tracing::warn!(%error, "ocr demo: data dir");
                return;
            }
        };
        let models = match screenx_vision::ensure_models(&models_dir) {
            Ok(models) => models,
            Err(error) => {
                tracing::warn!(%error, "ocr demo: models");
                return;
            }
        };
        let image = match screenx_capture::load_image(&source) {
            Ok(image) => image,
            Err(error) => {
                tracing::warn!(%error, "ocr demo: image");
                return;
            }
        };
        let runtime = screenx_vision::OcrRuntime::new(models);
        match runtime.recognize(&image) {
            Ok(lines) => {
                tracing::info!(
                    lines = lines.len(),
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    first = lines.first().map(|line| line.text.as_str()).unwrap_or(""),
                    "ocr demo ok"
                );
                for line in lines.iter().take(5) {
                    tracing::info!(text = %line.text, "ocr line");
                }
            }
            Err(error) => tracing::warn!(%error, "ocr demo failed"),
        }
    });
}
