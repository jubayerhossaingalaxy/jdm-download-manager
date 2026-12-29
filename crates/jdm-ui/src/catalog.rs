//! Sub-dialog catalog: all 110 inventory dialogs
//! (`docs/jdm-window-inventory.md` appendix — 106 main-app + 4
//! grabber functional equivalents, our own names) with an honest
//! status each, plus the pure spec + presets for the generic
//! message/properties dialog builder (`win::dialogs::show_generic`).
//!
//! Status meanings:
//! - `Implemented`: a dedicated dialog/tab with working controls.
//! - `Generic`: served by the generic builder preset below; the note
//!   says whether it is wired to a real action yet.
//! - `Catalogued`: listed so nothing is forgotten; not built yet.
//!   The note says what exists today (e.g. a saved-only setting).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogStatus {
    Implemented,
    Generic,
    Catalogued,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogGroup {
    MainApp,
    Grabber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: u16,
    pub name: &'static str,
    pub group: DialogGroup,
    pub status: DialogStatus,
    pub note: &'static str,
}

use DialogGroup::{Grabber, MainApp};
use DialogStatus::{Catalogued as C, Generic as G, Implemented as I};

const fn e(
    id: u16,
    name: &'static str,
    group: DialogGroup,
    status: DialogStatus,
    note: &'static str,
) -> CatalogEntry {
    CatalogEntry {
        id,
        name,
        group,
        status,
        note,
    }
}

