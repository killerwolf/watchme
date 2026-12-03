//! Everything WatchMe decides, free of Tauri and AppKit so `cargo test` can
//! exercise it without starting an application.

pub mod engine;
pub mod filter;
pub mod labels;
pub mod panel;
pub mod prefs;
pub mod process;
pub mod view;
pub mod watcher;
