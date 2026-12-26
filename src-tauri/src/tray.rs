use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use screenx_store::{CaptureKind, CaptureSummary};
use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{
    CheckMenuItem, IconMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu,
};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::capture::OverlayMode;
use crate::error::AppError;
use crate::state::AppState;
use crate::{capture, record};

const RECENT_LIMIT: usize = 5;
const RECENT_THUMBNAIL_PX: u32 = 36;

/// A destination in the main window selected from the tray. The UI listens for
/// `tray://navigate`; keeping this small payload serializable makes the tray
/// independent of the webview's route structure.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct TrayTarget {
    page: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool: Option<&'static str>,
}

impl TrayTarget {
    fn history(preview_id: Option<String>) -> Self {
        Self {
            page: "history",
            preview_id,
            tool: None,
        }
    }

    fn tools(tool: &'static str) -> Self {
        Self {
            page: "tools",
            preview_id: None,
            tool: Some(tool),
        }
    }

    fn settings() -> Self {
        Self {
            page: "settings",
            preview_id: None,
            tool: None,
        }
    }
}

pub(crate) fn setup(app: &AppHandle) -> tauri::Result<()> {
    // Must run before the first menu is built so the observer sees every item.
    #[cfg(target_os = "macos")]
    install_macos_icon_visibility();

    let menu = build_menu(app)?;
    let builder = TrayIconBuilder::with_id("screenx")
        .menu(&menu)
        .tooltip("ScreenX")
        // The menu is rebuilt before every open so recents, the launch-at-login
        // check, and shortcut labels reflect the current state.
        .show_menu_on_left_click(false)
        .show_menu_on_right_click(false);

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
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if !is_menu_click(&event) {
                return;
            }
            let tray = tray.clone();
            tauri::async_runtime::spawn_blocking(move || {
                match build_menu(tray.app_handle()) {
                    Ok(menu) => {
                        if let Err(error) = tray.set_menu(Some(menu)) {
                            tracing::warn!(%error, "tray menu rebuild failed");
                        }
                    }
                    Err(error) => tracing::warn!(%error, "tray menu build failed"),
                }
                if let Err(error) = tray.show_menu() {
                    tracing::warn!(%error, "tray menu could not open");
                }
            });
        })
        .build(app)?;

    Ok(())
}

/// macOS 27 defaults menu-item images to `NSMenuItemImageVisibilityAutomatic`,
/// which hides even icons with pixels attached. The bound AppKit bindings do
/// not expose `preferredImageVisibility` yet, so opt every item in, including
/// nested submenu rows, as menus are assembled and again when tracking starts.
/// The observers live for the process and cover both the initial menu and the
/// rebuilt one shown on each tray click.
#[cfg(target_os = "macos")]
fn install_macos_icon_visibility() {
    use std::ffi::c_long;
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::sel;
    use objc2_app_kit::{NSMenu, NSMenuDidAddItemNotification, NSMenuDidBeginTrackingNotification};
    use objc2_foundation::{
        NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol,
        NSOperationQueue,
    };

    fn reveal_menu_icons(menu: &NSMenu) {
        for item in menu.itemArray().iter() {
            // Older macOS versions have no such selector and keep their
            // default image rendering. NSMenuItemImageVisibilityVisible == 1.
            if item.respondsToSelector(sel!(setPreferredImageVisibility:)) {
                let _: () = unsafe { msg_send![&*item, setPreferredImageVisibility: 1 as c_long] };
            }
            if let Some(submenu) = item.submenu() {
                reveal_menu_icons(&submenu);
            }
        }
    }

    fn observe_menu_icons(
        name: &'static NSNotificationName,
        queue: Option<&NSOperationQueue>,
        reveal: impl Fn(&NSMenu) + 'static,
    ) {
        let callback = RcBlock::new(move |notification: NonNull<NSNotification>| {
            // SAFETY: AppKit passes a live notification for the duration of the call.
            let Some(menu) = (unsafe { notification.as_ref().object() })
                .and_then(|object| object.downcast::<NSMenu>().ok())
            else {
                return;
            };
            reveal(&menu);
        });
        // SAFETY: Both observers run on the main thread, and the callback only
        // reads the live notification and edits that thread's menu items.
        let token = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                queue,
                &callback,
            )
        };
        // The notification center retains the observation until it is removed;
        // keep the token alive for the app's lifetime.
        std::mem::forget(token);
    }

    // SAFETY: AppKit exposes both notification names as immutable process-lifetime statics.
    let (did_add_item, did_begin_tracking) = unsafe {
        (
            NSMenuDidAddItemNotification,
            NSMenuDidBeginTrackingNotification,
        )
    };
    observe_menu_icons(
        did_add_item,
        Some(&NSOperationQueue::mainQueue()),
        reveal_menu_icons,
    );
    observe_menu_icons(did_begin_tracking, None, reveal_menu_icons);
}

