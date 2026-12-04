//! Runs the real app with its panel open, for a look at it.
//!
//! Refuses the real home directory: launching WatchMe sets the login item.
//!
//!     HOME=$(mktemp -d) cargo run --example smoke -- [--hidden] [PID…]
//!
//! The PIDs given are watched from the start. `WATCHME_SMOKE_JS` names a file
//! of scripts, one per line, run two seconds apart with their results printed.

use std::time::Duration;

use tauri::Manager;
use watchme_lib::core::{engine::Engine, process::ProcessSource, process::SystemProcesses};
use watchme_lib::shell::{panel, tray};

fn main() {
    let home = std::env::var("HOME").unwrap_or_default();
    assert!(
        home.contains("/tmp") || home.contains("/T/"),
        "HOME must be a temporary directory"
    );
    let (flags, pids): (Vec<_>, Vec<_>) = std::env::args()
        .skip(1)
        .partition(|argument| argument.starts_with("--"));
    let pids: Vec<u32> = pids.iter().map(|pid| pid.parse().unwrap()).collect();
    let hidden = flags.iter().any(|flag| flag == "--hidden");

    watchme_lib::run_then(move |app| {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            let engine = app.state::<Engine>();
            for process in SystemProcesses.read().unwrap() {
                if pids.contains(&process.id.pid) {
                    engine.set_watched(process.id, &process.name, true);
                }
            }
            if !hidden {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || tray::click(&handle));
            }
            let Ok(file) = std::env::var("WATCHME_SMOKE_JS") else {
                return;
            };
            for script in std::fs::read_to_string(file).unwrap().lines() {
                std::thread::sleep(Duration::from_secs(2));
                let window = app.get_webview_window(panel::LABEL).unwrap();
                if script == "click" {
                    let handle = app.clone();
                    let _ = app.run_on_main_thread(move || tray::click(&handle));
                    continue;
                }
                let script = script.to_string();
                println!(
                    "[visible {:?} focused {:?} at {:?} size {:?}]",
                    window.is_visible(),
                    window.is_focused(),
                    window.outer_position(),
                    window.outer_size()
                );
                let _ = window.eval_with_callback(script.clone(), move |result| {
                    println!("{script}\n  -> {result}");
                });
            }
        });
    });
}
