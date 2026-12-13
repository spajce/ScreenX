use std::path::{Path, PathBuf};
use std::sync::Mutex;

use screenx_core::ScreenxError;
use serde::{Deserialize, Serialize};

/// Mirrors the documented settings schema in PLAN.md §5.12. Unknown fields are
/// rejected by `deny_unknown_fields` so a stale UI cannot silently drop data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Settings {
    pub theme: String,
    pub onboarded: bool,
    pub minimize_to_tray: bool,
    pub launch_at_login: bool,
    pub capture_hotkey: String,
    pub record_hotkey: String,
    pub quick_bar_hotkey: String,
    pub quick_bar_hotkey_enabled: bool,
    pub clipboard_after_capture: bool,
    pub auto_open_editor: bool,
    pub play_sound: bool,
    pub save_directory: String,
    pub retention_days: String,
    pub save_format: String,
    pub ocr_provider: String,
    pub max_ocr_pages: u32,
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            onboarded: false,
            minimize_to_tray: true,
            launch_at_login: false,
            capture_hotkey: "Control+Alt+Command+3".into(),
            record_hotkey: "Control+Alt+Command+4".into(),
            quick_bar_hotkey: "Control+Alt+Command+5".into(),
            quick_bar_hotkey_enabled: true,
            clipboard_after_capture: true,
            auto_open_editor: false,
            play_sound: false,
            save_directory: String::new(),
            retention_days: "forever".into(),
            save_format: "png".into(),
            ocr_provider: "tesseract".into(),
            max_ocr_pages: 50,
            language: "en".into(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        const THEMES: [&str; 3] = ["dark", "light", "system"];
        const RETENTION: [&str; 4] = ["forever", "7", "30", "90"];
        const FORMATS: [&str; 3] = ["png", "jpg", "webp"];
        const PROVIDERS: [&str; 2] = ["tesseract", "ocrs"];

        if !THEMES.contains(&self.theme.as_str()) {
            return Err("theme must be dark, light, or system".into());
        }
        if !RETENTION.contains(&self.retention_days.as_str()) {
            return Err("retention must be forever, 7, 30, or 90 days".into());
        }
        if !FORMATS.contains(&self.save_format.as_str()) {
            return Err("save format must be png, jpg, or webp".into());
        }
        if !PROVIDERS.contains(&self.ocr_provider.as_str()) {
            return Err("OCR provider must be tesseract or ocrs".into());
        }
        if self.max_ocr_pages == 0 || self.max_ocr_pages > 500 {
            return Err("OCR page limit must be between 1 and 500".into());
        }
        for (label, hotkey) in [
            ("capture", &self.capture_hotkey),
            ("record", &self.record_hotkey),
            ("quick bar", &self.quick_bar_hotkey),
        ] {
            if hotkey.trim().is_empty() {
                return Err(format!("{label} shortcut cannot be empty"));
            }
        }
        Ok(())
    }
}

pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<Settings>,
}

