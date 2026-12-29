//! Browser auto-detection + extension install planning (pure model,
//! unit-tested on Linux; `win.rs` supplies registry/path probes and
//! `win/flow.rs` renders the first-run dialog).
//!
//! Honest install reality: Chrome/Edge/Brave/Opera do not allow a
//! desktop app to silently install an extension outside enterprise
//! policy (ExtensionInstallForcelist). JDM therefore detects the
//! browser, registers its native-messaging host, and opens the
//! browser's own extensions page with the packaged .crx/.xpi beside
//! JDM.exe for the user to confirm — the same consent step every
//! legitimate download manager needs. No IDM code or assets: browser
//! names/paths are public install conventions, wording is our own.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Firefox,
    Opera,
    Brave,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedBrowser {
    pub kind: BrowserKind,
    pub name: &'static str,
    pub exe_path: PathBuf,
}

/// Static description of one supported browser.
pub struct BrowserDef {
    pub kind: BrowserKind,
    pub name: &'static str,
    /// Executable file name (App Paths registry value name).
    pub exe_name: &'static str,
    /// Candidate paths relative to each environment root, in order.
    /// Roots are supplied by the caller (ProgramFiles,
    /// ProgramFiles(x86), LOCALAPPDATA).
    pub rel_candidates: &'static [&'static str],
    /// HKCU native-messaging host key for this browser.
    pub native_host_key: &'static str,
    /// Packaged extension file beside JDM.exe.
    pub package_file: &'static str,
    /// Unpacked extension folder under <exe_dir>/extension (owner
    /// could not find the extension, 2026-12-30: the folders now ship
    /// in the install layout for Load unpacked).
    pub unpacked_dir: &'static str,
    /// The browser's own extensions page (Chromium family).
    pub extensions_page: Option<&'static str>,
}

pub const BROWSERS: &[BrowserDef] = &[
    BrowserDef {
        kind: BrowserKind::Chrome,
        name: "Google Chrome",
        exe_name: "chrome.exe",
        rel_candidates: &[
            r"Google\Chrome\Application\chrome.exe",
            r"Google\Chrome Beta\Application\chrome.exe",
        ],
        native_host_key: r"Software\Google\Chrome\NativeMessagingHosts\com.jubayerhossain.jdm",
        package_file: "JDMChromeExt.crx",
        unpacked_dir: "chrome-edge",
        extensions_page: Some("chrome://extensions"),
    },
    BrowserDef {
        kind: BrowserKind::Edge,
        name: "Microsoft Edge",
        exe_name: "msedge.exe",
        rel_candidates: &[r"Microsoft\Edge\Application\msedge.exe"],
        native_host_key: r"Software\Microsoft\Edge\NativeMessagingHosts\com.jubayerhossain.jdm",
        package_file: "JDMEdgeExt.crx",
        unpacked_dir: "chrome-edge",
        extensions_page: Some("edge://extensions"),
    },
    BrowserDef {
        kind: BrowserKind::Firefox,
        name: "Mozilla Firefox",
        exe_name: "firefox.exe",
        rel_candidates: &[
            r"Mozilla Firefox\firefox.exe",
            r"Mozilla Firefox Developer Edition\firefox.exe",
        ],
        native_host_key: r"Software\Mozilla\NativeMessagingHosts\com.jubayerhossain.jdm",
        package_file: "jdmfirefox.xpi",
        unpacked_dir: "firefox",
        extensions_page: None,
    },
    BrowserDef {
        kind: BrowserKind::Opera,
        name: "Opera",
        exe_name: "opera.exe",
        rel_candidates: &[
            r"Programs\Opera\opera.exe",
            r"Opera\opera.exe",
            r"Programs\Opera GX\opera.exe",
        ],
        native_host_key: r"Software\Opera Software\Opera Stable\NativeMessagingHosts\com.jubayerhossain.jdm",
        package_file: "JDMChromeExt.crx",
        unpacked_dir: "chrome-edge",
        extensions_page: Some("opera://extensions"),
    },
    BrowserDef {
        kind: BrowserKind::Brave,
        name: "Brave",
        exe_name: "brave.exe",
        rel_candidates: &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
        native_host_key: r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.jubayerhossain.jdm",
        package_file: "JDMChromeExt.crx",
        unpacked_dir: "chrome-edge",
        extensions_page: Some("brave://extensions"),
    },
];

pub fn def(kind: BrowserKind) -> &'static BrowserDef {
    BROWSERS
        .iter()
        .find(|d| d.kind == kind)
        .expect("known kind")
}

/// Detect installed browsers. `registry_exe` returns the App Paths
/// value for an exe name when present; `exists` probes the file
/// system. Registry wins (it reflects the real install), then the
/// candidate paths under each root. One entry per browser, in
/// BROWSERS order.
pub fn detect(
    roots: &[PathBuf],
    registry_exe: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&PathBuf) -> bool,
) -> Vec<DetectedBrowser> {
    let mut found = Vec::new();
    for def in BROWSERS {
        let mut hit = registry_exe(def.exe_name).filter(|p| exists(p));
        if hit.is_none() {
            'outer: for root in roots {
                for rel in def.rel_candidates {
                    // Candidates are Windows paths; join segment-wise
                    // so the model also works in Linux tests.
                    let mut p = root.clone();
                    for seg in rel.split('\\') {
                        p.push(seg);
                    }
                    if exists(&p) {
                        hit = Some(p);
                        break 'outer;
                    }
                }
            }
        }
        if let Some(exe_path) = hit {
            found.push(DetectedBrowser {
                kind: def.kind,
                name: def.name,
                exe_path,
            });
        }
    }
    found
}

