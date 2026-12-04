//! The panel: the app's only window, hidden rather than closed.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tauri::{AppHandle, Emitter, LogicalPosition, Manager, WebviewWindow, WindowEvent};

use crate::core::engine::Engine;
use crate::core::panel::{position, screen_of, Clicks, Rect};

pub const LABEL: &str = "main";

#[derive(Default)]
struct Gesture(Mutex<Clicks>);

pub fn prepare(app: &AppHandle) {
    app.manage(Gesture::default());
    let Some(window) = window(app) else {
        return;
    };
    style(&window);
    let app = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            dismiss(&app);
        }
        WindowEvent::Focused(false) => {
            clicks(&app).blur(Instant::now());
            hide(&app);
        }
        _ => {}
    });
}

pub fn pressed(app: &AppHandle) {
    clicks(app).press(is_visible(app), Instant::now());
}

/// `icon` is where the menu bar item is, in physical pixels.
pub fn released(app: &AppHandle, icon: Rect) {
    let open = clicks(app).release(is_visible(app));
    if open {
        if let Some(window) = window(app) {
            anchor(&window, icon);
        }
        show(app);
    } else {
        dismiss(app);
    }
}

pub fn show(app: &AppHandle) {
    let Some(window) = window(app) else {
        return;
    };
    #[cfg(target_os = "macos")]
    let _ = app.show();
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.as_ref().set_focus();
    app.state::<Engine>().set_panel_visible(true);
    let _ = window.emit("shown", ());
}

/// Hides the panel and hands the keyboard back to the app that had it.
pub fn dismiss(app: &AppHandle) {
    let was_visible = is_visible(app);
    hide(app);
    #[cfg(target_os = "macos")]
    if was_visible {
        let _ = app.hide();
    }
}

fn hide(app: &AppHandle) {
    let Some(window) = window(app) else {
        return;
    };
    let _ = window.hide();
    app.state::<Engine>().set_panel_visible(false);
}

fn anchor(window: &WebviewWindow, icon: Rect) {
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let icons: Vec<_> = monitors
        .iter()
        .map(|monitor| {
            // Each screen has its own scale: the icon is only meaningful in
            // the points of the screen it is on.
            let to_points = 1.0 / monitor.scale_factor();
            let screen = Rect {
                x: f64::from(monitor.position().x),
                y: f64::from(monitor.position().y),
                width: f64::from(monitor.size().width),
                height: f64::from(monitor.size().height),
            };
            (icon.scaled(to_points), screen.scaled(to_points))
        })
        .collect();
    let Some((icon, screen)) = screen_of(&icons, pointer(window)) else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let width = size.to_logical(window.scale_factor().unwrap_or(1.0)).width;
    let (x, y) = position(icon, screen, width);
    let _ = window.set_position(LogicalPosition::new(x, y));
}

/// Where the pointer is, in points.
fn pointer(window: &WebviewWindow) -> Option<(f64, f64)> {
    let scale = window.primary_monitor().ok()??.scale_factor();
    let position = window.cursor_position().ok()?.to_logical(scale);
    Some((position.x, position.y))
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

fn is_visible(app: &AppHandle) -> bool {
    window(app).is_some_and(|window| window.is_visible().unwrap_or(false))
}

fn clicks(app: &AppHandle) -> MutexGuard<'_, Clicks> {
    app.state::<Gesture>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Rounded like a system popover, and allowed to come over a full screen app.
/// The layer clips the page, so nothing has to be transparent in WebKit, which
/// would take a private API.
#[cfg(target_os = "macos")]
fn style(window: &WebviewWindow) {
    use objc2_app_kit::{NSColor, NSWindow, NSWindowCollectionBehavior};

    const RADIUS: f64 = 11.0;

    let Ok(pointer) = window.ns_window() else {
        return;
    };
    // SAFETY: Tauri returns its live NSWindow, and setup runs on the main
    // thread.
    let window = unsafe { &*pointer.cast::<NSWindow>() };
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::MoveToActiveSpace
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    if let Some(view) = window.contentView() {
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setCornerRadius(RADIUS);
            layer.setMasksToBounds(true);
        }
    }
    window.setHasShadow(true);
    window.invalidateShadow();
}

#[cfg(not(target_os = "macos"))]
fn style(_: &WebviewWindow) {}
