//! WatchMe: a menu-bar app that says when a process ends.
//!
//! `core` decides everything and knows nothing of Tauri; `shell` is the macOS
//! side of it; `ipc` is all the page can ask for.

mod app;
pub mod core;
mod ipc;
#[doc(hidden)]
pub mod shell;

pub use app::{run, run_then};
