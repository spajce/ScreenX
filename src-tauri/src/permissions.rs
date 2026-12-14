use screenx_core::ScreenxError;
use serde::Serialize;

use crate::error::AppError;

/// Returns an error unless macOS has granted Screen Recording to this app.
/// Asking here keeps every capture entry point (hotkey, tray, overlay, window
/// picker) on the same path: the OS prompt appears, then the UI gets an
/// actionable permission error instead of a generic capture failure.
pub fn ensure_screen_recording() -> Result<(), ScreenxError> {
    #[cfg(target_os = "macos")]
    if !unsafe { CGPreflightScreenCaptureAccess() } && !unsafe { CGRequestScreenCaptureAccess() } {
        return Err(ScreenxError::PermissionDenied);
    }
    Ok(())
}

/// The part of the system permission state the UI can act on. `off` covers
/// both "never asked" and "denied" because macOS does not distinguish them
/// without prompting again.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionStatus {
    pub screen_recording: &'static str,
    pub platform: &'static str,
}

fn status(screen_recording: &'static str) -> PermissionStatus {
    PermissionStatus {
        screen_recording,
        platform: std::env::consts::OS,
    }
}

#[tauri::command]
pub fn permission_status() -> PermissionStatus {
    status(screen_recording_state())
}

#[tauri::command]
pub async fn request_screen_recording() -> Result<PermissionStatus, AppError> {
    tauri::async_runtime::spawn_blocking(|| status(request_screen_recording_access()))
        .await
        .map_err(|error| {
            AppError::new(
                "PERMISSION_FAILED",
                format!("Could not ask macOS for screen recording access: {error}"),
                None,
            )
        })
}

#[tauri::command]
pub fn open_screen_recording_settings() -> Result<(), AppError> {
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
            .status()
            .map_err(|error| {
                AppError::new(
                    "PERMISSION_SETTINGS",
                    format!("Could not open System Settings: {error}"),
                    Some("Open System Settings → Privacy & Security → Screen Recording manually."),
                )
            })?;
        if !status.success() {
            return Err(AppError::new(
                "PERMISSION_SETTINGS",
                "System Settings did not open.",
                Some("Open System Settings → Privacy & Security → Screen Recording manually."),
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn screen_recording_state() -> &'static str {
    if unsafe { CGPreflightScreenCaptureAccess() } {
        "granted"
    } else {
        "off"
    }
}

#[cfg(not(target_os = "macos"))]
fn screen_recording_state() -> &'static str {
    "notRequired"
}

#[cfg(target_os = "macos")]
fn request_screen_recording_access() -> &'static str {
    if unsafe { CGRequestScreenCaptureAccess() } {
        "granted"
    } else {
        "off"
    }
}

#[cfg(not(target_os = "macos"))]
fn request_screen_recording_access() -> &'static str {
    "notRequired"
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}
