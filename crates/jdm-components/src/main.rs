//! Multi-call helper shipped as jdmBroker.exe / JDMGrHlp.exe /
//! JDMIntegrator64.exe / MediumILStart.exe; behaviour follows argv[0].
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn sibling(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

fn main() -> ExitCode {
    let arg0 = std::env::args()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("JDM helper {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if arg0.contains("grhlp") {
        // Site grabber helper: extract downloadable links from a saved page
        // file argument, or stdin when no file is given.
        let html = match args.first() {
            Some(path) => match std::fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("JDMGrHlp: {e}");
                    return ExitCode::FAILURE;
                }
            },
            None => {
                let mut s = String::new();
                let _ = std::io::stdin().read_to_string(&mut s);
                s
            }
        };
        for link in jdm_components::extract_links(&html) {
            println!("{link}");
        }
        return ExitCode::SUCCESS;
    }
    if arg0.contains("integrator") {
        // Browser integrator check: report sibling payload presence.
        let mut ok = true;
        for f in [
            "JDM.exe",
            "JDMMsgHost.exe",
            "JDMMsgHost.json",
            "JDMMsgHostMoz.json",
            "JDMChromeExt.crx",
            "JDMEdgeExt.crx",
            "jdmfirefox.xpi",
        ] {
            let present = sibling(f).exists();
            println!("{} {}", if present { "OK " } else { "MISS" }, f);
            ok &= present;
        }
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    // Broker / MediumILStart: launch the requested program (default JDM.exe
    // beside this helper), forwarding remaining arguments.
    let target = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| sibling("JDM.exe"));
    let rest: &[String] = if args.is_empty() { &[] } else { &args[1..] };
    match Command::new(&target).args(rest).spawn() {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("JDM helper: cannot start {}: {e}", target.display());
            ExitCode::FAILURE
        }
    }
}
