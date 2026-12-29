//! JDM user interface.
//!
//! Windows: native Win32 main window (menu, toolbar buttons, category
//! list, download ListView table, status bar), tray icon + menu, and
//! Options (tabbed) / Scheduler / Registration / About / Progress
//! dialogs via the `windows` crate, with a dark-mode toggle.
//! Honest rendering note: the main table/list are standard Win32
//! controls (GDI/comctl under the hood, themed + recoloured for dark
//! mode); Direct2D is used where custom drawing is needed — the
//! Progress dialog bar (HWND render target, GDI fallback if Direct2D
//! initialisation fails). A full Direct2D main table is NOT claimed.
//! No Slint/egui/webview.
//! Non-Windows: stub so core/engine/store tests run on Linux; the pure
//! settings/scheduler/registration model (`settings`) is cross-platform
//! and unit-tested everywhere.

pub mod browser_detect;
pub mod catalog;
pub mod dialog_logic;
pub mod engine_adapter;
pub mod grabber;
pub mod props;
pub mod settings;
pub mod spool;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{install_crash_log, run, show_startup_error, startup_log};

#[cfg(not(windows))]
pub fn install_crash_log() {}
#[cfg(not(windows))]
pub fn startup_log(_stage: &str) {}
#[cfg(not(windows))]
pub fn run() -> Result<(), String> {
    Err("JDM UI runs on Windows only; core/engine/store are cross-platform".to_string())
}

/// Startup failure surface: message box on Windows, stderr elsewhere.
#[cfg(not(windows))]
pub fn show_startup_error(text: &str) {
    eprintln!("JDM: {text}");
}
