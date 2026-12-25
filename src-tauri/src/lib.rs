mod camera;
mod capture;
mod commands;
mod editor;
mod error;
mod mp4;
mod permissions;
mod pin;
mod record;
mod recorder_audio;
mod settings;
mod state;
mod tools;
mod trim;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracing_subscriber::EnvFilter;

use crate::capture::{HotkeyConflict, OverlayMode};
use crate::state::AppState;

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("screenx=debug,tauri=info,warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .try_init();
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let capture = MenuItem::with_id(app, "capture", "Capture region…", true, None::<&str>)?;
    let record = MenuItem::with_id(app, "record", "Record region…", true, None::<&str>)?;
    let record_monitor =
        MenuItem::with_id(app, "record-monitor", "Record monitor…", true, None::<&str>)?;
    let record_window =
        MenuItem::with_id(app, "record-window", "Record window…", true, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open ScreenX", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit ScreenX", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &capture,
            &record,
            &record_monitor,
            &record_window,
            &open,
            &quit,
        ],
    )?;

    let builder = TrayIconBuilder::with_id("screenx")
        .menu(&menu)
        .tooltip("ScreenX");

    // A template icon is an alpha mask: macOS supplies the white or dark tint
    // for the current menu bar and wallpaper. Rasterize the source SVG at 44 px
    // so the 22 pt menu-bar cap stays sharp on Retina displays.
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(tauri::include_image!("icons/tray-icon-macos.png"));

    #[cfg(not(target_os = "macos"))]
    let builder = match app.default_window_icon() {
        Some(icon) => builder.icon(icon.clone()),
        None => builder,
    };

    builder
        .on_menu_event(|app, event| match event.id().as_ref() {
            "capture" => capture::begin(app.clone(), OverlayMode::Region),
            "record" => capture::begin(app.clone(), OverlayMode::Record),
            "record-monitor" => {
                let handle = app.clone();
                let report = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = record::record_monitor(handle, None).await {
                        tracing::warn!(%error, "record monitor failed");
                        capture::report_app_error(&report, error);
                    }
                });
            }
            "record-window" => {
                if let Err(error) = record::open_window_picker(app) {
                    tracing::warn!(%error, "window picker failed");
                    capture::report_app_error(app, error);
                }
            }
            "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    Ok(())
}

/// Registers the capture shortcut from settings. A registration failure is
/// reported to the UI instead of crashing or silently doing nothing.
pub(crate) fn setup_hotkeys(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<AppState>().settings.get();
    let handle = app.clone();
    let bindings = [
        (
            "capture",
            settings.capture_hotkey.clone(),
            OverlayMode::Region,
        ),
        (
            "record",
            settings.record_hotkey.clone(),
            OverlayMode::Record,
        ),
    ];
    let mut conflicts = Vec::new();

    if let Err(error) = app.global_shortcut().unregister_all() {
        tracing::warn!(%error, "could not unregister old shortcuts");
    }

    for (action, accelerator, mode) in bindings {
        let handle = handle.clone();
        let registered = app.global_shortcut().on_shortcut(
            accelerator.as_str(),
            move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    capture::begin(handle.clone(), mode);
                }
            },
        );

        match registered {
            Ok(()) => {
                tracing::info!(hotkey = %accelerator, mode = mode.as_str(), "hotkey registered")
            }
            Err(error) => {
                tracing::warn!(%error, hotkey = %accelerator, "hotkey registration failed");
                conflicts.push(HotkeyConflict {
                    action: action.into(),
                    accelerator,
                });
            }
        }
    }
    app.state::<AppState>().capture.set_hotkey_errors(conflicts);
    Ok(())
}

