mod capture;
mod commands;
mod editor;
mod error;
mod settings;
mod state;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tracing_subscriber::EnvFilter;

use crate::capture::OverlayMode;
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
    let open = MenuItem::with_id(app, "open", "Open ScreenX", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit ScreenX", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&capture, &open, &quit])?;

    let mut builder = TrayIconBuilder::with_id("screenx")
        .menu(&menu)
        .tooltip("ScreenX");

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder
        .on_menu_event(|app, event| match event.id().as_ref() {
            "capture" => capture::begin(app.clone(), OverlayMode::Region),
            "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    Ok(())
}

/// Registers the capture shortcut from settings. A registration failure is
/// reported to the UI instead of crashing or silently doing nothing.
fn setup_hotkeys(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<AppState>().settings.get();
    let accelerator = settings.capture_hotkey.clone();
    let handle = app.clone();

    let registered =
        app.global_shortcut()
            .on_shortcut(accelerator.as_str(), move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    capture::begin(handle.clone(), OverlayMode::Region);
                }
            });

    match registered {
        Ok(()) => tracing::info!(hotkey = %accelerator, "capture hotkey registered"),
        Err(error) => {
            tracing::warn!(%error, hotkey = %accelerator, "capture hotkey registration failed");
            app.state::<AppState>().capture.set_hotkey_error(format!(
                "{accelerator} is already used by another app. Pick a different shortcut in Settings."
            ));
        }
    }
    Ok(())
}

/// Dev-only hook: opens the overlay shortly after launch so the capture path
/// can be exercised without a human pressing the shortcut.
#[cfg(any(debug_assertions, feature = "dev-hooks"))]
fn maybe_start_capture(app: &AppHandle) {
    if std::env::var_os("SCREENX_CAPTURE_ON_START").is_none() {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        capture::begin(handle, OverlayMode::Region);
    });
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
                    if let Ok(rows) = state.history.list("", 10)
                        && let Some(row) = rows.iter().find(|row| {
                            std::path::Path::new(&row.file_path).is_file()
                                && !row.file_path.contains("-annotated")
                        })
                    {
                        if std::env::var_os("SCREENX_EDITOR_DEMO").is_some() {
                            let _ = std::fs::write(
                                state.paths.drafts_dir.join(format!("{}.json", row.id)),
                                demo_document(&row.file_path),
                            );
                        }
                        let _ = editor::open_window(app.handle(), &row.id);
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
            commands::settings_get,
            commands::settings_set,
            capture::begin_capture,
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
            editor::editor_export,
        ])
        .build(context)
        .expect("failed to build ScreenX")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                show_main(app);
            }
        });
}

#[cfg(any(debug_assertions, feature = "dev-hooks"))]
fn demo_document(source: &str) -> String {
    let (width, height) = image::image_dimensions(source).unwrap_or((1470, 956));
    let w = width as f64;
    let h = height as f64;
    let round = |value: f64| value.round() as i64;
    serde_json::json!({
        "version": 1,
        "baseRevision": "demo",
        "width": width,
        "height": height,
        "effects": [
            { "effect": "blur", "box": { "x": round(w * 0.3), "y": round(h * 0.47), "width": round(w * 0.26), "height": round(h * 0.06) }, "radius": 14 },
            { "effect": "pixelate", "box": { "x": round(w * 0.33), "y": round(h * 0.28), "width": round(w * 0.28), "height": round(h * 0.05) }, "block": 12 }
        ],
        "nodes": [
            { "id": "demo_rect", "kind": "rect", "box": { "x": round(w * 0.08), "y": round(h * 0.15), "width": round(w * 0.35), "height": round(h * 0.2) }, "rotation": 0, "opacity": 1, "layer": 1,
              "style": { "stroke": "#ff453a", "fill": null, "strokeWidth": 4, "fontSize": 28 } },
            { "id": "demo_arrow", "kind": "arrow", "box": { "x": round(w * 0.08), "y": round(h * 0.55), "width": round(w * 0.3), "height": round(h * 0.12) }, "rotation": 0, "opacity": 1, "layer": 1,
              "points": [0, 0, round(w * 0.3), round(h * 0.12)], "style": { "stroke": "#ffd60a", "fill": null, "strokeWidth": 4, "fontSize": 28 } },
            { "id": "demo_text", "kind": "text", "box": { "x": round(w * 0.1), "y": round(h * 0.72), "width": round(w * 0.5), "height": 40 }, "rotation": 0, "opacity": 1, "layer": 1,
              "text": "Annotated in ScreenX", "style": { "stroke": "#64d2ff", "fill": null, "strokeWidth": 3, "fontSize": 30 } },
            { "id": "demo_step", "kind": "step", "box": { "x": round(w * 0.42), "y": round(h * 0.3), "width": 44, "height": 44 }, "rotation": 0, "opacity": 1, "layer": 2,
              "number": 1, "style": { "stroke": "#30d158", "fill": null, "strokeWidth": 3, "fontSize": 28 } }
        ]
    })
    .to_string()
}
