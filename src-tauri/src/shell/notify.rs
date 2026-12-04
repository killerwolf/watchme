//! Desktop notifications, with an in-panel message when one cannot be sent.

use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::thread;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::panel;
use crate::core::engine::Engine;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Info,
    Error,
}

struct Message {
    title: &'static str,
    body: String,
    kind: Kind,
}

#[derive(Clone, Serialize)]
struct Toast<'a> {
    message: &'a str,
    kind: Kind,
}

struct Outbox(Mutex<Sender<Message>>);

/// macOS can hold the sender for two seconds before it confirms a delivery, so
/// a thread of its own sends them, in order.
pub fn start(app: &AppHandle) {
    let (sender, messages) = channel::<Message>();
    app.manage(Outbox(Mutex::new(sender)));
    let app = app.clone();
    thread::spawn(move || {
        for message in messages {
            let sent = deliver(&app, &message);
            if let Err(error) = &sent {
                eprintln!("WatchMe: a notification may not have been shown: {error}");
                let _ = app.emit_to(
                    panel::LABEL,
                    "toast",
                    Toast {
                        message: &message.body,
                        kind: message.kind,
                    },
                );
            }
            if let Some(engine) = app.try_state::<Engine>() {
                engine.set_notification_failed(sent.is_err());
            }
        }
    });
}

pub fn send(app: &AppHandle, title: &'static str, body: String, kind: Kind) {
    let outbox = app.state::<Outbox>();
    let sender = outbox.0.lock().unwrap_or_else(|e| e.into_inner());
    let _ = sender.send(Message { title, body, kind });
}

#[cfg(target_os = "macos")]
fn deliver(app: &AppHandle, message: &Message) -> Result<(), String> {
    use mac_notification_sys::{set_application, Notification};
    use std::sync::OnceLock;

    // Fails for an app macOS has never registered, such as a bare executable.
    // Sending is worth a try then, but nothing says it will be seen.
    static IDENTITY: OnceLock<Result<(), String>> = OnceLock::new();
    let identity = IDENTITY.get_or_init(|| {
        set_application(&app.config().identifier).map_err(|error| error.to_string())
    });
    Notification::new()
        .title(message.title)
        .message(&message.body)
        .asynchronous(true)
        .send()
        .map_err(|error| error.to_string())?;
    identity.clone()
}

#[cfg(not(target_os = "macos"))]
fn deliver(_: &AppHandle, _: &Message) -> Result<(), String> {
    Err("not supported on this platform".to_string())
}
