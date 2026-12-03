//! The login item: `~/Library/LaunchAgents/WatchMe.plist`.

use tauri::{plugin::TauriPlugin, AppHandle, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![]))
}

/// Run at every launch too: the file names the executable, so an app that was
/// moved repairs it.
pub fn apply(app: &AppHandle, enabled: bool) -> bool {
    let login_item = app.autolaunch();
    let result = if enabled {
        login_item.enable()
    } else {
        login_item.disable()
    };
    if let Err(error) = &result {
        eprintln!("WatchMe: the login item could not be set: {error}");
    }
    result.is_ok()
}