fn is_menu_click(event: &TrayIconEvent) -> bool {
    matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left | MouseButton::Right,
            button_state: MouseButtonState::Up,
            ..
        }
    )
}

/// A menu action with a leading line glyph. macOS treats the glyph as a
/// template and tints it for the current menu; other platforms keep its slate
/// colour, which stays legible on both light and dark menus.
fn action_item(
    app: &AppHandle,
    id: &str,
    label: &str,
    enabled: bool,
    icon: Image<'static>,
    accelerator: Option<&str>,
) -> tauri::Result<IconMenuItem<tauri::Wry>> {
    let item = IconMenuItem::with_id(app, id, label, enabled, None::<Image<'_>>, accelerator)?;
    item.set_icon_templated(Some(icon))?;
    Ok(item)
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let state = app.state::<AppState>();
    let settings = state.settings.get();
    let now = now_millis();
    let recent = state
        .history
        .list("", RECENT_LIMIT as u32)
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "tray history lookup failed");
            Vec::new()
        });
    let has_recent = !recent.is_empty();
    let launch_at_login = autostart_enabled(app).unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read launch-at-login state for the tray");
        settings.launch_at_login
    });

    // Keep the app's colour mark on the first row; it is an image, not a
    // monochrome template.
    let open = IconMenuItem::with_id(
        app,
        "open",
        "Open ScreenX",
        true,
        Some(tauri::include_image!("icons/32x32.png")),
        None::<&str>,
    )?;
    let capture_area = action_item(
        app,
        "capture",
        "Capture Area",
        true,
        tauri::include_image!("icons/tray/capture-area.png"),
        Some(settings.capture_hotkey.as_str()),
    )?;
    let capture_window = action_item(
        app,
        "capture-window",
        "Capture Window",
        true,
        tauri::include_image!("icons/tray/capture-window.png"),
        None,
    )?;
    let capture_monitor = action_item(
        app,
        "capture-monitor",
        "Capture Monitor",
        true,
        tauri::include_image!("icons/tray/capture-monitor.png"),
        None,
    )?;
    let capture_fullscreen = action_item(
        app,
        "capture-fullscreen",
        "Capture Full Screen",
        true,
        tauri::include_image!("icons/tray/capture-fullscreen.png"),
        None,
    )?;
    let capture_last = action_item(
        app,
        "capture-last",
        "Capture Last Area",
        true,
        tauri::include_image!("icons/tray/capture-last.png"),
        None,
    )?;
    let record_area = action_item(
        app,
        "record",
        "Record Area",
        true,
        tauri::include_image!("icons/tray/record-area.png"),
        Some(settings.record_hotkey.as_str()),
    )?;
    let record_window = action_item(
        app,
        "record-window",
        "Record Window",
        true,
        tauri::include_image!("icons/tray/record-window.png"),
        None,
    )?;
    let record_monitor = action_item(
        app,
        "record-monitor",
        "Record Monitor",
        true,
        tauri::include_image!("icons/tray/record-monitor.png"),
        None,
    )?;
    let read_text = action_item(
        app,
        "tools-ocr",
        "Read Text from Latest Image",
        true,
        tauri::include_image!("icons/tray/read-text.png"),
        None,
    )?;
    let scan_qr = action_item(
        app,
        "tools-qr",
        "Scan QR Code from Latest Image",
        true,
        tauri::include_image!("icons/tray/scan-qr.png"),
        None,
    )?;
    let tools = Submenu::with_items(app, "Recognize Text/QR", true, &[&read_text, &scan_qr])?;
    tools.set_icon_templated(Some(tauri::include_image!("icons/tray/tools.png")))?;
    let open_latest = action_item(
        app,
        "open-latest",
        "Open Latest Capture",
        has_recent,
        tauri::include_image!("icons/tray/open-latest.png"),
        None,
    )?;
    let recent_menu = build_recent_menu(app, &recent, now)?;
    let history = action_item(
        app,
        "history",
        "History",
        true,
        tauri::include_image!("icons/tray/history.png"),
        None,
    )?;
    let launch = CheckMenuItem::with_id(
        app,
        "toggle-launch-at-login",
        "Launch at Startup",
        true,
        launch_at_login,
        None::<&str>,
    )?;
    let settings_item = action_item(
        app,
        "settings",
        "Settings",
        true,
        tauri::include_image!("icons/tray/settings.png"),
        None,
    )?;
    let quit = action_item(
        app,
        "quit",
        "Quit ScreenX",
        true,
        tauri::include_image!("icons/tray/quit.png"),
        None,
    )?;

    let separator = |app: &AppHandle| PredefinedMenuItem::separator(app);
    let first = separator(app)?;
    let captures = separator(app)?;
    let recordings = separator(app)?;
    let utilities = separator(app)?;
    let history_separator = separator(app)?;
    let launch_separator = separator(app)?;
    let settings_separator = separator(app)?;

    let items: Vec<&dyn IsMenuItem<tauri::Wry>> = vec![
        &open,
        &first,
        &capture_area,
        &capture_window,
        &capture_monitor,
        &capture_fullscreen,
        &capture_last,
        &captures,
        &record_area,
        &record_window,
        &record_monitor,
        &recordings,
        &tools,
        &utilities,
        &open_latest,
        &recent_menu,
        &history,
        &history_separator,
        &launch,
        &launch_separator,
        &settings_item,
        &settings_separator,
        &quit,
    ];
    Menu::with_items(app, &items)
}

