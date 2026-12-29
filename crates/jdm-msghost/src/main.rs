//! jdm-msghost binary: browser native-messaging host.
//! stdout is the protocol channel — diagnostics go to stderr only,
//! and URLs/cookies are never logged.

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if !jdm_msghost::caller_allowed(&args) {
        eprintln!("jdm-msghost: caller not allowed");
        return ExitCode::from(2);
    }
    let mut handler = jdm_msghost::SpoolHandler::new(jdm_msghost::default_spool_dir());
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    match jdm_msghost::serve(&mut reader, &mut writer, &mut handler) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("jdm-msghost: stream error: {e}");
            ExitCode::from(1)
        }
    }
}
