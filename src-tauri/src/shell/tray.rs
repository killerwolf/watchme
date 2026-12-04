//! The menu bar item: icon, badge, tooltip, and its one-entry menu.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

use super::panel;
use crate::core::labels;
use crate::core::panel::Rect;

const ID: &str = "main";
const ICON: &[u8] = include_bytes!("../../../misc/tray-icon.png");

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let quit = MenuItem::with_id(app, "quit", "Quit WatchMe", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&quit])?;
    TrayIconBuilder::with_id(ID)
        .icon(tauri::image::Image::from_bytes(ICON)?)
        .icon_as_template(true)
        .tooltip(labels::tray_tooltip(0))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                app.exit(0);
            }
        })
        .on_tray_icon_event(|tray, event| {
            let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state,
                rect,
                ..
            } = event
            else {
                return;
            };
            let app = tray.app_handle();
            match button_state {
                MouseButtonState::Down => panel::pressed(app),
                MouseButtonState::Up => panel::released(app, pixels(rect)),
            }
        })
        .build(app)?;
    Ok(())
}

fn pixels(rect: tauri::Rect) -> Rect {
    let position = rect.position.to_physical::<f64>(1.0);
    let size = rect.size.to_physical::<f64>(1.0);
    Rect {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    }
}

/// What a click on the icon does, for examples/smoke.rs.
#[doc(hidden)]
pub fn click(app: &AppHandle) {
    let rect = app.tray_by_id(ID).and_then(|tray| tray.rect().ok()?);
    if let Some(rect) = rect {
        panel::pressed(app);
        panel::released(app, pixels(rect));
    }
}

pub fn show_count(app: &AppHandle, count: usize) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let _ = tray.set_tooltip(Some(labels::tray_tooltip(count)));
    #[cfg(target_os = "macos")]
    let _ = tray.set_title(Some(labels::tray_badge(count)));
}