fn build_recent_menu(
    app: &AppHandle,
    recent: &[CaptureSummary],
    now: i64,
) -> tauri::Result<Submenu<tauri::Wry>> {
    let empty = MenuItem::with_id(app, "recent-empty", "No captures yet", false, None::<&str>)?;
    let rows: Vec<IconMenuItem<tauri::Wry>> = recent
        .iter()
        .map(|row| {
            IconMenuItem::with_id(
                app,
                format!("recent:{}", row.id),
                recent_label(row, now),
                true,
                thumbnail_icon(row),
                None::<&str>,
            )
        })
        .collect::<tauri::Result<_>>()?;
    let mut items: Vec<&dyn IsMenuItem<tauri::Wry>> = Vec::new();
    if rows.is_empty() {
        items.push(&empty);
    } else {
        for row in &rows {
            items.push(row);
        }
    }
    let menu = Submenu::with_items(app, "Recent Captures", true, &items)?;
    menu.set_icon_templated(Some(tauri::include_image!("icons/tray/recent.png")))?;
    Ok(menu)
}

fn thumbnail_icon(row: &CaptureSummary) -> Option<Image<'static>> {
    let path = row.thumb_path.as_deref()?;
    decode_thumbnail(Path::new(path))
}

fn decode_thumbnail(path: &Path) -> Option<Image<'static>> {
    let image = image::open(path).ok()?;
    let thumbnail = image
        .thumbnail(RECENT_THUMBNAIL_PX, RECENT_THUMBNAIL_PX)
        .to_rgba8();
    let (width, height) = thumbnail.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    Some(Image::new_owned(thumbnail.into_raw(), width, height))
}

fn recent_label(row: &CaptureSummary, now: i64) -> String {
    format!(
        "{} · {}",
        capture_kind_label(row.kind),
        relative_age(row.created_at, now)
    )
}

fn capture_kind_label(kind: CaptureKind) -> &'static str {
    match kind {
        CaptureKind::Image => "Screenshot",
        CaptureKind::Video => "Recording",
        CaptureKind::Gif => "GIF",
    }
}

