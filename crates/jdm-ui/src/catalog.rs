//! Sub-dialog catalog: all 110 inventory dialogs
//! (`docs/jdm-window-inventory.md` appendix — 106 main-app + 4
//! grabber functional equivalents, our own names) with an honest
//! status each, plus the pure spec + presets for the generic
//! message/properties dialog builder (`win::dialogs::show_generic`).
//!
//! Status meanings:
//! - `Implemented`: a dedicated dialog/tab with working controls.
//! - `Generic`: served by a generic-builder preset below; the note
//!   says whether it is wired to a real action yet.
//! - `Catalogued`: listed so nothing is forgotten; not built yet.
//!   Phase 4 brought this to zero: every dialog is at least a
//!   preset, and most are wired (the note says which).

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
use DialogStatus::{Generic as G, Implemented as I};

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
    e(
        2,
        "Column Chooser",
        MainApp,
        G,
        "wired: View > Column Chooser, mask persisted ui.columns, widths applied",
    ),
    e(
        3,
        "Search Downloads",
        MainApp,
        G,
        "wired: View > Search Downloads, filters name/url/category/status",
    ),
    e(
        4,
        "Status Filter",
        MainApp,
        G,
        "wired: View > Status Filter on the download list",
    ),
    e(
        5,
        "Sort Options",
        MainApp,
        G,
        "wired: View > Sort Options (queue/name/size/status/date/category)",
    ),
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
        G,
        "wired: Downloads > New Category, custom list persisted + shown in left list",
    ),
    e(
        8,
        "Rename Category",
        MainApp,
        G,
        "wired: Downloads > Rename Category (custom categories; built-ins keep names)",
    ),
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
        G,
        "preset wired to Queue Properties; single main queue, no second queue yet",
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
    e(
        16,
        "Move Download",
        MainApp,
        G,
        "wired: Tasks > Move Download, file moved + folder override persisted",
    ),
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
        G,
        "wired: Tasks > Add Download (Advanced): folder/category/connections/start",
    ),
    e(
        21,
        "Batch Download Pattern",
        MainApp,
        G,
        "wired: Tasks > Add Batch Download, [001-010] pattern expanded",
    ),
    e(
        22,
        "Batch Preview",
        MainApp,
        G,
        "wired: preview list before a batch download is added",
    ),
    e(
        23,
        "Import URL List",
        MainApp,
        G,
        "wired: Tasks > Import URL List from a text file, parse + dedupe",
    ),
    e(
        24,
        "Import/Export Selection",
        MainApp,
        G,
        "wired: Tasks > Export/Import URL List (visible list to/from text file)",
    ),
    e(
        25,
        "Clipboard Detected",
        MainApp,
        G,
        "wired: clipboard watcher prompts when a download link is copied",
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
        G,
        "wired: Downloads > Save Path, typed folder persisted as default (no native picker yet)",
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
        G,
        "wired: Tasks > Category Picker assigns selected download, persisted override",
    ),
    e(
        31,
        "Start Later Queue Picker",
        MainApp,
        G,
        "wired: Tasks > Start Later, delay/time persisted, timer starts it",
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
    e(
        34,
        "Session Refresh",
        MainApp,
        G,
        "wired: Tasks > Refresh Session Link, new URL persisted + resume",
    ),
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
        G,
        "wired read-only: equal-share estimate; engine exposes no per-segment state yet",
    ),
    e(
        37,
        "Progress Speed Limit",
        MainApp,
        G,
        "wired: Tasks > Speed Limit, persisted global cap for next start/resume",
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
        G,
        "wired: Tasks > Complete Actions (open file/folder, delete from list)",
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
    e(
        50,
        "Post-Process Result",
        MainApp,
        G,
        "wired: shown after queue Run-Program action with its result",
    ),
    e(
        51,
        "Shutdown Countdown",
        MainApp,
        I,
        "dedicated cancellable countdown dialog before any shutdown; Esc/X cancels",
    ),
    e(
        52,
        "Post-Download Action",
        MainApp,
        G,
        "wired: queue on-complete choice executed when queue drains",
    ),
    e(
        53,
        "Options Shell",
        MainApp,
        I,
        "Configuration dialog, two-row 9 tabs (owner reference)",
    ),
    e(
        54,
        "Options General",
        MainApp,
        I,
        "Browser/System Integration: capture checklist, Restart, Keys/Edit/Edit",
    ),
    e(
        55,
        "Options File Types",
        MainApp,
        I,
        "File types tab fields",
    ),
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
        "Save to tab + Category Properties",
    ),
    e(
        59,
        "Category Folder Edit",
        MainApp,
        I,
        "Options Save to tab / Category Properties",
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
        "manual + system proxy resolved by engine",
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
        G,
        "wired: Downloads > Site Logins, session hosts/users only, clear button",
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
        G,
        "wired: Downloads > Sounds and Events, persisted + beep on complete/error",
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
        G,
        "wired: Downloads > Language, choice persisted; translation pack pending",
    ),
    e(
        75,
        "Hotkey Settings",
        MainApp,
        G,
        "wired: Downloads > Hotkey Settings, Ctrl+letter + Delete toggle persisted",
    ),
    e(
        76,
        "Clipboard Monitoring Settings",
        MainApp,
        G,
        "wired: Downloads > Clipboard Monitoring, persisted + timer watcher prompts on copied link",
    ),
    e(
        77,
        "Video Capture Settings",
        MainApp,
        G,
        "wired: Downloads > Video Capture Settings persisted; browser overlay is extension unit",
    ),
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
        "choice persisted and executed on queue drain (countdown for shutdown)",
    ),
    e(
        85,
        "Shutdown Options",
        MainApp,
        G,
        "wired: shutdown choice + dedicated countdown #51, never silent",
    ),
    e(
        86,
        "Run Program Action",
        MainApp,
        G,
        "wired: program launched on queue drain, result shown in #50",
    ),
    e(
        87,
        "Queue Order",
        MainApp,
        G,
        "wired: Downloads > Queue Order move up/down, order persisted + respected on start",
    ),
    e(88, "Schedule Conflict", MainApp, G, "preset"),
    e(
        89,
        "Timed Speed Limit",
        MainApp,
        G,
        "wired: Downloads > Timed Speed Limit, window persisted, cap applied at download start",
    ),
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
        G,
        "preset; browser overlay is the extension unit, settings in #77",
    ),
    e(
        92,
        "Video Quality Picker",
        MainApp,
        G,
        "preset + pure quality picker tested; no video source in desktop UI yet",
    ),
    e(
        93,
        "Audio/Video Track Picker",
        MainApp,
        G,
        "preset + pure track picker tested; no video source in desktop UI yet",
    ),
    e(
        94,
        "Subtitle Picker",
        MainApp,
        G,
        "preset + pure subtitle picker tested; no video source in desktop UI yet",
    ),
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

