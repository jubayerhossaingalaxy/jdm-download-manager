//! Queue Properties + Category Properties pure models: defaults,
//! validation, and key/value (de)serialisation for the store.
//! Cross-platform and unit-tested; `win::dialogs` only binds controls.
//!
//! Persistence keys:
//! - queue: `queue.main.*` (single main queue in this phase; the name
//!   is editable so more queues can be added without a schema change)
//! - category folder: `cat.folder.<Name>` (same key the Options
//!   Categories tab already uses, so both dialogs stay in sync)
//! - category extensions: `cat.ext.<Name>`

use crate::grabber::normalize_extensions;
use crate::settings::SchedulerSettings;

/// What happens when the queue finishes. Executed by the main-window
/// timer when the queue drains (see `dialog_logic::QueueDrainTracker`):
/// RunProgram launches the configured program, ExitJdm quits, and
/// ShutdownPc only after the cancellable countdown (#51) — never
/// silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueCompleteAction {
    Nothing = 0,
    ShutdownPc = 1,
    RunProgram = 2,
    ExitJdm = 3,
}

impl QueueCompleteAction {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::ShutdownPc,
            2 => Self::RunProgram,
            3 => Self::ExitJdm,
            _ => Self::Nothing,
        }
    }
    pub const LABELS: [&'static str; 4] = [
        "Do nothing",
        "Shut down PC (asks first)",
        "Run a program",
        "Exit JDM",
    ];
}

/// Queue Properties dialog model. Saving it also mirrors the timing
/// fields into `SchedulerSettings`, which is what the main-window
/// timer actually drives — so these controls really take effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueProperties {
    pub name: String,
    pub enabled: bool,
    pub max_parallel: u32,
    pub start_minute: u16,
    pub stop_minute: Option<u16>,
    pub days_mask: u8, // bit0=Sunday .. bit6=Saturday
    /// Per-queue speed cap KB/s, 0 = unlimited. Carried into the
    /// engine adapter (engine field pending — see engine_adapter).
    pub speed_limit_kbps: u32,
    pub on_complete: QueueCompleteAction,
    pub run_program: String,
}

impl Default for QueueProperties {
    fn default() -> Self {
        Self {
            name: "Main queue".into(),
            enabled: false,
            max_parallel: 3,
            start_minute: 2 * 60,
            stop_minute: Some(6 * 60),
            days_mask: 0x7F,
            speed_limit_kbps: 0,
            on_complete: QueueCompleteAction::Nothing,
            run_program: String::new(),
        }
    }
}

impl QueueProperties {
    pub fn sanitized(mut self) -> Self {
        if self.name.trim().is_empty() {
            self.name = "Main queue".into();
        }
        self.name = self.name.trim().to_string();
        self.max_parallel = self.max_parallel.clamp(1, 32);
        self.start_minute %= 1440;
        self.stop_minute = self.stop_minute.map(|m| m % 1440);
        self.days_mask &= 0x7F;
        self.speed_limit_kbps = self.speed_limit_kbps.min(1_000_000);
        self.run_program = self.run_program.trim().to_string();
        self
    }