/// All 110, in inventory order. Keep in sync with
/// `docs/jdm-window-inventory.md`; the test below pins the count,
/// the 106/4 split, and unique sequential ids.
pub const CATALOG: [CatalogEntry; 110] = [
    e(
        1,
        "Main Window",
        MainApp,
        I,
        "menu/toolbar/categories/table/status/tray",
    ),
    e(2, "Column Chooser", MainApp, C, ""),
    e(3, "Search Downloads", MainApp, C, ""),
    e(
        4,
        "Status Filter",
        MainApp,
        C,
        "category list filters by category/status groups only",
    ),
    e(5, "Sort Options", MainApp, C, ""),
    e(
        6,
        "Category Properties",
        MainApp,
        I,
        "folder + extensions, persisted cat.folder/cat.ext",
    ),
    e(
        7,
        "New Category",
        MainApp,
        C,
        "six built-in categories only",
    ),
    e(8, "Rename Category", MainApp, C, ""),
    e(
        9,
        "Delete Category Confirm",
        MainApp,
        G,
        "preset; no delete-category action yet",
    ),
    e(
        10,
        "Queue Properties",
        MainApp,
        I,
        "timing mirrors into Scheduler; persisted queue.main.*",
    ),
    e(
        11,
        "New Queue",
        MainApp,
        C,
        "single main queue; name is editable",
    ),
    e(
        12,
        "Rename Queue",
        MainApp,
        I,
        "name field in Queue Properties",
    ),
    e(
        13,
        "Delete Queue Confirm",
        MainApp,
        G,
        "preset; single queue cannot be deleted yet",
    ),
    e(
        14,
        "Download Properties",
        MainApp,
        G,
        "wired: Tasks > Properties (read-only fields)",
    ),
    e(
        15,
        "Download Advanced Properties",
        MainApp,
        G,
        "same generic properties view",
    ),
    e(16, "Move Download", MainApp, C, ""),
    e(
        17,
        "Delete Download Choice",
        MainApp,
        G,
        "wired: Delete key/menu, list-only or list+file",
    ),
    e(
        18,
        "Clear Completed Confirm",
        MainApp,
        G,
        "wired: Tasks > Clear completed",
    ),
    e(
        19,
        "Add Download",
        MainApp,
        I,
        "URL dialog; category folder + duplicate/file-exists checks",
    ),
    e(
        20,
        "Add Download Advanced",
        MainApp,
        C,
        "options defaults apply; no per-add advanced fields",
    ),
    e(21, "Batch Download Pattern", MainApp, C, ""),
    e(22, "Batch Preview", MainApp, C, ""),
    e(23, "Import URL List", MainApp, C, ""),
    e(24, "Import/Export Selection", MainApp, C, ""),
    e(
        25,
        "Clipboard Detected",
        MainApp,
        G,
        "preset; clipboard watching not wired yet",
    ),
    e(
        26,
        "Drag-Drop Confirm",
        MainApp,
        G,
        "preset; drag-drop not wired yet",
    ),
    e(
        27,
        "Save Path Picker",
        MainApp,
        C,
        "folder typed in Options/Category Properties",
    ),
    e(
        28,
        "Filename Conflict",
        MainApp,
        G,
        "wired on Add: overwrite/rename/resume/cancel",
    ),
    e(29, "Duplicate URL", MainApp, G, "wired on Add"),
    e(
        30,
        "Category Picker",
        MainApp,
        C,
        "category auto-picked from extension",
    ),
    e(
        31,
        "Start Later Queue Picker",
        MainApp,
        C,
        "scheduler queue is the only queue",
    ),
    e(
        32,
        "Download Authentication",
        MainApp,
        G,
        "wired on HTTP 401; credentials passed to engine, session-only",
    ),
    e(
        33,
        "Proxy Authentication",
        MainApp,
        G,
        "wired on HTTP 407; proxy credentials passed to engine",
    ),
    e(34, "Session Refresh", MainApp, C, ""),
    e(
        35,
        "Download Progress",
        MainApp,
        I,
        "Direct2D bar, pause/resume/cancel/open folder",
    ),
    e(
        36,
        "Segment Progress Detail",
        MainApp,
        C,
        "engine exposes no segment state to UI yet",
    ),
    e(
        37,
        "Progress Speed Limit",
        MainApp,
        C,
        "global limit in Options, enforced by engine",
    ),
    e(
        38,
        "Resume Choice",
        MainApp,
        G,
        "preset; resume button acts directly",
    ),
    e(
        39,
        "Cancel Confirm",
        MainApp,
        G,
        "wired: Progress > Cancel Download",
    ),
    e(
        40,
        "Download Complete",
        MainApp,
        G,
        "preset; tray balloon is the live notice",
    ),
    e(
        41,
        "Complete Actions",
        MainApp,
        C,
        "open folder from Progress dialog",
    ),
    e(
        42,
        "Generic Error",
        MainApp,
        G,
        "preset; errors show in table status + balloon",
    ),
    e(43, "Network Error", MainApp, G, "preset"),
    e(
        44,
        "HTTP Error",
        MainApp,
        G,
        "preset; 401/407 route to auth dialogs",
    ),
    e(45, "Disk Full Error", MainApp, G, "preset"),
    e(46, "File Locked Error", MainApp, G, "preset"),
    e(
        47,
        "Resume Unsupported",
        MainApp,
        G,
        "preset; engine falls back to single connection",
    ),
    e(48, "Expired Link Refresh", MainApp, G, "preset"),
    e(
        49,
        "Checksum Mismatch",
        MainApp,
        G,
        "preset; no checksum feature yet",
    ),
    e(50, "Post-Process Result", MainApp, C, ""),
    e(
        51,
        "Shutdown Countdown",
        MainApp,
        G,
        "preset; shutdown never runs without it (not wired)",
    ),
    e(
        52,
        "Post-Download Action",
        MainApp,
        G,
        "queue on-complete choice in Queue Properties",
    ),
    e(53, "Options Shell", MainApp, I, "10-tab dialog"),
    e(
        54,
        "Options General",
        MainApp,
        I,
        "incl. start-with-Windows registry wiring",
    ),
    e(55, "Options File Types", MainApp, I, "Downloads tab fields"),
    e(
        56,
        "File Type Edit",
        MainApp,
        G,
        "preset; types edited as one list",
    ),
    e(
        57,
        "Capture Exclusions",
        MainApp,
        I,
        "excluded-types field, persisted",
    ),
    e(
        58,
        "Options Save To",
        MainApp,
        I,
        "Categories tab + Category Properties",
    ),
    e(
        59,
        "Category Folder Edit",
        MainApp,
        I,
        "Options Categories tab / Category Properties",
    ),
    e(
        60,
        "Connection Count Settings",
        MainApp,
        I,
        "passed to engine per download",
    ),
    e(
        61,
        "Speed Limiter Settings",
        MainApp,
        I,
        "passed to engine speed_limit_bps",
    ),
    e(
        62,
        "Retry and Timeout Settings",
        MainApp,
        I,
        "saved + adapter; engine retry/timeout fields pending",
    ),
    e(
        63,
        "Connection and Proxy Settings",
        MainApp,
        I,
        "manual proxy passed to engine; system proxy not resolved yet",
    ),
    e(64, "Proxy Edit", MainApp, I, "Proxy tab host/port/mode"),
    e(
        65,
        "User-Agent Edit",
        MainApp,
        I,
        "saved + adapter; engine field pending",
    ),
    e(
        66,
        "Browser Integration Settings",
        MainApp,
        I,
        "choices persisted; extension unit wires capture",
    ),
    e(67, "Custom Browser Add", MainApp, G, "preset"),
    e(
        68,
        "Site Logins List",
        MainApp,
        C,
        "session-only credentials; nothing stored",
    ),
    e(
        69,
        "Site Login Edit",
        MainApp,
        G,
        "auth preset collects per session",
    ),
    e(
        70,
        "Dial-up/VPN Settings",
        MainApp,
        I,
        "connection-type choice, persisted",
    ),
    e(
        71,
        "Sounds and Events",
        MainApp,
        C,
        "checkbox persisted; no sound playback yet",
    ),
    e(
        72,
        "Notification Settings",
        MainApp,
        I,
        "tray balloons on complete/error",
    ),
    e(73, "Appearance Settings", MainApp, I, "dark mode"),
    e(
        74,
        "Language Selection",
        MainApp,
        C,
        "choice persisted; translation pack pending",
    ),
    e(75, "Hotkey Settings", MainApp, C, "fixed Ctrl+N / Delete"),
    e(
        76,
        "Clipboard Monitoring Settings",
        MainApp,
        C,
        "checkbox persisted; watcher not wired",
    ),
    e(77, "Video Capture Settings", MainApp, C, ""),
    e(
        78,
        "Advanced Settings",
        MainApp,
        I,
        "update check + reset defaults",
    ),
    e(
        79,
        "Scheduler Main",
        MainApp,
        I,
        "start/stop edge trigger in main timer",
    ),
    e(
        80,
        "Schedule Time Edit",
        MainApp,
        I,
        "Scheduler + Queue Properties",
    ),
    e(81, "Schedule Repeat Days", MainApp, I, "day checkboxes"),
    e(
        82,
        "Queue Start/Stop Rules",
        MainApp,
        I,
        "scheduler window drives queue",
    ),
    e(
        83,
        "Parallel Limit Settings",
        MainApp,
        I,
        "enforced on scheduler start",
    ),
    e(
        84,
        "Queue Completion Action",
        MainApp,
        I,
        "choice persisted; shutdown/run execution pending countdown",
    ),
    e(
        85,
        "Shutdown Options",
        MainApp,
        G,
        "choice in Queue Properties; countdown preset, not executed",
    ),
    e(
        86,
        "Run Program Action",
        MainApp,
        G,
        "program path persisted; execution pending",
    ),
    e(87, "Queue Order", MainApp, C, ""),
    e(88, "Schedule Conflict", MainApp, G, "preset"),
    e(89, "Timed Speed Limit", MainApp, C, ""),
    e(
        90,
        "Queue Summary",
        MainApp,
        G,
        "preset; status bar shows count/speed",
    ),
    e(
        91,
        "Video Download Panel",
        MainApp,
        C,
        "browser overlay, extension unit",
    ),
    e(92, "Video Quality Picker", MainApp, C, ""),
    e(93, "Audio/Video Track Picker", MainApp, C, ""),
    e(94, "Subtitle Picker", MainApp, C, ""),
    e(95, "Capture Exclusion Prompt", MainApp, G, "preset"),
    e(96, "Extension Repair", MainApp, G, "preset"),
    e(97, "Native Host Error", MainApp, G, "preset"),
    e(
        98,
        "Download All Links",
        MainApp,
        I,
        "Grabber results: Download All / Selected",
    ),
    e(
        99,
        "Registration",
        MainApp,
        I,
        "own flow; format check, fingerprint stored",
    ),
    e(100, "Trial Reminder", MainApp, G, "preset"),
    e(101, "Trial Expired", MainApp, G, "preset"),
    e(102, "Update Available", MainApp, G, "preset"),
    e(103, "Update Result", MainApp, G, "preset"),
    e(104, "About", MainApp, I, ""),
    e(105, "Tips", MainApp, G, "preset text dialog"),
    e(
        106,
        "Help and Diagnostics",
        MainApp,
        G,
        "preset; HTML help is its own unit",
    ),
    e(
        107,
        "Grabber Setup",
        Grabber,
        I,
        "URL + depth in Grabber dialog",
    ),
    e(
        108,
        "Grabber Filters",
        Grabber,
        I,
        "extensions + same-host filter",
    ),
    e(
        109,
        "Grabber Progress and Results",
        Grabber,
        I,
        "status line + results list, BFS to depth",
    ),
    e(
        110,
        "Grabber Download Selection",
        Grabber,
        I,
        "multi-select, Download Selected/All",
    ),
];

