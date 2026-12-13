use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use screenx_capture::{MonitorInfo, list_monitors};
use screenx_store::CaptureSummary;

use crate::error::AppError;
use crate::settings::Settings;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub data_dir: String,
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle, state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        data_dir: state.paths.data_dir.display().to_string(),
    }
}

/// Enumerating monitors talks to the OS and can block; keep it off the
/// webview's thread.
#[tauri::command]
pub async fn monitors_list() -> Result<Vec<MonitorInfo>, AppError> {
    tauri::async_runtime::spawn_blocking(list_monitors)
        .await
        .map_err(|error| {
            AppError::new(
                "CAPTURE_FAILED",
                format!("monitor enumeration failed: {error}"),
                None,
            )
        })?
        .map_err(AppError::from)
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct HistoryQuery {
    pub search: Option<String>,
    pub limit: Option<u32>,
}

#[tauri::command]
pub fn history_list(
    state: State<'_, AppState>,
    query: Option<HistoryQuery>,
) -> Result<Vec<CaptureSummary>, AppError> {
    let query = query.unwrap_or_default();
    let search = query.search.as_deref().unwrap_or_default();
    state
        .history
        .list(search, query.limit.unwrap_or(100))
        .map_err(AppError::from)
}

#[tauri::command]
pub fn history_delete(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.history.soft_delete(&id).map_err(AppError::from)
}

/// Assets the webview may display: copies (or hard-links) the original into
/// the app cache because the asset protocol is scoped to `$CACHE/**` and the
/// persistent thumbnail tree under `$APPDATA/thumbs/**`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewAsset {
    pub path: String,
    pub width: u32,
    pub height: u32,
}

#[tauri::command]
pub fn preview_asset(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<PreviewAsset, AppError> {
    let row = state.history.get(&id).map_err(AppError::from)?;
    let source = std::path::PathBuf::from(&row.file_path);
    if !source.is_file() {
        return Err(AppError::new(
            "NOT_FOUND",
            "This capture's file is missing.",
            Some("It may have been moved or deleted outside ScreenX."),
        ));
    }
    let directory = app
        .path()
        .app_cache_dir()
        .map_err(AppError::from)?
        .join("preview");
    std::fs::create_dir_all(&directory)
        .map_err(|error| AppError::other(format!("cannot create the preview cache: {error}")))?;
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("png");
    let staged = directory.join(format!("{id}.{extension}"));
    if !staged.exists() && std::fs::hard_link(&source, &staged).is_err() {
        std::fs::copy(&source, &staged)
            .map_err(|error| AppError::other(format!("cannot stage the preview: {error}")))?;
    }
    Ok(PreviewAsset {
        path: staged.display().to_string(),
        width: row.width,
        height: row.height,
    })
}

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings {
    state.settings.get()
}

#[tauri::command]
pub fn settings_set(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, AppError> {
    let previous = state.settings.get();
    let updated = state.settings.set(settings).map_err(AppError::from)?;
    if previous.capture_hotkey != updated.capture_hotkey
        || previous.record_hotkey != updated.record_hotkey
    {
        crate::setup_hotkeys(&app).map_err(AppError::from)?;
    }
    Ok(updated)
}

#[tauri::command]
pub fn launch_at_login_get(app: AppHandle) -> Result<bool, AppError> {
    app.autolaunch().is_enabled().map_err(|error| {
        AppError::new(
            "AUTOSTART_FAILED",
            format!("Could not read the launch-at-login setting: {error}"),
            Some("Open System Settings → General → Login Items to check it manually."),
        )
    })
}

#[tauri::command]
pub fn launch_at_login_set(app: AppHandle, enabled: bool) -> Result<bool, AppError> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| {
        AppError::new(
            "AUTOSTART_FAILED",
            format!(
                "Could not {} ScreenX at login: {error}",
                if enabled { "enable" } else { "disable" }
            ),
            Some("Open System Settings → General → Login Items to change it manually."),
        )
    })?;
    manager.is_enabled().map_err(|error| {
        AppError::new(
            "AUTOSTART_FAILED",
            format!("Could not confirm the launch-at-login change: {error}"),
            None,
        )
    })
}