    pub fn validate(&self) -> Vec<&'static str> {
        let mut problems = Vec::new();
        if self.enabled && self.days_mask == 0 {
            problems.push("Pick at least one day, or turn the queue schedule off.");
        }
        if self.on_complete == QueueCompleteAction::RunProgram && self.run_program.is_empty() {
            problems.push("Choose the program to run when the queue finishes.");
        }
        problems
    }

    /// The scheduler view of this queue (what the timer enforces).
    pub fn to_scheduler(&self) -> SchedulerSettings {
        SchedulerSettings {
            enabled: self.enabled,
            start_minute: self.start_minute,
            stop_minute: self.stop_minute,
            days_mask: self.days_mask,
            max_parallel: self.max_parallel,
            shutdown_after_queue: self.on_complete == QueueCompleteAction::ShutdownPc,
        }
        .sanitized()
    }

    /// R8 (BUG-FN-22): timing fields (enabled, parallel cap, start /
    /// stop, days) live ONLY in the scheduler settings — the Queue
    /// Properties save used to write a second, stale copy that
    /// overwrote Scheduler ▸ Apply on the next save.
    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("queue.main.name", self.name.clone()),
            (
                "queue.main.speed_limit_kbps",
                self.speed_limit_kbps.to_string(),
            ),
            (
                "queue.main.on_complete",
                (self.on_complete as u32).to_string(),
            ),
            ("queue.main.run_program", self.run_program.clone()),
        ]
    }

    /// Load from the store; timing fields fall back to the current
    /// scheduler settings so the two dialogs never disagree on first
    /// open (before the queue keys exist).
    pub fn from_lookup<F: Fn(&str) -> Option<String>>(get: F, sched: &SchedulerSettings) -> Self {
        let d = Self::default();
        let n = |k: &str| get(k).and_then(|v| v.parse::<u32>().ok());
        Self {
            name: get("queue.main.name").unwrap_or(d.name),
            // R8 (BUG-FN-22): timing always comes from the scheduler —
            // one source of truth for both dialogs.
            enabled: sched.enabled,
            max_parallel: sched.max_parallel,
            start_minute: sched.start_minute,
            stop_minute: sched.stop_minute,
            days_mask: sched.days_mask,
            speed_limit_kbps: n("queue.main.speed_limit_kbps").unwrap_or(0),
            on_complete: QueueCompleteAction::from_u32(n("queue.main.on_complete").unwrap_or(0)),
            run_program: get("queue.main.run_program").unwrap_or_default(),
        }
        .sanitized()
    }
}

/// Category Properties dialog model: save folder + file extensions
/// for one category. Empty folder = the default download folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryProperties {
    pub name: String,
    pub folder: String,
    pub extensions: Vec<String>,
}

/// The six built-in categories (same names as the main window list
/// and `jdm_core::Category::defaults`).
pub const CATEGORY_NAMES: [&str; 6] = [
    "General",
    "Compressed",
    "Documents",
    "Music",
    "Programs",
    "Video",
];

impl CategoryProperties {
    /// Built-in defaults for a category (extensions from jdm-core).
    pub fn defaults_for(name: &str) -> Self {
        let extensions = jdm_core::Category::defaults()
            .into_iter()
            .find(|c| c.name == name)
            .map(|c| c.extensions)
            .unwrap_or_default();
        Self {
            name: name.to_string(),
            folder: String::new(),
            extensions,
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.folder = self.folder.trim().to_string();
        self.extensions = normalize_extensions(&self.extensions.join(" "));
        self
    }

    pub fn validate(&self) -> Vec<&'static str> {
        let mut problems = Vec::new();
        if !CATEGORY_NAMES.contains(&self.name.as_str()) {
            problems.push("Unknown category.");
        }
        // General is the catch-all: it needs no extensions. Every
        // other category with no extensions would never match a file.
        if self.name != "General" && self.extensions.is_empty() {
            problems.push("Add at least one file extension for this category.");
        }
        problems
    }

    pub fn extensions_text(&self) -> String {
        self.extensions.join(" ")
    }

    pub fn to_pairs(&self) -> Vec<(String, String)> {
        vec![
            (format!("cat.folder.{}", self.name), self.folder.clone()),
            (format!("cat.ext.{}", self.name), self.extensions.join(" ")),
        ]
    }

    pub fn from_lookup<F: Fn(&str) -> Option<String>>(name: &str, get: F) -> Self {
        let d = Self::defaults_for(name);
        Self {
            name: name.to_string(),
            folder: get(&format!("cat.folder.{name}")).unwrap_or_default(),
            extensions: match get(&format!("cat.ext.{name}")) {
                Some(text) => normalize_extensions(&text),
                None => d.extensions,
            },
        }
        .sanitized()
    }
}