pub fn entry(id: u16) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|en| en.id == id)
}

/// (implemented, generic, catalogued) counts — evidence for reports,
/// computed from the table so the numbers can never drift from it.
pub fn status_counts() -> (usize, usize, usize) {
    let mut counts = (0, 0, 0);
    for en in &CATALOG {
        match en.status {
            DialogStatus::Implemented => counts.0 += 1,
            DialogStatus::Generic => counts.1 += 1,
            DialogStatus::Catalogued => counts.2 += 1,
        }
    }
    counts
}

// ---------------------------------------------------------------------
// Generic dialog spec + presets (builder lives in win::dialogs)
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericField {
    pub label: String,
    pub initial: String,
    pub password: bool,
    pub read_only: bool,
}

impl GenericField {
    pub fn new(label: &str, initial: &str) -> Self {
        Self {
            label: label.into(),
            initial: initial.into(),
            password: false,
            read_only: false,
        }
    }
    pub fn password(label: &str) -> Self {
        Self {
            label: label.into(),
            initial: String::new(),
            password: true,
            read_only: false,
        }
    }
    pub fn read_only(label: &str, value: &str) -> Self {
        Self {
            label: label.into(),
            initial: value.into(),
            password: false,
            read_only: true,
        }
    }
}

/// A simple modal: message + optional fields + a row of buttons.
/// The builder returns which button was pressed (None = closed) and
/// the field values in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericDialogSpec {
    pub title: String,
    pub message: String,
    pub fields: Vec<GenericField>,
    pub buttons: Vec<String>,
    /// Index of the default (Enter) button; clamped by the builder.
    pub default_button: usize,
}

