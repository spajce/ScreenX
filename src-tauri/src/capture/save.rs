use std::path::{Path, PathBuf};

use image::RgbaImage;

use tauri::{AppHandle, Manager};

use screenx_capture::RasterImage;
use screenx_core::{Result, ScreenxError};

use crate::settings::Settings;

pub struct SavedFile {
    pub path: PathBuf,
    pub bytes: u64,
}

/// Writes the committed image next to the user's other pictures. The default
/// folder is created on first use; a configured folder wins if it exists.
pub fn save_png(app: &AppHandle, settings: &Settings, image: &RasterImage) -> Result<SavedFile> {
    let directory = destination(app, settings)?;
    std::fs::create_dir_all(&directory).map_err(|error| {
        ScreenxError::Storage(format!("create {}: {error}", directory.display()))
    })?;

    let path = unique_path(&directory);
    image.write_png(&path)?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

    tracing::info!(path = %path.display(), bytes, "capture saved");
    Ok(SavedFile { path, bytes })
}

pub(crate) fn destination(app: &AppHandle, settings: &Settings) -> Result<PathBuf> {
    let configured = settings.save_directory.trim();
    if !configured.is_empty() {
        return Ok(PathBuf::from(configured));
    }

    let pictures = app
        .path()
        .picture_dir()
        .or_else(|_| app.path().app_data_dir())
        .map_err(|error| ScreenxError::Storage(format!("resolve pictures folder: {error}")))?;
    Ok(pictures.join("ScreenX"))
}

/// Writes already-encoded bytes (for example an effects-applied PNG) to the
/// destination folder, keeping the same naming scheme as captures.
pub fn save_bytes(
    app: &AppHandle,
    settings: &Settings,
    bytes: &[u8],
    extension: &str,
) -> Result<SavedFile> {
    let directory = destination(app, settings)?;
    std::fs::create_dir_all(&directory).map_err(|error| {
        ScreenxError::Storage(format!("create {}: {error}", directory.display()))
    })?;

    let path = unique_path_with(&directory, extension);
    std::fs::write(&path, bytes)
        .map_err(|error| ScreenxError::Storage(format!("write {}: {error}", path.display())))?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

    tracing::info!(path = %path.display(), bytes, "capture saved");
    Ok(SavedFile { path, bytes })
}

/// `ScreenX 2025-11-04 09.31.12.png`, with a numeric suffix on collision.
fn unique_path(directory: &Path) -> PathBuf {
    unique_path_with(directory, "png")
}

pub(crate) fn unique_path_with(directory: &Path, extension: &str) -> PathBuf {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    unique_path_for(directory, &format!("ScreenX {stamp}"), extension)
}

/// The collision walker on its own, so a test can pin the base name instead of
/// racing the clock across a second boundary.
fn unique_path_for(directory: &Path, base: &str, extension: &str) -> PathBuf {
    let mut path = directory.join(format!("{base}.{extension}"));
    let mut counter = 2;
    while path.exists() {
        path = directory.join(format!("{base} {counter}.{extension}"));
        counter += 1;
    }
    path
}

/// Write a max-edge thumbnail next to the history rows and return its path.
pub fn save_thumb(dir: &Path, image: &RgbaImage, max_edge: u32) -> Option<String> {
    std::fs::create_dir_all(dir).ok()?;
    let id = screenx_store::CaptureId::new();
    let path = dir.join(format!("{}.png", id.as_str()));
    let thumb = screenx_capture::thumbnail(image, max_edge);
    thumb.save(&path).ok()?;
    Some(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::unique_path_for;

    #[test]
    fn collision_adds_a_suffix() {
        let dir = std::env::temp_dir().join(format!("screenx-save-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let base = "ScreenX 2026-01-02 03.04.05";
        let first = unique_path_for(&dir, base, "png");
        std::fs::write(&first, b"x").expect("seed");
        let second = unique_path_for(&dir, base, "png");
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with(" 2.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
