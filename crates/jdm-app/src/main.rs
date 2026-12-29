//! JDM.exe entry point. GUI subsystem on Windows — no console window.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    jdm_ui::install_crash_log();
    jdm_ui::startup_log("main: start");
    if let Err(e) = jdm_ui::run() {
        // R2 (BUG-FN-04): the GUI subsystem has no console — an
        // eprintln! was invisible. Show a message box (plus a log
        // line) before exiting with code 1.
        jdm_ui::show_startup_error(&e);
        std::process::exit(1);
    }
}
