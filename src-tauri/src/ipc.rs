//! Everything the page can ask for. It gets its list through the `state`
//! event, its fallback messages through `toast`, and learns that the panel
//! opened through `shown`.

use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::app::preferences_path;
use crate::core::engine::Engine;
use crate::core::filter::Prefilter;
use crate::core::labels;
use crate::core::prefs::{self, PreferencePatch, Preferences};
use crate::core::process::ProcessId;
use crate::shell::{login, notify, panel};

/// One save at a time: the file, the memory and the login item move together.
#[derive(Default)]
pub struct Saving(Mutex<()>);

#[derive(Debug, Serialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum SaveOutcome {
    Saved,
    Invalid {
        message: String,
    },
    /// Saved or not, the user has already been told what went wrong.
    Reported,
}

// The next three only hand a value over. They are not `async`, so they run in
// the order the page sent them.

#[tauri::command]
pub fn set_view(engine: State<Engine>, query: String, list_open: bool) {
    engine.set_view(query, list_open);
}

#[tauri::command]
pub fn set_watched(engine: State<Engine>, id: ProcessId, name: String, watched: bool) {
    engine.set_watched(id, &name, watched);
}

#[tauri::command]
pub fn get_preferences(engine: State<Engine>) -> Preferences {
    engine.preferences()
}

/// The message to show under the field, if the expression is refused.
#[tauri::command]
pub async fn check_expression(source: String) -> Option<String> {
    expression_error(&source)
}

fn expression_error(source: &str) -> Option<String> {
    Prefilter::compile(source)
        .err()
        .map(|reason| labels::invalid_expression(&reason))
}

#[tauri::command]
pub async fn save_preferences(
    app: AppHandle,
    engine: State<'_, Engine>,
    saving: State<'_, Saving>,
    patch: PreferencePatch,
) -> Result<SaveOutcome, String> {
    let _one_at_a_time = saving.0.lock().unwrap_or_else(PoisonError::into_inner);
    let preferences = engine.preferences().with(patch);
    if let Some(message) = expression_error(&preferences.prefilter_regex) {
        return Ok(SaveOutcome::Invalid { message });
    }

    let written = preferences_path(&app)
        .map_err(|error| error.to_string())
        .and_then(|path| prefs::save(&path, &preferences).map_err(|error| error.to_string()));
    if let Err(error) = written {
        eprintln!("WatchMe: preferences could not be saved: {error}");
        notify::send(
            &app,
            labels::APP_TITLE,
            labels::SAVE_FAILED.to_string(),
            notify::Kind::Error,
        );
        return Ok(SaveOutcome::Reported);
    }

    let auto_launch = preferences.auto_launch;
    engine.set_preferences(preferences);
    if login::apply(&app, auto_launch) {
        engine.set_startup_notice(None);
        return Ok(SaveOutcome::Saved);
    }
    notify::send(
        &app,
        labels::APP_TITLE,
        labels::LOGIN_ITEM_FAILED.to_string(),
        notify::Kind::Info,
    );
    Ok(SaveOutcome::Reported)
}

#[tauri::command]
pub fn dismiss(app: AppHandle) {
    panel::dismiss(&app);
}

#[tauri::command]
pub async fn quit(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_reads_an_outcome() {
        assert_eq!(
            serde_json::to_string(&SaveOutcome::Saved).unwrap(),
            r#"{"outcome":"saved"}"#
        );
        assert_eq!(
            serde_json::to_string(&SaveOutcome::Invalid {
                message: "no".into()
            })
            .unwrap(),
            r#"{"outcome":"invalid","message":"no"}"#
        );
    }

    #[test]
    fn a_refused_expression_keeps_its_prefix() {
        assert_eq!(expression_error("node|cargo"), None);
        assert_eq!(expression_error("  "), None);
        let message = expression_error("node|(cargo").unwrap();
        assert!(message.starts_with("Not a valid expression: "), "{message}");
    }
}
