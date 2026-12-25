use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use screenx_capture::MonitorInfo;

pub const OVERLAY_PREFIX: &str = "overlay-";
const TOAST_PREFIX: &str = "toast-";

static TOAST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct OverlayBrief {
    pub monitor_id: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl OverlayBrief {
    pub fn new(monitor: &MonitorInfo) -> Self {
        Self {
            monitor_id: monitor.id,
            x: f64::from(monitor.x),
            y: f64::from(monitor.y),
            width: f64::from(monitor.width),
            height: f64::from(monitor.height),
        }
    }
}

/// Covers every display with a transparent, always-on-top overlay. One window
/// per display keeps each webview's coordinate space equal to that monitor's
/// logical space, which is what the selection math assumes.
pub fn open(app: &AppHandle, briefs: &[OverlayBrief], mode: &str) -> tauri::Result<()> {
    let mut first: Option<tauri::WebviewWindow> = None;
    let mut under_cursor: Option<tauri::WebviewWindow> = None;
    let cursor = app.cursor_position().ok();

    for brief in briefs {
        let label = format!("{OVERLAY_PREFIX}{}", brief.monitor_id);
        if let Some(existing) = app.get_webview_window(&label) {
            let _ = existing.close();
        }

        let mut route = format!(
            "index.html#overlay=1&monitor={}&mode={mode}",
            brief.monitor_id
        );
        if std::env::var_os("SCREENX_ANNOTATE_ON_START").is_some() {
            route.push_str("&annotate=1");
        }
        if std::env::var_os("SCREENX_ANNOTATE_DEMO").is_some() {
            route.push_str("&annodemo=1");
        }
        let url = WebviewUrl::App(route.into());
        let window = WebviewWindowBuilder::new(app, &label, url)
            .title("ScreenX capture")
            .inner_size(brief.width, brief.height)
            .position(brief.x, brief.y)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .shadow(false)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .accept_first_mouse(true)
            .visible(false)
            .build()?;

        let _ = window.set_position(tauri::LogicalPosition::new(brief.x, brief.y));
        window.show()?;
        let _ = window.set_always_on_top(true);
        place_above_system_chrome(&window);
        if let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) {
            tracing::debug!(
                label = window.label(),
                ?position,
                ?size,
                "overlay window placed"
            );
        }
        if let Some(point) = cursor {
            let inside = point.x >= brief.x
                && point.y >= brief.y
                && point.x < brief.x + brief.width
                && point.y < brief.y + brief.height;
            if inside && under_cursor.is_none() {
                under_cursor = Some(window.clone());
            }
        }
        if first.is_none() {
            first = Some(window);
        }
    }

    if let Some(window) = under_cursor.or(first) {
        let _ = window.set_focus();
    }

    tracing::debug!(windows = briefs.len(), mode, "overlay opened");
    Ok(())
}

/// macOS treats the menu bar and Dock as windows above ordinary app windows
/// and above Tauri's floating "always on top" level. Lift the frozen overlay
/// above both so every pixel on the display can be selected and the snapshot
/// is not interrupted by live system chrome.
#[cfg(target_os = "macos")]
fn place_above_system_chrome(window: &tauri::WebviewWindow) {
    match window.ns_window() {
        Ok(handle) => {
            // SAFETY: `ns_window` returns the live NSWindow for this window.
            // Overlay creation runs on the main thread, and changing the
            // window level only affects stacking order.
            let native: &objc2_app_kit::NSWindow = unsafe { &*handle.cast() };
            native.setLevel(objc2_app_kit::NSScreenSaverWindowLevel);
        }
        Err(error) => {
            tracing::warn!(%error, label = window.label(), "could not raise overlay above menu bar and Dock");
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn place_above_system_chrome(_window: &tauri::WebviewWindow) {}

pub fn close(app: &AppHandle) {
    for window in app.webview_windows().into_values() {
        if window.label().starts_with(OVERLAY_PREFIX) {
            let _ = window.close();
        }
    }
}

/// Bottom-right toast on the monitor that was captured. Each toast gets its
/// own window so a stale auto-close can never dismiss a newer capture.
pub fn show_toast(app: &AppHandle, monitor: &MonitorInfo) -> tauri::Result<()> {
    for window in app.webview_windows().into_values() {
        if window.label().starts_with(TOAST_PREFIX) {
            let _ = window.close();
        }
    }

    let width = 360.0;
    let height = 96.0;
    let x = f64::from(monitor.x) + f64::from(monitor.width) - width - 16.0;
    let y = f64::from(monitor.y) + f64::from(monitor.height) - height - 84.0;
    let label = format!(
        "{TOAST_PREFIX}{}",
        TOAST_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    );

    let window =
        WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html#toast=1".into()))
            .title("ScreenX")
            .inner_size(width, height)
            .position(x, y)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .resizable(false)
            .focused(false)
            .focusable(false)
            .visible(false)
            .build()?;

    let _ = window.set_ignore_cursor_events(true);
    window.show()?;

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2600));
        if let Some(window) = handle.get_webview_window(&label) {
            let _ = window.close();
        }
    });

    Ok(())
}