impl std::fmt::Debug for SettingsStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsStore")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl SettingsStore {
    /// Loads from disk, falling back to defaults when the file is missing. A
    /// corrupt file is renamed aside instead of being silently overwritten.
    pub fn load(path: PathBuf) -> Result<Self, ScreenxError> {
        let settings = if path.exists() {
            match std::fs::read_to_string(&path) {
                Ok(raw) => match serde_json::from_str::<Settings>(&raw) {
                    Ok(mut settings) if settings.validate().is_ok() => {
                        // Files written before onboarding existed belong to
                        // people who already know the app; do not interrupt
                        // them with a first-run flow after an upgrade.
                        let has_onboarded = serde_json::from_str::<serde_json::Value>(&raw)
                            .ok()
                            .and_then(|value| value.get("onboarded").cloned())
                            .is_some();
                        if !has_onboarded {
                            settings.onboarded = true;
                        }
                        settings
                    }
                    Ok(invalid) => {
                        tracing::warn!(
                            path = %path.display(),
                            error = ?invalid.validate(),
                            "settings file invalid; using defaults"
                        );
                        Settings::default()
                    }
                    Err(error) => {
                        tracing::warn!(path = %path.display(), %error, "settings file unreadable; using defaults");
                        let backup = path.with_extension("json.invalid");
                        let _ = std::fs::rename(&path, backup);
                        Settings::default()
                    }
                },
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "settings read failed; using defaults");
                    Settings::default()
                }
            }
        } else {
            Settings::default()
        };

        Ok(Self {
            path,
            current: Mutex::new(settings),
        })
    }

    pub fn get(&self) -> Settings {
        self.current
            .lock()
            .map(|settings| settings.clone())
            .unwrap_or_default()
    }

    pub fn set(&self, settings: Settings) -> Result<Settings, ScreenxError> {
        settings.validate().map_err(ScreenxError::InvalidInput)?;
        self.write(&settings)?;
        let mut current = self
            .current
            .lock()
            .map_err(|_| ScreenxError::Storage("settings lock is poisoned".into()))?;
        *current = settings.clone();
        Ok(settings)
    }

    fn write(&self, settings: &Settings) -> Result<(), ScreenxError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(storage_error)?;
        }
        let json = serde_json::to_vec_pretty(settings)
            .map_err(|error| ScreenxError::Storage(error.to_string()))?;
        let temporary = temporary_path(&self.path);
        std::fs::write(&temporary, json).map_err(storage_error)?;
        std::fs::rename(&temporary, &self.path).map_err(storage_error)
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut temporary = path.to_path_buf();
    let extension = path
        .extension()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    temporary.set_extension(format!("{extension}.tmp"));
    temporary
}

fn storage_error(error: std::io::Error) -> ScreenxError {
    ScreenxError::Storage(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "screenx-settings-{}-{name}.json",
            std::process::id()
        ))
    }

    #[test]
    fn defaults_are_valid() {
        Settings::default().validate().expect("defaults valid");
    }

    #[test]
    fn defaults_include_onboarding() {
        assert!(!Settings::default().onboarded);
    }

    #[test]
    fn older_settings_files_skip_onboarding_after_upgrade() {
        let legacy = serde_json::json!({
            "theme": "light",
            "captureHotkey": "Control+Alt+Command+3"
        });
        let parsed: Settings = serde_json::from_value(legacy).expect("legacy settings parse");
        assert!(!parsed.onboarded);
        assert_eq!(parsed.theme, "light");

        let path = temp_path("legacy-onboarding");
        std::fs::write(
            &path,
            serde_json::json!({
                "theme": "light",
                "captureHotkey": "Control+Alt+Command+3"
            })
            .to_string(),
        )
        .expect("write legacy settings");
        let store = SettingsStore::load(path.clone()).expect("load legacy settings");
        assert!(store.get().onboarded);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_bad_values() {
        let bad_theme = Settings {
            theme: "neon".into(),
            ..Default::default()
        };
        assert!(bad_theme.validate().is_err());

        let bad_retention = Settings {
            retention_days: "365".into(),
            ..Default::default()
        };
        assert!(bad_retention.validate().is_err());

        let bad_pages = Settings {
            max_ocr_pages: 0,
            ..Default::default()
        };
        assert!(bad_pages.validate().is_err());

        let empty_hotkey = Settings {
            capture_hotkey: "  ".into(),
            ..Default::default()
        };
        assert!(empty_hotkey.validate().is_err());
    }

    #[test]
    fn round_trips_through_disk() {
        let path = temp_path("roundtrip");
        let _ = std::fs::remove_file(&path);

        let store = SettingsStore::load(path.clone()).expect("load");
        assert_eq!(store.get(), Settings::default());

        let mut updated = store.get();
        updated.theme = "light".into();
        updated.clipboard_after_capture = false;
        store.set(updated.clone()).expect("set");

        let reloaded = SettingsStore::load(path.clone()).expect("reload");
        assert_eq!(reloaded.get(), updated);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rejects_invalid_on_set() {
        let path = temp_path("invalid");
        let _ = std::fs::remove_file(&path);
        let store = SettingsStore::load(path.clone()).expect("load");
        let settings = Settings {
            save_format: "bmp".into(),
            ..store.get()
        };
        assert_eq!(store.set(settings).unwrap_err().code(), "INVALID_INPUT");
        assert_eq!(store.get().save_format, "png");
        let _ = std::fs::remove_file(&path);
    }
}
