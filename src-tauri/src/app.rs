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
use crate::shell::{activity, login, notify, panel, sound, tray};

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

pub fn run() {
    run_then(|_| {});
}

/// For examples/smoke.rs, which drives the real app without a mouse.
#[doc(hidden)]
pub fn run_then(started: impl FnOnce(&AppHandle) + Send + 'static) {
    tauri::Builder::default()
        .plugin(login::plugin())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let app = app.handle();
            notify::start(app);
            let engine = Engine::start(
                Box::new(SystemProcesses),
                Box::new(AppHost { app: app.clone() }),
            )?;
            app.manage(engine.clone());
            app.manage(ipc::Saving::default());

            let loaded = prefs::load(&preference_candidates(app)?);
            login::apply(app, loaded.preferences.auto_launch);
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
            ipc::quit,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WatchMe");
}