/// #51 text shared with the dedicated countdown dialog
/// (`win::dialogs::show_shutdown_countdown`); shutdown is never
/// executed without that cancellable countdown.
pub fn shutdown_countdown(seconds: u32) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Shutting Down",
        &format!("JDM will shut down the PC in {seconds} seconds because the queue finished."),
        &["Shut down now", "Cancel shutdown"],
    )
    .with_default(1)
}

pub const TIPS: [&str; 7] = [
    "Ctrl+N adds a download. Double-click a row to see its progress.",
    "Options > Downloads sets connections (max 32) and the speed limit.",
    "Scheduler starts and stops the queue at the times you set.",
    "Site Grabber collects every link from a page in one go.",
    "Category Properties sets a save folder for each file type.",
    "Right-click a download to move it to another queue or category.",
    "The browser extension can send downloads and videos to JDM.",
];

/// Tip of the Day dialog (own words, rotates by day index).
pub fn tip_of_day(day: usize) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Tip of the Day",
        TIPS[day % TIPS.len()],
        &["Next Tip", "Close"],
    )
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

// ---------------------------------------------------------------------
// Phase 4 presets (#2-#5, #7, #8, #11, #16, #20-#24, #27, #30, #31,
// #34, #36, #37, #41, #50, #68, #71, #74-#77, #87, #89, #91-#94).
// Pure specs; win.rs wires the answers to real actions. Button
// indices are documented per preset — index 0 is the main action
// unless noted, and destructive defaults stay on Cancel.
// ---------------------------------------------------------------------

