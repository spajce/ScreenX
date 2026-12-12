use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use screenx_core::ScreenxError;
use screenx_store::HistoryStore;

use crate::capture::CaptureRuntime;
use crate::settings::SettingsStore;

/// App-data locations resolved once at startup. Everything the app writes lives
/// under one directory unless the user picks another save location.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub captures_dir: PathBuf,
    pub thumbs_dir: PathBuf,
    pub drafts_dir: PathBuf,
    pub models_dir: PathBuf,
    pub db_path: PathBuf,
}

pub struct AppState {
    pub paths: AppPaths,
    pub settings: SettingsStore,
    pub history: HistoryStore,
    pub capture: CaptureRuntime,
    pub ocr: std::sync::Mutex<Option<screenx_vision::OcrRuntime>>,
    pub recording: crate::record::RecordingRuntime,
}

impl AppState {
    pub fn initialize(app: &AppHandle) -> Result<Self, Box<dyn std::error::Error>> {
        let data_dir = app.path().app_data_dir().map_err(tauri_error)?;
        let config_dir = app.path().app_config_dir().map_err(tauri_error)?;

        let paths = AppPaths {
            captures_dir: data_dir.join("captures"),
            thumbs_dir: data_dir.join("thumbs"),
            drafts_dir: data_dir.join("drafts"),
            models_dir: data_dir.join("models"),
            db_path: data_dir.join("screenx.db"),
            data_dir,
        };

        for directory in [
            &paths.data_dir,
            &paths.captures_dir,
            &paths.thumbs_dir,
            &paths.drafts_dir,
            &paths.models_dir,
        ] {
            std::fs::create_dir_all(directory).map_err(|error| {
                Box::new(ScreenxError::Storage(format!(
                    "create {}: {error}",
                    directory.display()
                ))) as Box<dyn std::error::Error>
            })?;
        }

        let settings = SettingsStore::load(config_dir.join("settings.json"))?;
        let history = HistoryStore::open(&paths.db_path)?;

        tracing::info!(
            data = %paths.data_dir.display(),
            db = %paths.db_path.display(),
            "state ready"
        );

        Ok(Self {
            paths,
            settings,
            history,
            capture: CaptureRuntime::default(),
            ocr: std::sync::Mutex::new(None),
            recording: crate::record::RecordingRuntime::default(),
        })
    }
}

fn tauri_error(error: tauri::Error) -> Box<dyn std::error::Error> {
    Box::new(error)
}