/// Dev-only hook: opens the overlay shortly after launch so the capture path
/// can be exercised without a human pressing the shortcut.
#[cfg(any(debug_assertions, feature = "dev-hooks"))]
fn maybe_start_capture(app: &AppHandle) {
    if std::env::var_os("SCREENX_RECORD_ON_START").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            capture::begin(handle, OverlayMode::Record);
        });
    }
    if std::env::var_os("SCREENX_TRIM_ON_START").is_some()
        || std::env::var_os("SCREENX_TRIM_AUTO").is_some()
    {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let state = handle.state::<AppState>();
            let Some(row) = state.history.list("", 200).ok().and_then(|rows| {
                rows.into_iter()
                    .find(|row| row.kind == screenx_store::CaptureKind::Video)
            }) else {
                tracing::warn!("trim hook: no video row");
                return;
            };
            if std::env::var_os("SCREENX_TRIM_ON_START").is_some()
                && let Err(error) = tauri::async_runtime::block_on(crate::trim::trim_open(
                    handle.clone(),
                    handle.state(),
                    row.id.clone(),
                ))
            {
                tracing::warn!(%error, "trim hook: could not open trim window");
            }
            if std::env::var_os("SCREENX_TRIM_AUTO").is_some() {
                let request = crate::trim::TrimRequest {
                    id: row.id.clone(),
                    start_ms: 500,
                    end_ms: 3000,
                };
                match crate::trim::trim(&handle, &request) {
                    Ok((path, bytes, duration)) => {
                        tracing::info!(path = %path.display(), bytes, duration, "trim hook finished")
                    }
                    Err(error) => tracing::warn!(%error, "trim hook failed"),
                }
            }
        });
    }
    if std::env::var_os("SCREENX_RECORD_MONITOR").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            match tauri::async_runtime::block_on(record::record_monitor(handle.clone(), None)) {
                Ok(status) => tracing::info!(
                    width = status.width,
                    height = status.height,
                    "monitor recording started"
                ),
                Err(error) => {
                    tracing::warn!(%error, "monitor recording failed");
                    return;
                }
            }
            let secs = std::env::var("SCREENX_RECORD_SECS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(3);
            std::thread::sleep(std::time::Duration::from_secs(secs.max(1)));
            match tauri::async_runtime::block_on(record::recording_stop(handle.clone())) {
                Ok(result) => tracing::info!(path = %result.path, "monitor recording stopped"),
                Err(error) => tracing::warn!(%error, "monitor recording stop failed"),
            }
        });
    }
    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    if std::env::var_os("SCREENX_OCR_DEMO").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            tools::dev_ocr(&handle);
        });
    }

    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    if std::env::var_os("SCREENX_EXPORT_DEMO").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            tools::dev_export(&handle);
        });
    }

    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    if std::env::var_os("SCREENX_OPEN_TOOLS").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(900));
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.eval("window.location.hash = 'tools'");
            }
        });
    }

    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    if std::env::var_os("SCREENX_QR_DEMO").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            tools::dev_roundtrip(&handle);
        });
    }

    #[cfg(any(debug_assertions, feature = "dev-hooks"))]
    if let Some(value) = std::env::var_os("SCREENX_RECORD_WINDOW") {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let windows = match screenx_capture::list_windows(std::process::id()) {
                Ok(windows) => windows,
                Err(error) => {
                    tracing::warn!(%error, "window hook list failed");
                    return;
                }
            };
            let wanted = value.to_str().and_then(|id| id.parse::<u32>().ok());
            let candidate = windows
                .iter()
                .find(|window| wanted.is_some_and(|id| id == window.id))
                .or_else(|| {
                    windows
                        .iter()
                        .find(|window| window.app_name == "Terminal" && window.width >= 200)
                })
                .or_else(|| {
                    windows
                        .iter()
                        .find(|window| !window.title.is_empty() && window.width >= 200)
                });
            let Some(window) = candidate else {
                tracing::warn!("window hook found no target window");
                return;
            };
            let window_id = window.id;
            match tauri::async_runtime::block_on(record::record_window(handle.clone(), window_id)) {
                Ok(status) => tracing::info!(
                    window_id,
                    width = status.width,
                    height = status.height,
                    "window recording started"
                ),
                Err(error) => {
                    tracing::warn!(%error, window_id, "window recording failed");
                    return;
                }
            }
            let secs = std::env::var("SCREENX_RECORD_SECS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(3);
            std::thread::sleep(std::time::Duration::from_secs(secs.max(1)));
            match tauri::async_runtime::block_on(record::recording_stop(handle.clone())) {
                Ok(result) => tracing::info!(path = %result.path, "window recording stopped"),
                Err(error) => tracing::warn!(%error, "window recording stop failed"),
            }
        });
    }
    if std::env::var_os("SCREENX_WINDOW_PICKER").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            if let Err(error) = record::open_window_picker(&handle) {
                tracing::warn!(%error, "window picker hook failed");
            }
        });
    }
    if std::env::var_os("SCREENX_CAPTURE_ON_START").is_none() {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        capture::begin(handle, OverlayMode::Region);
    });
    // Regression hook: a second region capture in the same process must not
    // reopen with the previous rectangle pre-filled.
    if std::env::var_os("SCREENX_CAPTURE_TWICE").is_some() {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(13));
            capture::begin(handle, OverlayMode::Region);
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    let context = tauri::generate_context!();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let state = AppState::initialize(app.handle())?;
            app.manage(state);
            setup_tray(app.handle())?;
            setup_hotkeys(app.handle())?;
            #[cfg(any(debug_assertions, feature = "dev-hooks"))]
            {
                if std::env::var_os("SCREENX_HIDE_MAIN").is_some()
                    && let Some(window) = app.get_webview_window("main")
                {
                    let _ = window.hide();
                }
                maybe_start_capture(app.handle());
                if std::env::var_os("SCREENX_EDITOR_ON_START").is_some() {
                    let state = app.state::<AppState>();
                    if let Ok(rows) = state.history.list("", 20)
                        && let Some(row) = rows.iter().find(|row| {
                            row.kind == screenx_store::CaptureKind::Image
                                && std::path::Path::new(&row.file_path).is_file()
                                && !row.file_path.contains("-annotated")
                        })
                    {
                        if std::env::var_os("SCREENX_EDITOR_DEMO").is_some() {
                            let staged = std::env::var("SCREENX_EDITOR_IMAGE")
                                .ok()
                                .and_then(|source| stage_demo_image(app.handle(), &source));
                            let _ = std::fs::write(
                                state.paths.drafts_dir.join(format!("{}.json", row.id)),
                                demo_document(&row.file_path, staged.as_deref()),
                            );
                        }
                        let _ = editor::open_window(app.handle(), &row.id);
                    }
                }
                if std::env::var_os("SCREENX_WINDOWS_ON_START").is_some() {
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(1500));
                        let _ = record::open_window_picker(&handle);
                    });
                }
                if std::env::var_os("SCREENX_PIN_ON_START").is_some() {
                    let state = app.state::<AppState>();
                    if let Ok(rows) = state.history.list("", 10)
                        && let Some(row) = rows
                            .iter()
                            .find(|row| std::path::Path::new(&row.file_path).is_file())
                    {
                        match pin::open_pin(app.handle(), &row.id) {
                            Ok(pin) => tracing::info!(
                                capture = %row.id,
                                width = pin.logical_width,
                                height = pin.logical_height,
                                "pin opened"
                            ),
                            Err(error) => tracing::warn!("pin failed: {error}"),
                        }
                    }
                }
                if std::env::var_os("SCREENX_VIEWER_OCR").is_some() {
                    let state = app.state::<AppState>();
                    if let Ok(rows) = state.history.list("", 50)
                        && let Some(row) = rows
                            .iter()
                            .find(|row| {
                                row.kind == screenx_store::CaptureKind::Image
                                    && std::path::Path::new(&row.file_path).is_file()
                            })
                    {
                        let id = row.id.clone();
                        let handle = app.handle().clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(1000));
                            if let Some(window) = handle.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                                let _ = window.eval(format!("window.location.hash = 'preview={id}';"));
                                std::thread::sleep(std::time::Duration::from_millis(1200));
                                let click = "document.querySelector('button[aria-label=\"Read text\"]')?.click()";
                                let _ = window.eval(click);
                            }
                            tracing::info!(capture = %id, "viewer OCR dev hook opened");
                        });
                    }
                }
                if std::env::var_os("SCREENX_VIEWER_CUTOUT").is_some() {
                    let state = app.state::<AppState>();
                    if let Ok(rows) = state.history.list("", 50)
                        && let Some(row) = rows
                            .iter()
                            .find(|row| {
                                row.kind == screenx_store::CaptureKind::Image
                                    && std::path::Path::new(&row.file_path).is_file()
                            })
                    {
                        let id = row.id.clone();
                        let handle = app.handle().clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(1000));
                            if let Some(window) = handle.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                                let _ = window.eval(format!("window.location.hash = 'preview={id}';"));
                                std::thread::sleep(std::time::Duration::from_millis(1500));
                                let click = "document.querySelector('button[aria-label=\"Remove background\"]')?.click()";
                                let _ = window.eval(click);
                            }
                            tracing::info!(capture = %id, "viewer cutout dev hook opened");
                        });
                    }
                }
                if std::env::var_os("SCREENX_PREVIEW_ON_START").is_some() {
                    let state = app.state::<AppState>();
                    let images_only = std::env::var_os("SCREENX_PREVIEW_KIND")
                        .is_some_and(|value| value == "image");
                    let index: usize = std::env::var("SCREENX_PREVIEW_INDEX")
                        .ok()
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(0);
                    if let Ok(rows) = state.history.list("", 50)
                        && let Some(row) = rows
                            .iter()
                            .filter(|row| {
                                std::path::Path::new(&row.file_path).is_file()
                                    && (!images_only
                                        || row.kind == screenx_store::CaptureKind::Image)
                            })
                            .nth(index)
                    {
                        let id = row.id.clone();
                        let handle = app.handle().clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(1200));
                            if let Some(window) = handle.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                                let script = format!("window.location.hash = 'preview={id}';");
                                let _ = window.eval(&script);
                            }
                            tracing::info!(capture = %id, "preview dev hook opened");
                        });
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let minimize_to_tray = window
                    .app_handle()
                    .state::<AppState>()
                    .settings
                    .get()
                    .minimize_to_tray;
                if minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::monitors_list,
            commands::history_list,
            commands::history_delete,
            commands::preview_asset,
            tools::remove_background,
            commands::settings_get,
            commands::settings_set,
            commands::launch_at_login_get,
            commands::launch_at_login_set,
            permissions::permission_status,
            permissions::request_screen_recording,
            permissions::open_screen_recording_settings,
            capture::begin_capture,
            record::recording_status,
            record::record_monitor,
            record::record_window,
            record::windows_list,
            record::windows_picker_open,
            record::windows_picker_close,
            record::recording_pause,
            record::recording_stop,
            record::recording_cancel,
            capture::overlay_frame,
            capture::overlay_windows,
            capture::overlay_commit,
            capture::overlay_cancel,
            capture::overlay_copy_color,
            capture::overlay_color,
            capture::toast_payload,
            capture::capture_status,
            editor::editor_open,
            editor::editor_close,
            editor::editor_load,
            editor::editor_save_draft,
            editor::editor_discard_draft,
            editor::editor_import_image,
            editor::editor_export,
            pin::pin_payload,
            pin::pin_capture,
            pin::pin_close,
            pin::pin_zoom,
            pin::pin_copy,
            tools::export_copy,
        tools::ocr_scan,
            tools::qr_generate,
            tools::qr_scan,
            trim::trim_open,
            trim::trim_close,
            trim::recording_trim,
        ])
        .build(context)
        .expect("failed to build ScreenX")
        .run(|_app, _event| {
            // Clicking the dock icon is a macOS-only reopen event; Windows and Linux
            // reopen through the taskbar or launcher entry the OS already provides.
            #[cfg(target_os = "macos")]
            if matches!(_event, tauri::RunEvent::Reopen { .. }) {
                show_main(_app);
            }
        });
}