/// #2 — field: visible column names. Buttons: 0 Apply, 1 Show all, 2 Cancel.
pub fn column_chooser(current_text: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Column Chooser",
        "Type the columns to show, separated by commas.\nAvailable: File Name, Q, Size, Status, Time Left, Transfer Rate, Last Try, Description.\nFile Name always stays visible.",
        &["Apply", "Show all", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Columns:", current_text)])
}

/// #3 — field: search text. Buttons: 0 Search, 1 Clear, 2 Cancel.
pub fn search_downloads(current: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Search Downloads",
        "Show only downloads whose name, address, category or status contains this text.",
        &["Search", "Clear search", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Search:", current)])
}

/// #4 — field: status name. Buttons: 0 Apply, 1 Show all, 2 Cancel.
pub fn status_filter(current: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Status Filter",
        "Show only downloads with this status:\nall, unfinished, finished, queued, downloading, paused, complete, error, stopped.",
        &["Apply", "Show all", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Status:", current)])
}

/// #5 — fields: sort key, direction. Buttons: 0 Apply, 1 Cancel.
pub fn sort_options(key: &str, direction: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Sort Options",
        "Sort the download list by: queue, name, size, status, date or category.\nDirection: asc or desc. Queue order is your manual order (Downloads > Queue Order).",
        &["Apply", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("Sort by:", key),
        GenericField::new("Direction:", direction),
    ])
}

/// #7 — field: new category name. Buttons: 0 Create, 1 Cancel.
pub fn new_category() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "New Category",
        "Create your own category. It appears in the left list, and you can file downloads into it with Tasks > Category Picker.",
        &["Create", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Name:", "")])
}

/// #8 — fields: current (custom) name, new name. Buttons: 0 Rename, 1 Cancel.
pub fn rename_category(current: &str, customs: &[String]) -> GenericDialogSpec {
    let list = if customs.is_empty() {
        "You have no custom categories yet (Downloads > New Category).".to_string()
    } else {
        format!("Your categories: {}.", customs.join(", "))
    };
    GenericDialogSpec::new(
        "Rename Category",
        &format!("Only categories you created can be renamed; the built-in ones keep their names.\n{list}"),
        &["Rename", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("Current:", current),
        GenericField::new("New name:", ""),
    ])
}

/// #11 — preset: JDM has one main queue in this phase.
/// Buttons: 0 Open Queue Properties, 1 Cancel.
pub fn new_queue() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "New Queue",
        "JDM currently runs one main queue, so a second queue cannot be created yet.\nYou can rename the main queue and set its schedule, parallel limit and finish action in Queue Properties.",
        &["Queue Properties", "Cancel"],
    )
}

/// #16 — field: destination folder. Buttons: 0 Move, 1 Cancel.
pub fn move_download(file_name: &str, current_folder: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Move Download",
        &format!("Move \"{file_name}\" to another folder. The file on disk is moved too (if it exists), and Resume will continue it there."),
        &["Move", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Folder:", current_folder)])
}

/// #20 — fields: URL, folder, category, connections, description.
/// Buttons: 0 Download now, 1 Start later (queue), 2 Cancel.
/// Empty folder/category/connections = defaults.
pub fn add_download_advanced() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Add Download (Advanced)",
        "Leave folder, category or connections empty to use your defaults.\n\"Add to queue\" saves the download without starting it; start it later with Resume, the Scheduler, or Tasks > Start Later.",
        &["Download now", "Add to queue", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("URL:", ""),
        GenericField::new("Folder:", ""),
        GenericField::new("Category:", ""),
        GenericField::new("Connections:", ""),
        GenericField::new("Description:", ""),
    ])
}

/// #21 — field: batch pattern. Buttons: 0 Preview, 1 Cancel.
pub fn batch_pattern() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Batch Download",
        "Write the address with a number range in brackets, for example:\nhttps://example.com/file[001-010].zip\nThat makes file001.zip up to file010.zip (max 500 at a time). You will see a preview before anything is added.",
        &["Preview", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Address:", "https://")])
}

/// #22 — preview list. Buttons: 0 Download all, 1 Add to queue, 2 Cancel (default).
pub fn batch_preview(urls: &[String]) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Batch Preview",
        &format!(
            "{} address(es) will be added:\n{}",
            urls.len(),
            crate::dialog_logic::batch_preview_text(urls, 12)
        ),
        &["Download all", "Add to queue", "Cancel"],
    )
    .with_default(2)
}

