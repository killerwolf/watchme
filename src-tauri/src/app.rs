//! Puts the core, the macOS shell and the page together.

use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

use crate::core::engine::{Engine, Host};
use crate::core::labels;
use crate::core::prefs::{self, Preferences};
use crate::core::process::SystemProcesses;
use crate::core::view::View;
use crate::core::watcher::Watched;
use crate::ipc;
use crate::shell::{activity, instance, login, notify, panel, sound, tray};

struct AppHost {
    app: AppHandle,
}

impl Host for AppHost {
    fn publish(&self, view: &View) {
        if let Err(error) = self.app.emit_to(panel::LABEL, "state", view) {
            eprintln!("WatchMe: the list could not reach the page: {error}");
        }
    }

    fn watching_changed(&self, count: Arc<AtomicUsize>) {
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || {
            let count = count.load(std::sync::atomic::Ordering::Relaxed);
            tray::show_count(&app, count);
            activity::keep_awake(count > 0);
        });
    }

    fn ended(&self, watched: &Watched, preferences: &Preferences) {
        if preferences.desktop_notifications {
            notify::send(
                &self.app,
                labels::ENDED_TITLE,
                labels::ended_body(&watched.name, watched.id.pid),
                notify::Kind::Info,
            );
        }
        if preferences.notification_sound {
            sound::chime(&self.app);
        }
    }
}

pub fn preferences_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join("preferences.json"))
}

/// Today's file, then where earlier versions kept theirs.
fn preference_candidates(app: &AppHandle) -> tauri::Result<Vec<PathBuf>> {
    let path = app.path();
    let mut candidates = vec![
        preferences_path(app)?,
        path.app_data_dir()?.join("config.json"),
        path.app_config_dir()?.join("config.json"),
    ];
    #[cfg(target_os = "macos")]
    candidates.push(
        path.home_dir()?
            .join("Library/Application Support/watchme/config.json"),
    );
    Ok(candidates)
}

/// Keeps the window on its own page: the content security policy says nothing
/// about where a page may go.
fn stay_home<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("stay-home")
        .on_navigation(|_, url| is_own_page(url))
        .build()
}

fn is_own_page(url: &tauri::Url) -> bool {
    url.scheme() == "tauri" && url.host_str() == Some("localhost")
}

pub fn run() {
    run_then(|_| {});
}

/// For examples/smoke.rs, which drives the real app without a mouse.
#[doc(hidden)]
pub fn run_then(started: impl FnOnce(&AppHandle) + Send + 'static) {
    tauri::Builder::default()
        .plugin(login::plugin())
        .plugin(stay_home())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let app = app.handle();
            let Some(lock) = instance::lock(&app.path().app_config_dir()?) else {
                eprintln!("WatchMe is already running.");
                // Before anything is shown or touched, the login item included.
                std::process::exit(0);
            };
            app.manage(lock);

            notify::start(app);
            let engine = Engine::start(
                Box::new(SystemProcesses),
                Box::new(AppHost { app: app.clone() }),
            )?;
            app.manage(engine.clone());
            app.manage(ipc::Saving::default());

            let loaded = prefs::load(&preference_candidates(app)?);
            let login_item_set =
                !loaded.login_item_known || login::apply(app, loaded.preferences.auto_launch);
            engine.set_startup_notice(if loaded.unreadable {
                Some(labels::PREFERENCES_RESET)
            } else if !login_item_set {
                Some(labels::LOGIN_ITEM_FAILED_AT_LAUNCH)
            } else {
                None
            });
            engine.set_preferences(loaded.preferences);

            tray::build(app)?;
            panel::prepare(app);
            started(app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ipc::set_view,
            ipc::set_watched,
            ipc::get_preferences,
            ipc::check_expression,
            ipc::save_preferences,
            ipc::dismiss,
            ipc::quit,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WatchMe");
}

#[cfg(test)]
mod tests {
    use super::is_own_page;

    #[test]
    fn the_window_goes_nowhere_else() {
        for (url, allowed) in [
            ("tauri://localhost", true),
            ("tauri://localhost/index.html#x", true),
            ("https://example.com/", false),
            ("http://localhost/", false),
            ("https://tauri.localhost/", false),
            ("tauri://elsewhere/", false),
            ("file:///etc/hosts", false),
            ("data:text/html,x", false),
        ] {
            assert_eq!(is_own_page(&url.parse().unwrap()), allowed, "{url}");
        }
    }
}
