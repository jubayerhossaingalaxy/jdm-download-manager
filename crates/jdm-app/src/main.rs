//! JDM.exe entry point. GUI subsystem on Windows — no console window.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    if let Err(e) = jdm_ui::run() {
        eprintln!("JDM: {e}");
        std::process::exit(1);
    }
}