/// #23 — field: text-file path. Buttons: 0 Import, 1 Cancel.
pub fn import_url_list() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Import URL List",
        "Type the path of a text file with one download address per line.\nBlank lines and lines starting with # are skipped; duplicates are removed. Imported downloads are added to the queue, not started.",
        &["Import", "Cancel"],
    )
    .with_fields(vec![GenericField::new("File:", "")])
}

/// #24 — field: text-file path. Buttons: 0 Export visible list, 1 Import, 2 Cancel.
pub fn import_export_selection() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Import / Export List",
        "Export writes the addresses currently shown in the list to a text file (one per line). Import reads such a file back into the queue.",
        &["Export list", "Import list", "Cancel"],
    )
    .with_fields(vec![GenericField::new("File:", "")])
}

/// #25 — clipboard link detected. Buttons: 0 Download, 1 Ignore (default).
pub fn clipboard_detected(url: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Download Link Copied",
        &format!("You copied a download address:\n{url}\n\nDownload it with JDM? (Turn this off in Downloads > Clipboard Monitoring.)"),
        &["Download", "Ignore"],
    )
    .with_default(1)
}

/// #27 — field: default save folder. Buttons: 0 Save, 1 Use default, 2 Cancel.
pub fn save_path_picker(current: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Save Path",
        "Default folder for new downloads (category folders still win for their types).\nType the full path; the folder is created if it does not exist.",
        &["Save", "Use default", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Folder:", current)])
}

/// #30 — field: category name. Buttons: 0 Assign, 1 Cancel.
pub fn category_picker(file_name: &str, current: &str, available: &[String]) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Category Picker",
        &format!(
            "File \"{file_name}\" into a category.\nAvailable: {}.",
            available.join(", ")
        ),
        &["Assign", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Category:", current)])
}

/// #31 — field: delay minutes or HH:MM. Buttons: 0 Schedule, 1 Cancel.
pub fn start_later(file_name: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Start Later",
        &format!("Start \"{file_name}\" later. Enter minutes from now (for example 30) or a clock time (for example 02:30; tomorrow if that time already passed today)."),
        &["Schedule", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Start in/at:", "30")])
}

/// #34 — field: fresh URL. Buttons: 0 Use new link + Resume, 1 Cancel.
pub fn session_refresh(file_name: &str, old_url: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Refresh Session Link",
        &format!("Some sites give links that expire. Paste a fresh link for \"{file_name}\" and JDM will continue the same download from it.\nOld address: {old_url}"),
        &["Use new link", "Cancel"],
    )
    .with_fields(vec![GenericField::new("New URL:", "")])
}

/// #36 — read-only segment estimate lines. Buttons: 0 Close.
pub fn segment_detail(file_name: &str, lines: &[String]) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Segment Progress",
        &format!(
            "\"{file_name}\" — per-connection progress.\nThe engine does not report live per-segment state yet, so this is an equal-share estimate across connections, not measured segment data.\n{}",
            lines.join("\n")
        ),
        &["Close"],
    )
}

/// #37 — field: KB/s. Buttons: 0 Apply, 1 Unlimited, 2 Cancel.
pub fn progress_speed_limit(current_kbps: u32) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Speed Limit",
        "Limit total download speed (KB/s, 0 = unlimited).\nApplies to downloads started or resumed after this change; running downloads keep the limit they started with.",
        &["Apply", "Unlimited", "Cancel"],
    )
    .with_fields(vec![GenericField::new(
        "Limit KB/s:",
        &current_kbps.to_string(),
    )])
}

/// #41 — Buttons: 0 Open file, 1 Open folder, 2 Delete from list, 3 Close.
pub fn complete_actions(file_name: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Download Complete",
        &format!("\"{file_name}\" is finished. What next?"),
        &["Open file", "Open folder", "Delete from list", "Close"],
    )
    .with_default(3)
}

/// #50 — result of a post-download action (queue Run-Program).
/// Buttons: 0 Close.
pub fn post_process_result(action: &str, ok: bool, detail: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        if ok {
            "Post-Download Action Done"
        } else {
            "Post-Download Action Failed"
        },
        &format!("{action}\n{detail}"),
        &["Close"],
    )
}