impl GenericDialogSpec {
    pub fn new(title: &str, message: &str, buttons: &[&str]) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            fields: Vec::new(),
            buttons: buttons.iter().map(|b| b.to_string()).collect(),
            default_button: 0,
        }
    }
    pub fn with_fields(mut self, fields: Vec<GenericField>) -> Self {
        self.fields = fields;
        self
    }
    pub fn with_default(mut self, index: usize) -> Self {
        self.default_button = index;
        self
    }
}

/// #17 — wired to Delete. Buttons: 0 list only, 1 list+file, 2 cancel.
pub fn delete_download_choice(file_name: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Delete Download",
        &format!("Delete \"{file_name}\" from the download list?"),
        &["Delete from list", "Delete list + file", "Cancel"],
    )
    .with_default(2)
}

/// #9/#13/#18/#39 style yes/no confirm (default = No, safe side).
pub fn confirm(title: &str, message: &str, yes_label: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(title, message, &[yes_label, "Cancel"]).with_default(1)
}

/// #28 — wired on Add. Buttons: 0 overwrite, 1 rename, 2 resume, 3 cancel.
pub fn file_exists(file_name: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "File Already Exists",
        &format!("\"{file_name}\" already exists in the download folder."),
        &["Overwrite", "Rename automatically", "Resume", "Cancel"],
    )
    .with_default(1)
}