#[cfg(any(debug_assertions, feature = "dev-hooks"))]
fn stage_demo_image(app: &tauri::AppHandle, source: &str) -> Option<String> {
    let image = image::open(source).ok()?.to_rgba8();
    let directory = app
        .path()
        .app_cache_dir()
        .ok()?
        .join("editor")
        .join("imports");
    std::fs::create_dir_all(&directory).ok()?;
    let target = directory.join("demo-insert.png");
    image
        .save_with_format(&target, image::ImageFormat::Png)
        .ok()?;
    Some(target.to_string_lossy().into_owned())
}

#[cfg(any(debug_assertions, feature = "dev-hooks"))]
fn demo_document(source: &str, inserted_image: Option<&str>) -> String {
    let (width, height) = image::image_dimensions(source).unwrap_or((1470, 956));
    let w = width as f64;
    let h = height as f64;
    let round = |value: f64| value.round() as i64;
    let mut nodes = serde_json::json!([
        { "id": "demo_rect", "kind": "rect", "box": { "x": round(w * 0.08), "y": round(h * 0.15), "width": round(w * 0.35), "height": round(h * 0.2) }, "rotation": 0, "opacity": 1, "layer": 1,
          "style": { "stroke": "#ff453a", "fill": null, "strokeWidth": 4, "fontSize": 28 } },
        { "id": "demo_arrow", "kind": "arrow", "box": { "x": round(w * 0.08), "y": round(h * 0.55), "width": round(w * 0.3), "height": round(h * 0.12) }, "rotation": 0, "opacity": 1, "layer": 1,
          "points": [0, 0, round(w * 0.3), round(h * 0.12)], "style": { "stroke": "#ffd60a", "fill": null, "strokeWidth": 4, "fontSize": 28 } },
        { "id": "demo_text", "kind": "text", "box": { "x": round(w * 0.1), "y": round(h * 0.72), "width": round(w * 0.5), "height": 40 }, "rotation": 6, "opacity": 1, "layer": 1,
          "text": "Annotated in ScreenX", "style": { "stroke": "#64d2ff", "fill": null, "strokeWidth": 3, "fontSize": 30 } },
        { "id": "demo_step", "kind": "step", "box": { "x": round(w * 0.42), "y": round(h * 0.3), "width": 44, "height": 44 }, "rotation": 0, "opacity": 1, "layer": 2,
          "number": 1, "style": { "stroke": "#30d158", "fill": null, "strokeWidth": 3, "fontSize": 28 } }
    ]);
    if let Some(path) = inserted_image {
        nodes.as_array_mut().unwrap().push(serde_json::json!({
            "id": "demo_image", "kind": "image",
            "box": { "x": round(w * 0.62), "y": round(h * 0.62), "width": round(w * 0.18), "height": round(w * 0.18) },
            "rotation": 0, "opacity": 1, "layer": 2,
            "path": path,
            "style": { "stroke": "#ff453a", "fill": null, "strokeWidth": 3, "fontSize": 28 }
        }));
    }
    serde_json::json!({
        "version": 1,
        "baseRevision": "demo",
        "width": width,
        "height": height,
        "effects": [
            { "effect": "blur", "box": { "x": round(w * 0.3), "y": round(h * 0.47), "width": round(w * 0.26), "height": round(h * 0.06) }, "radius": 14 },
            { "effect": "pixelate", "box": { "x": round(w * 0.33), "y": round(h * 0.28), "width": round(w * 0.28), "height": round(h * 0.05) }, "block": 12 },
            { "effect": "magnifier", "box": { "x": round(w * 0.11), "y": round(h * 0.35), "width": round(w * 0.26), "height": round(h * 0.1) }, "zoom": 2.5 }
        ],
        "nodes": nodes
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn macos_tray_icon_is_an_alpha_only_template() {
        let icon = image::load_from_memory_with_format(
            include_bytes!("../icons/tray-icon-macos.png"),
            image::ImageFormat::Png,
        )
        .expect("tray icon PNG must decode")
        .to_rgba8();

        assert_eq!(icon.dimensions(), (44, 44));
        assert!(
            icon.pixels()
                .all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0),
            "template icons must use alpha only, never colour or a background"
        );

        // The 16 pt glyph sits inside a 22 pt canvas so menu-bar layout never
        // clips it. A transparent outer ring also guards against image scaling.
        for (x, y, pixel) in icon.enumerate_pixels() {
            if !(6..38).contains(&x) || !(6..38).contains(&y) {
                assert_eq!(pixel[3], 0, "glyph reaches the edge at ({x}, {y})");
            }
        }
        assert!((0..44).any(|x| icon.get_pixel(x, 6)[3] > 0));
        assert!((0..44).any(|x| icon.get_pixel(x, 37)[3] > 0));
    }

    #[test]
    fn macos_app_icon_is_full_bleed_and_uses_named_icon_rendering() {
        let plist = include_str!("../Info.plist");
        assert!(plist.contains("<key>CFBundleIconName</key>"));
        assert!(plist.contains("<string>icon</string>"));

        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.macos.conf.json")).unwrap();
        assert!(
            config["bundle"]["icon"]
                .as_array()
                .expect("macOS bundle icons must be configured")
                .iter()
                .any(|icon| icon.as_str() == Some("icons/macos/icon.icns"))
        );

        let icns = include_bytes!("../icons/macos/icon.icns");
        assert_eq!(&icns[..4], b"icns");
        assert_eq!(
            u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize,
            icns.len()
        );

        let mut offset = 8;
        let mut preview = None;
        while offset < icns.len() {
            let length =
                u32::from_be_bytes(icns[offset + 4..offset + 8].try_into().unwrap()) as usize;
            assert!(length >= 8 && offset + length <= icns.len());
            if &icns[offset..offset + 4] == b"ic09" {
                preview = Some(
                    image::load_from_memory(&icns[offset + 8..offset + length])
                        .expect("512 px representation must be a PNG")
                        .to_rgba8(),
                );
            }
            offset += length;
        }
        assert_eq!(offset, icns.len());

        let preview = preview.expect("macOS icon must include a 512 px representation");
        assert_eq!(preview.dimensions(), (512, 512));
        assert!(
            preview.pixels().all(|pixel| pixel[3] == 255),
            "Dock artwork must be fully opaque so macOS supplies the rounded tile without a backing plate"
        );
    }
}
