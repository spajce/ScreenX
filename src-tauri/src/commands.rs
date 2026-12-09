use serde::{Deserialize, Serialize};
use tauri::State;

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

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings {
    state.settings.get()
}

#[tauri::command]
pub fn settings_set(state: State<'_, AppState>, settings: Settings) -> Result<Settings, AppError> {
    state.settings.set(settings).map_err(AppError::from)
}