/// #68 — session logins list. Buttons: 0 Clear session logins, 1 Close (default).
pub fn site_logins(list_text: &str) -> GenericDialogSpec {
    GenericDialogSpec::new("Site Logins", list_text, &["Clear logins", "Close"]).with_default(1)
}

/// #71 — Buttons: 0 Sounds on, 1 Sounds off, 2 Test sound, 3 Close.
/// Fields: complete yes/no, error yes/no (read when Sounds on/off pressed).
pub fn sounds_and_events(master: bool, on_complete: bool, on_error: bool) -> GenericDialogSpec {
    let yn = |v: bool| if v { "yes" } else { "no" };
    GenericDialogSpec::new(
        "Sounds and Events",
        &format!(
            "Sounds are currently {}. A short beep plays when a download completes, fails, or the queue finishes.\nSet the per-event choices below (yes/no), then press Sounds on or Sounds off to save.",
            if master { "ON" } else { "OFF" }
        ),
        &["Sounds on", "Sounds off", "Test sound", "Close"],
    )
    .with_fields(vec![
        GenericField::new("On complete:", yn(on_complete)),
        GenericField::new("On error:", yn(on_error)),
    ])
    .with_default(3)
}

/// #74 — Buttons: 0 English, 1 বাংলা, 2 Cancel.
pub fn language_selection(current: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Language",
        &format!("Current language: {current}.\nYour choice is saved now; the interface translation arrives with the language pack."),
        &["English", "বাংলা", "Cancel"],
    )
    .with_default(2)
}

/// #75 — fields: add-download letter, delete yes/no.
/// Buttons: 0 Save, 1 Cancel.
pub fn hotkey_settings(add_letter: &str, delete_enabled: bool) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Hotkey Settings",
        "Add-download hotkey is Ctrl + one letter (A-Z).\nDelete key removes the selected download (with the usual confirmation) when enabled.",
        &["Save", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("Ctrl +", add_letter),
        GenericField::new(
            "Delete key:",
            if delete_enabled { "yes" } else { "no" },
        ),
    ])
}

/// #76 — Buttons: 0 Watch clipboard, 1 Stop watching, 2 Cancel.
pub fn clipboard_settings(watching: bool) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Clipboard Monitoring",
        &format!(
            "Clipboard watching is currently {}.\nWhen on, copying a download address (http/https/ftp link) makes JDM ask whether to download it. Nothing is downloaded without your click.",
            if watching { "ON" } else { "OFF" }
        ),
        &["Watch clipboard", "Stop watching", "Cancel"],
    )
    .with_default(2)
}

/// #77 — fields: enabled yes/no, min size MB, formats.
/// Buttons: 0 Save, 1 Cancel.
pub fn video_capture_settings(enabled: bool, min_mb: u32, formats: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Video Capture Settings",
        "Settings for the browser video-download panel (the panel itself comes with the browser extension).\nOnly videos at least this size, in these formats, will offer a download button.",
        &["Save", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("Enabled:", if enabled { "yes" } else { "no" }),
        GenericField::new("Min size MB:", &min_mb.to_string()),
        GenericField::new("Formats:", formats),
    ])
}

/// #87 — Buttons: 0 Move up, 1 Move down, 2 Close.
pub fn queue_order(file_name: &str, position: usize, total: usize) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Queue Order",
        &format!(
            "\"{file_name}\" is number {} of {} in the queue.\nQueue order decides what Resume All and the Scheduler start first (with Sort = queue).",
            position + 1,
            total
        ),
        &["Move up", "Move down", "Close"],
    )
    .with_default(2)
}

/// #89 — fields: enabled yes/no, start HH:MM, stop HH:MM, limit KB/s.
/// Buttons: 0 Save, 1 Cancel.
pub fn timed_speed_limit(
    enabled: bool,
    start_hhmm: &str,
    stop_hhmm: &str,
    kbps: u32,
) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Timed Speed Limit",
        "Cap download speed during a daily time window (for example 23:00 to 06:00; the window may pass midnight).\nApplies to downloads started inside the window.",
        &["Save", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("Enabled:", if enabled { "yes" } else { "no" }),
        GenericField::new("From:", start_hhmm),
        GenericField::new("To:", stop_hhmm),
        GenericField::new("Limit KB/s:", &kbps.to_string()),
    ])
}

