//! The menu bar item: icon, badge, tooltip, and its one-entry menu.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

use super::panel;
use crate::core::labels;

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
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                panel::toggle(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn show_count(app: &AppHandle, count: usize) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let _ = tray.set_tooltip(Some(labels::tray_tooltip(count)));
    #[cfg(target_os = "macos")]
    let _ = tray.set_title(Some(labels::tray_badge(count)));
}
