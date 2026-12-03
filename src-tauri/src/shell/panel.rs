//! The panel: the app's only window, hidden rather than closed.

use tauri::{AppHandle, Manager, WindowEvent};

use crate::core::engine::Engine;

pub const LABEL: &str = "main";

pub fn prepare(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let app = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide(&app);
        }
        WindowEvent::Focused(false) => hide(&app),
        _ => {}
    });
}

pub fn toggle(app: &AppHandle) {
    let visible = app
        .get_webview_window(LABEL)
        .is_some_and(|window| window.is_visible().unwrap_or(false));
    if visible {
        hide(app);
    } else {
        show(app);
    }
}

pub fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let _ = window.show();
    let _ = window.set_focus();
    app.state::<Engine>().set_panel_visible(true);
}

pub fn hide(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let _ = window.hide();
    app.state::<Engine>().set_panel_visible(false);
}