/// #29 — wired on Add. Buttons: 0 download anyway, 1 cancel.
pub fn duplicate_url(url: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Duplicate Download",
        &format!("This address is already in the download list:\n{url}"),
        &["Download anyway", "Cancel"],
    )
    .with_default(1)
}

/// #32/#33 — wired on HTTP 401/407. Fields: username, password.
/// Buttons: 0 OK, 1 cancel. Password is session-only, never stored.
pub fn auth_prompt(host: &str, proxy: bool) -> GenericDialogSpec {
    let (title, what) = if proxy {
        ("Proxy Authentication", "proxy")
    } else {
        ("Authentication Required", "site")
    };
    GenericDialogSpec::new(
        title,
        &format!("The {what} {host} asks for a username and password.\nKept for this session only, never saved to disk."),
        &["OK", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("Username:", ""),
        GenericField::password("Password:"),
    ])
}

/// #42-#49 error family. Buttons: 0 retry, 1 close.
pub fn error_dialog(title: &str, message: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(title, message, &["Retry", "Close"]).with_default(1)
}

/// #14/#15 — wired to Tasks > Properties (read-only fields).
pub fn properties(title: &str, fields: Vec<GenericField>) -> GenericDialogSpec {
    GenericDialogSpec::new(title, "", &["Close"]).with_fields(fields)
}

/// #51 — preset only; shutdown is never executed without this
/// countdown, and the countdown itself is not wired yet.
pub fn shutdown_countdown(seconds: u32) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Shutting Down",
        &format!("JDM will shut down the PC in {seconds} seconds because the queue finished."),
        &["Shut down now", "Cancel shutdown"],
    )
    .with_default(1)
}

/// #105 — tips text (our own words).
pub fn tips() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "JDM Tips",
        "• Ctrl+N adds a download. Double-click a row for progress.\n\
         • Options > Downloads sets connections (max 32) and speed limit.\n\
         • Scheduler starts and stops the queue at set times.\n\
         • Site Grabber collects every link from a page.\n\
         • Category Properties sets a save folder per file type.",
        &["Close"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_complete_110() {
        assert_eq!(CATALOG.len(), 110);
        for (i, en) in CATALOG.iter().enumerate() {
            assert_eq!(en.id as usize, i + 1, "ids sequential at {}", en.name);
            assert!(!en.name.is_empty());
            let want = if en.id <= 106 { MainApp } else { Grabber };
            assert_eq!(en.group, want, "group split at #{}", en.id);
        }
        let (implemented, generic, catalogued) = status_counts();
        assert_eq!(implemented + generic + catalogued, 110);
        // Phase-3 deliverables must be marked implemented.
        for id in [6, 10, 107, 108, 109, 110] {
            assert_eq!(entry(id).unwrap().status, I, "#{id}");
        }
        assert_eq!(entry(111), None);
    }

    #[test]
    fn presets_have_safe_defaults() {
        // Destructive choices never default to the destructive button.
        assert_eq!(delete_download_choice("a.zip").buttons.len(), 3);
        assert_eq!(delete_download_choice("a.zip").default_button, 2);
        assert_eq!(confirm("T", "M", "Delete").default_button, 1);
        assert_eq!(file_exists("a.zip").buttons.len(), 4);
        assert_eq!(duplicate_url("https://h/a").default_button, 1);
        let auth = auth_prompt("example.com", false);
        assert_eq!(auth.fields.len(), 2);
        assert!(auth.fields[1].password);
        assert!(auth_prompt("127.0.0.1", true).title.contains("Proxy"));
        assert_eq!(shutdown_countdown(30).default_button, 1);
        assert!(tips().message.contains("Grabber"));
    }
}
