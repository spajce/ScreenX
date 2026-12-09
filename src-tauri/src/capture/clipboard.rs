use std::sync::mpsc;
use std::time::Duration;

use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

use screenx_capture::RasterImage;

const TIMEOUT: Duration = Duration::from_secs(2);

/// Clipboard reads on macOS must touch NSPasteboard from the app's main thread;
/// commands run on workers, so hop over and wait for the result.
pub fn copy_image(app: &AppHandle, image: RasterImage) -> Result<(), String> {
    let (sender, receiver) = mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let tauri_image = tauri::image::Image::new_owned(image.rgba, image.width, image.height);
        let result = handle
            .clipboard()
            .write_image(&tauri_image)
            .map_err(|error| error.to_string());
        let _ = sender.send(result);
    })
    .map_err(|error| error.to_string())?;

    receiver
        .recv_timeout(TIMEOUT)
        .map_err(|_| "clipboard write timed out".to_string())?
}

pub fn copy_text(app: &AppHandle, text: String) -> Result<(), String> {
    let (sender, receiver) = mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = handle
            .clipboard()
            .write_text(text)
            .map_err(|error| error.to_string());
        let _ = sender.send(result);
    })
    .map_err(|error| error.to_string())?;

    receiver
        .recv_timeout(TIMEOUT)
        .map_err(|_| "clipboard write timed out".to_string())?
}
