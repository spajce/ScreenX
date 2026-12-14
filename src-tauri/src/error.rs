use screenx_core::ScreenxError;
use serde::Serialize;

/// Error shape crossing the IPC boundary. The UI shows `message` and, when
/// present, `hint` as the fix. Codes are stable and tested.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
}

impl AppError {
    pub fn other(message: impl Into<String>) -> Self {
        Self::new("UNKNOWN", message, None)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("NOT_FOUND", message, None)
    }

    pub fn new(code: impl Into<String>, message: impl Into<String>, hint: Option<&str>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            hint: hint.map(str::to_string),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl From<tauri::Error> for AppError {
    fn from(error: tauri::Error) -> Self {
        Self::new("WINDOW", error.to_string(), None)
    }
}

impl From<ScreenxError> for AppError {
    fn from(error: ScreenxError) -> Self {
        let hint = match &error {
            ScreenxError::PermissionDenied => Some(
                "Switch ScreenX on in System Settings → Privacy & Security → Screen Recording, then try again (macOS may ask you to restart ScreenX).",
            ),
            ScreenxError::Capture(_) => {
                Some("Make sure the display is connected and no other capture is in progress.")
            }
            ScreenxError::Storage(_) => {
                Some("Check that there is free disk space and that the data folder is writable.")
            }
            _ => None,
        };

        Self {
            code: error.code().to_string(),
            message: error.to_string(),
            hint: hint.map(str::to_string),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_camel_case() {
        let error = AppError::from(ScreenxError::MonitorNotFound(4));
        let json = serde_json::to_value(&error).expect("serialize");
        assert_eq!(json["code"], "MONITOR_NOT_FOUND");
        assert!(json["hint"].is_null());
    }

    #[test]
    fn permission_errors_carry_a_fix() {
        let error = AppError::from(ScreenxError::PermissionDenied);
        assert!(error.hint.expect("hint").contains("Screen Recording"));
    }
}