/// #91 — preset: the panel lives in the browser extension.
/// Buttons: 0 Video settings, 1 Close.
pub fn video_download_panel() -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Video Download Panel",
        "The video download button appears on web pages through the JDM browser extension, which is its own unit.\nYou can already set which videos it should offer (size and formats) in Video Capture Settings.",
        &["Video settings", "Close"],
    )
    .with_default(1)
}

/// #92 — preset quality picker. Buttons: one per quality is not
/// possible in the generic builder, so qualities are a field the
/// extension will pre-fill; index 0 = Use best under cap, 1 = Cancel.
pub fn video_quality_picker(qualities_text: &str, max_height: u32) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Video Quality",
        "Available qualities (label:bitrate-kbps). JDM picks the best one at or under your height cap.",
        &["Use quality", "Cancel"],
    )
    .with_fields(vec![
        GenericField::new("Qualities:", qualities_text),
        GenericField::new("Max height:", &max_height.to_string()),
    ])
}

/// #93 — preset track picker (extension feeds the track list).
pub fn track_picker(tracks_text: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Audio / Video Tracks",
        "Tracks for this video (id|kind|language|label, one per line in the extension).\nJDM defaults to the first video track plus the first audio track.",
        &["Use defaults", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Tracks:", tracks_text)])
}

/// #94 — preset subtitle picker (extension feeds the track list).
pub fn subtitle_picker(preferred_language: &str) -> GenericDialogSpec {
    GenericDialogSpec::new(
        "Subtitles",
        "Preferred subtitle language (for example bn or en). JDM picks a matching subtitle track when the video offers one.",
        &["Save", "Cancel"],
    )
    .with_fields(vec![GenericField::new("Language:", preferred_language)])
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
        // Phase 4: zero Catalogued remaining. 37 dedicated (incl.
        // the #51 shutdown countdown), 73 generic presets.
        assert_eq!((implemented, generic, catalogued), (37, 73, 0));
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
        assert_eq!(tip_of_day(0).title, "Tip of the Day");
        assert_ne!(tip_of_day(0).message, tip_of_day(1).message);
    }

    #[test]
    fn phase4_presets_exist_with_safe_defaults() {
        // Every Phase-4 dialog has a real preset spec.
        let specs = [
            column_chooser("File Name"),
            search_downloads(""),
            status_filter("All"),
            sort_options("queue", "asc"),
            new_category(),
            rename_category("", &[]),
            new_queue(),
            move_download("a.zip", "C:\\DL"),
            add_download_advanced(),
            batch_pattern(),
            batch_preview(&["https://h/a.zip".into()]),
            import_url_list(),
            import_export_selection(),
            clipboard_detected("https://h/a.zip"),
            save_path_picker(""),
            category_picker("a.zip", "General", &["General".into()]),
            start_later("a.zip"),
            session_refresh("a.zip", "https://h/old"),
            segment_detail("a.zip", &["1: 0".into()]),
            progress_speed_limit(0),
            complete_actions("a.zip"),
            post_process_result("Run program", true, "started"),
            site_logins("none"),
            sounds_and_events(true, true, true),
            language_selection("English"),
            hotkey_settings("N", true),
            clipboard_settings(true),
            video_capture_settings(true, 1, "mp4"),
            queue_order("a.zip", 0, 3),
            timed_speed_limit(false, "23:00", "06:00", 256),
            video_download_panel(),
            video_quality_picker("720p:2500", 720),
            track_picker("v1|video||720p"),
            subtitle_picker("bn"),
        ];
        assert_eq!(specs.len(), 34); // 33 Phase-4 + #25 clipboard prompt
        for spec in &specs {
            assert!(!spec.title.is_empty());
            assert!(!spec.buttons.is_empty());
            assert!(spec.default_button < spec.buttons.len(), "{}", spec.title);
        }
        // Destructive / surprising actions never default to firing.
        assert_eq!(batch_preview(&[]).default_button, 2);
        assert_eq!(clipboard_detected("https://h/a").default_button, 1);
        assert_eq!(complete_actions("a.zip").default_button, 3);
        assert_eq!(site_logins("x").default_button, 1);
        assert_eq!(add_download_advanced().fields.len(), 5);
        assert_eq!(
            timed_speed_limit(false, "23:00", "06:00", 1).fields.len(),
            4
        );
    }
}