fn relative_age(created_at: i64, now: i64) -> String {
    let elapsed = now.saturating_sub(created_at).max(0) / 1000;
    match elapsed {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", elapsed / 60),
        3600..86_400 => {
            let hours = elapsed / 3600;
            if hours == 1 {
                "1 hour ago".into()
            } else {
                format!("{hours} hours ago")
            }
        }
        86_400..172_800 => "Yesterday".into(),
        _ => format!("{} days ago", elapsed / 86_400),
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    if let Some(capture_id) = id.strip_prefix("recent:") {
        crate::show_main(app);
        emit_target(app, TrayTarget::history(Some(capture_id.to_string())));
        return;
    }

    match id {
        "open" => crate::show_main(app),
        "capture" => capture::begin(app.clone(), OverlayMode::Region),
        "capture-window" => capture::begin(app.clone(), OverlayMode::Window),
        "capture-monitor" => capture::begin(app.clone(), OverlayMode::Monitor),
        "capture-fullscreen" => capture::begin(app.clone(), OverlayMode::Fullscreen),
        "capture-last" => capture::begin(app.clone(), OverlayMode::Last),
        "record" => capture::begin(app.clone(), OverlayMode::Record),
        "record-window" => {
            if let Err(error) = record::open_window_picker(app) {
                tracing::warn!(%error, "window picker failed");
                show_error(app, error);
            }
        }
        "record-monitor" => {
            let handle = app.clone();
            let report = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = record::record_monitor(handle, None).await {
                    tracing::warn!(%error, "record monitor failed");
                    show_error(&report, error);
                }
            });
        }
        "tools-ocr" => {
            crate::show_main(app);
            emit_target(app, TrayTarget::tools("ocr"));
        }
        "tools-qr" => {
            crate::show_main(app);
            emit_target(app, TrayTarget::tools("qr"));
        }
        "open-latest" => {
            let state = app.state::<AppState>();
            let latest = state
                .history
                .list("", 1)
                .ok()
                .and_then(|mut rows| rows.pop());
            match latest {
                Some(row) => {
                    crate::show_main(app);
                    emit_target(app, TrayTarget::history(Some(row.id)));
                }
                None => {
                    crate::show_main(app);
                    emit_target(app, TrayTarget::history(None));
                }
            }
        }
        "history" => {
            crate::show_main(app);
            emit_target(app, TrayTarget::history(None));
        }
        "toggle-launch-at-login" => {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = toggle_launch_at_login(&handle) {
                    tracing::warn!(%error, "launch-at-login toggle failed");
                    show_error(&handle, error);
                }
            });
        }
        "settings" => {
            crate::show_main(app);
            emit_target(app, TrayTarget::settings());
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

fn emit_target(app: &AppHandle, target: TrayTarget) {
    if let Err(error) = app.emit_to("main", "tray://navigate", target) {
        tracing::warn!(%error, "tray navigation could not reach the main window");
    }
}

fn show_error(app: &AppHandle, error: AppError) {
    crate::show_main(app);
    capture::report_app_error(app, error);
}

fn toggle_launch_at_login(app: &AppHandle) -> Result<bool, AppError> {
    let current = autostart_enabled(app)?;
    set_autostart(app, !current)
}

pub(crate) fn autostart_enabled(app: &AppHandle) -> Result<bool, AppError> {
    app.autolaunch().is_enabled().map_err(|error| {
        AppError::new(
            "AUTOSTART_FAILED",
            format!("Could not read the launch-at-login setting: {error}"),
            Some("Open System Settings → General → Login Items to check it manually."),
        )
    })
}

pub(crate) fn set_autostart(app: &AppHandle, enabled: bool) -> Result<bool, AppError> {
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
    let actual = manager.is_enabled().map_err(|error| {
        AppError::new(
            "AUTOSTART_FAILED",
            format!("Could not confirm the launch-at-login change: {error}"),
            None,
        )
    })?;

    // The checkbox and the Settings page both read the OS as the source of
    // truth. Mirroring it into settings keeps the first paint in agreement.
    let state = app.state::<AppState>();
    let mut settings = state.settings.get();
    if settings.launch_at_login != actual {
        settings.launch_at_login = actual;
        if let Err(error) = state.settings.set(settings) {
            tracing::warn!(%error, "launch-at-login changed but could not be saved");
        }
    }
    let _ = app.emit_to("main", "settings://launch-at-login", actual);
    Ok(actual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_age_is_compact_and_pluralized() {
        assert_eq!(relative_age(10_000, 10_000), "just now");
        assert_eq!(relative_age(10_000, 10_000 + 59_999), "just now");
        assert_eq!(relative_age(0, 60_000), "1 min ago");
        assert_eq!(relative_age(0, 3_599_000), "59 min ago");
        assert_eq!(relative_age(0, 3_600_000), "1 hour ago");
        assert_eq!(relative_age(0, 7_200_000), "2 hours ago");
        assert_eq!(relative_age(0, 86_400_000), "Yesterday");
        assert_eq!(relative_age(0, 172_800_000), "2 days ago");
        assert_eq!(relative_age(999_000, 0), "just now");
    }

    #[test]
    fn recent_labels_name_the_media_kind() {
        let base = CaptureSummary {
            id: "capture-1".into(),
            kind: CaptureKind::Image,
            mode: screenx_store::CaptureMode::Region,
            width: 100,
            height: 100,
            format: "png".into(),
            file_path: "/tmp/capture.png".into(),
            thumb_path: None,
            app_name: None,
            monitor: None,
            bytes: 0,
            created_at: 0,
        };
        assert_eq!(recent_label(&base, 90_000), "Screenshot · 1 min ago");
        assert_eq!(
            recent_label(
                &CaptureSummary {
                    kind: CaptureKind::Video,
                    ..base.clone()
                },
                3_600_000
            ),
            "Recording · 1 hour ago"
        );
        assert_eq!(
            recent_label(
                &CaptureSummary {
                    kind: CaptureKind::Gif,
                    ..base
                },
                7_200_000
            ),
            "GIF · 2 hours ago"
        );
    }

    #[test]
    fn tray_targets_match_the_webview_contract() {
        assert_eq!(
            serde_json::to_value(TrayTarget::history(Some("abc".into()))).unwrap(),
            serde_json::json!({"page": "history", "previewId": "abc"})
        );
        assert_eq!(
            serde_json::to_value(TrayTarget::tools("ocr")).unwrap(),
            serde_json::json!({"page": "tools", "tool": "ocr"})
        );
        assert_eq!(
            serde_json::to_value(TrayTarget::settings()).unwrap(),
            serde_json::json!({"page": "settings"})
        );
    }
}