/// What the Install button does for one browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallAction {
    /// Launch the browser at its extensions page; the user enables
    /// developer mode / drags the packaged .crx in. `package` is the
    /// full path shown in the instructions.
    OpenExtensionsPage {
        page: &'static str,
        package: PathBuf,
        /// Unpacked folder to select with "Load unpacked".
        folder: PathBuf,
    },
    /// Launch Firefox with the .xpi; Firefox shows its own install
    /// confirmation.
    OpenPackage {
        package: PathBuf,
        /// Unpacked folder (firefox/manifest.json inside it).
        folder: PathBuf,
    },
}

pub fn install_action(kind: BrowserKind, exe_dir: &Path) -> InstallAction {
    let d = def(kind);
    let package = exe_dir.join(d.package_file);
    let folder = exe_dir.join("extension").join(d.unpacked_dir);
    match d.extensions_page {
        Some(page) => InstallAction::OpenExtensionsPage {
            page,
            package,
            folder,
        },
        None => InstallAction::OpenPackage { package, folder },
    }
}

/// One-line instruction shown under each browser in the dialog.
pub fn instruction(kind: BrowserKind) -> &'static str {
    match kind {
        BrowserKind::Firefox => {
            "Install opens Firefox with the JDM add-on; confirm \"Add\" in Firefox. The unpacked folder also opened: about:debugging > Load Temporary Add-on > firefox\\manifest.json."
        }
        _ => "Install opens the extensions page and the extension folder. Turn on Developer mode, click Load unpacked, and select the chrome-edge folder shown. Browsers do not allow silent installs outside enterprise policy.",
    }
}

/// Persisted browser-integration state (`browser-integration.txt`
/// under %APPDATA%\JDM, beside the other clean-room state files).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowserIntegrationState {
    pub prompted: bool,
    /// Browser names the user clicked Install for.
    pub install_clicked: Vec<String>,
}

impl BrowserIntegrationState {
    pub fn generate(&self) -> String {
        let mut out = String::from("# JDM browser integration state\n");
        out.push_str(&format!("prompted={}\n", u8::from(self.prompted)));
        for name in &self.install_clicked {
            out.push_str(&format!("install-clicked={name}\n"));
        }
        out
    }

    pub fn parse(text: &str) -> Self {
        let mut state = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if let Some(v) = line.strip_prefix("prompted=") {
                state.prompted = v == "1";
            } else if let Some(name) = line.strip_prefix("install-clicked=") {
                if !name.is_empty() && !state.install_clicked.iter().any(|n| n == name) {
                    state.install_clicked.push(name.to_string());
                }
            }
        }
        state
    }

    pub fn mark_clicked(&mut self, name: &str) {
        if !self.install_clicked.iter().any(|n| n == name) {
            self.install_clicked.push(name.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn detect_registry_first_then_paths() {
        let roots = vec![
            PathBuf::from(r"C:\Program Files"),
            PathBuf::from(r"C:\Users\me\AppData\Local"),
        ];
        let existing: HashSet<PathBuf> = [
            PathBuf::from(r"D:\Browsers\chrome.exe"),
            roots[0]
                .join("Microsoft")
                .join("Edge")
                .join("Application")
                .join("msedge.exe"),
            roots[1].join("Programs").join("Opera").join("opera.exe"),
            roots[1]
                .join("BraveSoftware")
                .join("Brave-Browser")
                .join("Application")
                .join("brave.exe"),
        ]
        .into_iter()
        .collect();
        let found = detect(
            &roots,
            |exe| (exe == "chrome.exe").then(|| PathBuf::from(r"D:\Browsers\chrome.exe")),
            |p| existing.contains(p),
        );
        let names: Vec<_> = found.iter().map(|b| b.name).collect();
        assert_eq!(names, ["Google Chrome", "Microsoft Edge", "Opera", "Brave"]);
        assert_eq!(found[0].exe_path, PathBuf::from(r"D:\Browsers\chrome.exe"));
    }

    #[test]
    fn detect_none_and_stale_registry_ignored() {
        let found = detect(
            &[PathBuf::from(r"C:\Program Files")],
            |_| Some(PathBuf::from(r"C:\gone\chrome.exe")),
            |_| false,
        );
        assert!(found.is_empty());
    }

    #[test]
    fn install_actions_per_browser() {
        let dir = PathBuf::from(r"C:\Program Files\JDM");
        assert_eq!(
            install_action(BrowserKind::Chrome, &dir),
            InstallAction::OpenExtensionsPage {
                page: "chrome://extensions",
                package: dir.join("JDMChromeExt.crx"),
                folder: dir.join("extension").join("chrome-edge"),
            }
        );
        assert_eq!(
            install_action(BrowserKind::Firefox, &dir),
            InstallAction::OpenPackage {
                package: dir.join("jdmfirefox.xpi"),
                folder: dir.join("extension").join("firefox"),
            }
        );
        assert!(instruction(BrowserKind::Chrome).contains("Load unpacked"));
        assert!(instruction(BrowserKind::Firefox).contains("manifest.json"));
    }

    #[test]
    fn state_round_trip() {
        let mut s = BrowserIntegrationState {
            prompted: true,
            install_clicked: vec![],
        };
        s.mark_clicked("Google Chrome");
        s.mark_clicked("Google Chrome");
        s.mark_clicked("Mozilla Firefox");
        assert_eq!(BrowserIntegrationState::parse(&s.generate()), s);
        assert_eq!(
            BrowserIntegrationState::parse("junk\n"),
            BrowserIntegrationState::default()
        );
    }
}