/// Which category do these properties assign a file name to? First
/// category (in `CATEGORY_NAMES` order, General last as catch-all)
/// whose extension list contains the file's extension.
pub fn category_for_file<'a>(file_name: &str, cats: &'a [CategoryProperties]) -> Option<&'a str> {
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !ext.is_empty() {
        for cat in cats.iter().filter(|c| c.name != "General") {
            if cat.extensions.contains(&ext) {
                return Some(&cat.name);
            }
        }
    }
    cats.iter()
        .find(|c| c.name == "General")
        .map(|c| c.name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn map_of(pairs: Vec<(&'static str, String)>) -> HashMap<String, String> {
        pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    }

    #[test]
    fn queue_round_trip_and_scheduler_mirror() {
        let q = QueueProperties {
            name: "  Night queue ".into(),
            enabled: true,
            max_parallel: 99,
            start_minute: 23 * 60,
            stop_minute: None,
            days_mask: 0xFF,
            speed_limit_kbps: 512,
            on_complete: QueueCompleteAction::ShutdownPc,
            run_program: String::new(),
        }
        .sanitized();
        assert_eq!(q.name, "Night queue");
        assert_eq!(q.max_parallel, 32);
        assert_eq!(q.days_mask, 0x7F);
        let sched_view = SchedulerSettings {
            enabled: true,
            start_minute: 23 * 60,
            max_parallel: 32,
            ..Default::default()
        };
        // R8 (BUG-FN-22): the store round-trip carries only the
        // queue-owned fields; timing always mirrors the scheduler.
        let map = map_of(q.to_pairs());
        assert!(!map.contains_key("queue.main.enabled"));
        assert!(!map.contains_key("queue.main.days_mask"));
        let back = QueueProperties::from_lookup(|k| map.get(k).cloned(), &sched_view);
        assert_eq!(q.name, back.name);
        assert_eq!(q.speed_limit_kbps, back.speed_limit_kbps);
        assert_eq!(q.on_complete, back.on_complete);
        assert!(back.enabled);
        assert_eq!(back.max_parallel, 32);
        assert_eq!(back.start_minute, 23 * 60);
        let sched = q.to_scheduler();
        assert!(sched.enabled && sched.shutdown_after_queue && sched.stop_minute.is_none());
    }

    #[test]
    fn queue_falls_back_to_scheduler_and_validates() {
        let sched = SchedulerSettings {
            enabled: true,
            start_minute: 60,
            max_parallel: 5,
            ..Default::default()
        };
        let q = QueueProperties::from_lookup(|_| None, &sched);
        assert!(q.enabled);
        assert_eq!(q.start_minute, 60);
        assert_eq!(q.max_parallel, 5);
        let bad = QueueProperties {
            enabled: true,
            days_mask: 0,
            on_complete: QueueCompleteAction::RunProgram,
            ..Default::default()
        };
        assert_eq!(bad.validate().len(), 2);
    }

    #[test]
    fn category_round_trip_defaults_and_matching() {
        let mut cat = CategoryProperties::from_lookup("Video", |_| None);
        assert!(cat.extensions.contains(&"mp4".to_string())); // core default
        cat.folder = " D:\\Movies ".into();
        cat.extensions = normalize_extensions("MP4, .mkv webm");
        let cat = cat.sanitized();
        assert_eq!(cat.folder, "D:\\Movies");
        let map: HashMap<String, String> = cat.to_pairs().into_iter().collect();
        assert_eq!(
            cat,
            CategoryProperties::from_lookup("Video", |k| map.get(k).cloned())
        );
        assert!(cat.validate().is_empty());

        let empty = CategoryProperties {
            name: "Music".into(),
            folder: String::new(),
            extensions: Vec::new(),
        };
        assert_eq!(empty.validate().len(), 1);
        let general = CategoryProperties::defaults_for("General");
        assert!(general.validate().is_empty()); // catch-all needs none

        let cats: Vec<CategoryProperties> = CATEGORY_NAMES
            .iter()
            .map(|n| CategoryProperties::from_lookup(n, |_| None))
            .collect();
        assert_eq!(category_for_file("movie.MKV", &cats), Some("Video"));
        assert_eq!(category_for_file("setup.exe", &cats), Some("Programs"));
        assert_eq!(category_for_file("mystery.xyz", &cats), Some("General"));
        assert_eq!(category_for_file("noext", &cats), Some("General"));
    }
}
