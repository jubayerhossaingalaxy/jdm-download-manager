//! JDM core types: downloads, categories, status, events. Own clean-room code.

use std::fmt;

pub mod state_data;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_CONNECTIONS: u32 = 32;
pub const DEFAULT_CONNECTIONS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DownloadId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    Queued,
    Probing,
    Downloading,
    Paused,
    Complete,
    Error,
    Stopped,
}

impl DownloadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Probing => "Probing",
            Self::Downloading => "Downloading",
            Self::Paused => "Paused",
            Self::Complete => "Complete",
            Self::Error => "Error",
            Self::Stopped => "Stopped",
        }
    }
    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "Probing" => Self::Probing,
            "Downloading" => Self::Downloading,
            "Paused" => Self::Paused,
            "Complete" => Self::Complete,
            "Error" => Self::Error,
            "Stopped" => Self::Stopped,
            _ => Self::Queued,
        }
    }
}
impl fmt::Display for DownloadStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub folder: String,
    pub extensions: Vec<String>,
}

impl Category {
    pub fn defaults() -> Vec<Category> {
        let mk = |id, name: &str, exts: &[&str]| Category {
            id,
            name: name.to_string(),
            folder: name.to_string(),
            extensions: exts.iter().map(|s| s.to_string()).collect(),
        };
        vec![
            mk(1, "General", &[]),
            mk(
                2,
                "Compressed",
                &["zip", "rar", "7z", "gz", "xz", "bz2", "tar"],
            ),
            mk(
                3,
                "Documents",
                &[
                    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "epub",
                ],
            ),
            mk(4, "Music", &["mp3", "flac", "wav", "ogg", "m4a", "aac"]),
            mk(5, "Programs", &["exe", "msi", "apk", "iso", "dmg"]),
            mk(6, "Video", &["mp4", "mkv", "avi", "mov", "webm", "wmv"]),
        ]
    }
}

/// Pick a default category name from a file name's extension.
pub fn category_for_filename(file_name: &str) -> &'static str {
    let ext = file_name
        .rsplit('.')
        .next()
        .filter(|e| *e != file_name)
        .unwrap_or("")
        .to_ascii_lowercase();
    for cat in Category::defaults() {
        if cat.extensions.contains(&ext) {
            // leak-free: names are from a fixed set, map back to static
            return match cat.id {
                2 => "Compressed",
                3 => "Documents",
                4 => "Music",
                5 => "Programs",
                6 => "Video",
                _ => "General",
            };
        }
    }
    "General"
}

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadItem {
    pub id: DownloadId,
    pub url: String,
    pub file_name: String,
    pub folder: String,
    pub category: String,
    pub size: Option<u64>,
    pub downloaded: u64,
    pub status: DownloadStatus,
    pub connections: u32,
    pub resumable: bool,
    pub description: String,
    /// Page that offered the download (browser capture), if known.
    /// Sent as the Referer header; never persisted to logs.
    pub referer: Option<String>,
    pub last_try_unix: i64,
}

impl DownloadItem {
    pub fn new(
        url: impl Into<String>,
        file_name: impl Into<String>,
        folder: impl Into<String>,
    ) -> Self {
        let file_name = file_name.into();
        let category = category_for_filename(&file_name).to_string();
        Self {
            id: DownloadId(0),
            url: url.into(),
            file_name,
            folder: folder.into(),
            category,
            size: None,
            downloaded: 0,
            status: DownloadStatus::Queued,
            connections: DEFAULT_CONNECTIONS,
            resumable: false,
            description: String::new(),
            referer: None,
            last_try_unix: 0,
        }
    }
    pub fn percent(&self) -> f64 {
        progress_percent(self.downloaded, self.size, self.status)
    }
    pub fn effective_size(&self) -> Option<u64> {
        effective_total(self.downloaded, self.size, self.status)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Added(DownloadId),
    Progress {
        id: DownloadId,
        downloaded: u64,
        total: Option<u64>,
        bytes_per_sec: f64,
    },
    StatusChanged {
        id: DownloadId,
        status: DownloadStatus,
    },
    Completed(DownloadId),
    Failed {
        id: DownloadId,
        message: String,
    },
}

/// Total to display: a finished download's real size is what arrived,
/// even when the server never sent Content-Length (chunked response).
pub fn effective_total(downloaded: u64, total: Option<u64>, status: DownloadStatus) -> Option<u64> {
    match total {
        Some(t) if t > 0 => Some(t.max(downloaded.min(t))),
        _ if status == DownloadStatus::Complete => Some(downloaded),
        _ => None,
    }
}
pub fn progress_percent(downloaded: u64, total: Option<u64>, status: DownloadStatus) -> f64 {
    if status == DownloadStatus::Complete {
        return 100.0;
    }
    match total {
        Some(t) if t > 0 => (downloaded as f64 / t as f64 * 100.0).clamp(0.0, 100.0),
        _ => 0.0,
    }
}
pub fn progress_fraction(
    downloaded: u64,
    total: Option<u64>,
    status: DownloadStatus,
) -> Option<f32> {
    if status == DownloadStatus::Complete {
        return Some(1.0);
    }
    total
        .filter(|t| *t > 0)
        .map(|t| (downloaded as f64 / t as f64).clamp(0.0, 1.0) as f32)
}
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.2} {}", UNITS[i])
    }
}

pub fn format_speed(bytes_per_sec: f64) -> String {
    if bytes_per_sec <= 0.0 {
        return "0 B/s".to_string();
    }
    format!("{}/s", format_size(bytes_per_sec as u64))
}

pub fn format_eta(remaining_bytes: u64, bytes_per_sec: f64) -> String {
    if bytes_per_sec <= 0.0 {
        return "--:--".to_string();
    }
    let secs = (remaining_bytes as f64 / bytes_per_sec).ceil() as u64;
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// File name from a URL path (query stripped, percent-decoding for common cases).
pub fn file_name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    sanitize_file_name(&percent_decode(last))
}

fn hex_val(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        _ => b - b'A' + 10,
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // BUG-CORE-01 (reproduced): the old code sliced the STRING at
        // i+1..i+3, which panics when a '%' is followed by a multi-byte
        // character (not a char boundary) — with panic = "abort" the
        // whole app died. Decode from raw bytes instead.
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = [bytes[i + 1], bytes[i + 2]];
            if hex.iter().all(|b| b.is_ascii_hexdigit()) {
                out.push((hex_val(hex[0]) << 4) | hex_val(hex[1]));
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn device_names_with_superscript_digits_are_blocked() {
        // SEC-09: these used to pass sanitising and would collide with
        // the console device on Windows.
        // Reserved names are defused with a leading underscore (the
        // existing convention): the folded stem must match the device
        // list, so "COM\u{00B9}.txt" can no longer reach the console
        // device on Windows.
        for name in ["COM\u{00B9}.txt", "COM\u{00B2}.txt", "NUL.txt", "CON.txt"] {
            let safe = sanitize_file_name(name);
            assert_ne!(safe, name, "{name}");
            assert!(safe.starts_with('_'), "{name} -> {safe}");
        }
        assert_eq!(sanitize_file_name("report.txt"), "report.txt");
    }

    #[test]
    fn percent_decode_never_panics_and_decodes_utf8() {
        // BUG-CORE-01 inputs (would panic before the fix).
        assert_eq!(percent_decode("%\u{0995}"), "%\u{0995}");
        assert_eq!(percent_decode("%"), "%");
        assert_eq!(percent_decode("%z"), "%z");
        assert_eq!(percent_decode("%zz"), "%zz");
        assert_eq!(percent_decode("%E0%A6%95"), "\u{0995}");
        assert_eq!(percent_decode("a%20b"), "a b");
        // Malformed escape keeps the raw bytes.
        assert_eq!(percent_decode("100%"), "100%");
    }

    use super::*;
    #[test]
    fn category_by_extension() {
        assert_eq!(category_for_filename("a.MP4"), "Video");
        assert_eq!(category_for_filename("setup.exe"), "Programs");
        assert_eq!(category_for_filename("noext"), "General");
        assert_eq!(category_for_filename("x.unknown"), "General");
    }
    #[test]
    fn formatting() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(2048), "2.00 KB");
        assert_eq!(format_eta(1000, 100.0), "0:10");
        assert_eq!(format_eta(1000, 0.0), "--:--");
    }
    #[test]
    fn filename_from_url() {
        assert_eq!(
            file_name_from_url("http://h/a/My%20File.zip?x=1"),
            "My File.zip"
        );
        assert_eq!(file_name_from_url("http://h/"), "download.bin");
    }
    #[test]
    fn complete_unknown_size_is_100() {
        assert_eq!(
            effective_total(161_593, None, DownloadStatus::Complete),
            Some(161_593)
        );
        assert_eq!(
            progress_percent(161_593, None, DownloadStatus::Complete),
            100.0
        );
        assert_eq!(
            progress_fraction(1, None, DownloadStatus::Complete),
            Some(1.0)
        );
        assert_eq!(effective_total(10, None, DownloadStatus::Downloading), None);
    }
    #[test]
    fn sanitize_names() {
        assert_eq!(sanitize_file_name("455"), "455.bin");
        assert_eq!(sanitize_file_name("a/b\\c:d?.zip"), "c_d_.zip");
        assert_eq!(sanitize_file_name("CON"), "_CON.bin");
        assert_eq!(sanitize_file_name(""), "download.bin");
        assert_eq!(file_name_from_url("http://h/files/455?x=1"), "455.bin");
    }
    #[test]
    fn percent() {
        let mut d = DownloadItem::new("http://h/a.zip", "a.zip", ".");
        d.size = Some(200);
        d.downloaded = 50;
        assert_eq!(d.percent(), 25.0);
        assert_eq!(d.category, "Compressed");
    }
}

#[cfg(test)]
mod tests2 {
    use super::*;
    #[test]
    fn status_roundtrip_and_display() {
        for s in [
            DownloadStatus::Queued,
            DownloadStatus::Probing,
            DownloadStatus::Downloading,
            DownloadStatus::Paused,
            DownloadStatus::Complete,
            DownloadStatus::Error,
            DownloadStatus::Stopped,
        ] {
            assert_eq!(DownloadStatus::from_str_lossy(s.as_str()), s);
            assert_eq!(format!("{s}"), s.as_str());
        }
        assert_eq!(
            DownloadStatus::from_str_lossy("bogus"),
            DownloadStatus::Queued
        );
    }
    #[test]
    fn speed_and_eta_edges() {
        assert_eq!(format_speed(0.0), "0 B/s");
        assert!(format_speed(2048.0).ends_with("KB/s"));
        assert_eq!(format_eta(7200, 1.0), "2:00:00");
        assert_eq!(format_size(1024 * 1024), "1.00 MB");
    }
    #[test]
    fn events_and_defaults() {
        let cats = Category::defaults();
        assert_eq!(cats.len(), 6);
        let e = Event::Progress {
            id: DownloadId(1),
            downloaded: 5,
            total: Some(10),
            bytes_per_sec: 2.0,
        };
        assert!(matches!(e, Event::Progress { .. }));
        assert!(matches!(Event::Added(DownloadId(2)), Event::Added(_)));
        assert!(matches!(
            Event::Completed(DownloadId(2)),
            Event::Completed(_)
        ));
        assert!(matches!(
            Event::Failed {
                id: DownloadId(2),
                message: "x".into()
            },
            Event::Failed { .. }
        ));
        assert!(matches!(
            Event::StatusChanged {
                id: DownloadId(2),
                status: DownloadStatus::Paused
            },
            Event::StatusChanged { .. }
        ));
        let d = DownloadItem::new("http://h/x", "x", ".");
        assert_eq!(d.percent(), 0.0);
        assert_eq!(d.connections, DEFAULT_CONNECTIONS);
    }
}

/// Queue + scheduler decision logic (pure, unit-tested; UI/threads consume it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queue {
    pub name: String,
    pub max_parallel: u32,
}
impl Default for Queue {
    fn default() -> Self {
        Self {
            name: "Main download queue".into(),
            max_parallel: 3,
        }
    }
}
impl Queue {
    /// How many more downloads may start given currently running count.
    pub fn slots_free(&self, running: u32) -> u32 {
        self.max_parallel.saturating_sub(running)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub start_minute_of_day: u16, // 0..1440
    pub stop_minute_of_day: Option<u16>,
    pub days_mask: u8, // bit0=Sunday .. bit6=Saturday
}
impl Schedule {
    pub fn is_active(&self, weekday_sunday0: u8, minute_of_day: u16) -> bool {
        if self.days_mask & (1u8 << (weekday_sunday0 % 7)) == 0 {
            return false;
        }
        match self.stop_minute_of_day {
            None => minute_of_day >= self.start_minute_of_day,
            Some(stop) if stop > self.start_minute_of_day => {
                minute_of_day >= self.start_minute_of_day && minute_of_day < stop
            }
            Some(stop) => minute_of_day >= self.start_minute_of_day || minute_of_day < stop, // wraps midnight
        }
    }
}

/// R7/R1: format a Unix timestamp as `YYYY-MM-DD HH:MM` (local-free:
/// UTC-based, no runtime dependency). Inverse of no other function;
/// used by "Last Try" in the downloads table and registration expiry.
pub fn format_unix_dt(unix: i64) -> String {
    // Howard Hinnant's civil_from_days algorithm (public domain).
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let (hh, mm) = (secs / 3600, (secs % 3600) / 60);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}

/// Make a Windows-safe file name (own rules): strip <>:"/\|?* and controls,
/// trim trailing dots/spaces, avoid reserved device names.
pub fn sanitize_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let mut out: String = base
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 {
                '_'
            } else {
                c
            }
        })
        .collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    if out.is_empty() {
        return "download.bin".into();
    }
    // SEC-09 (reproduced): device names hide behind superscript digits
    // ("COM¹.txt"); fold them to ASCII before the reserved check so
    // "COM¹" is treated like "COM1".
    let stem: String = out
        .split('.')
        .next()
        .unwrap_or("")
        .chars()
        .map(|c| match c {
            '\u{00B9}' => '1',
            '\u{00B2}' => '2',
            '\u{00B3}' => '3',
            '\u{2070}' | '\u{2074}'..='\u{2079}' => {
                char::from_digit(c.to_digit(10).unwrap_or(0), 10).unwrap_or(c)
            }
            other => other,
        })
        .collect();
    let stem = stem.to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        out = format!("_{out}");
    }
    if !out.contains('.') {
        out.push_str(".bin");
    }
    out
}

/// "file.zip" -> "file (1).zip" style unique naming against existing names.
pub fn unique_file_name(name: &str, existing: &[String]) -> String {
    if !existing.iter().any(|e| e.eq_ignore_ascii_case(name)) {
        return name.to_string();
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    for i in 1.. {
        let cand = format!("{stem} ({i}){ext}");
        if !existing.iter().any(|e| e.eq_ignore_ascii_case(&cand)) {
            return cand;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests3 {
    use super::*;
    #[test]
    fn queue_slots() {
        let q = Queue::default();
        assert_eq!(q.slots_free(0), 3);
        assert_eq!(q.slots_free(3), 0);
        assert_eq!(q.slots_free(9), 0);
    }
    #[test]
    fn schedule_windows() {
        let s = Schedule {
            start_minute_of_day: 60,
            stop_minute_of_day: Some(120),
            days_mask: 0b0000010,
        };
        assert!(s.is_active(1, 90));
        assert!(!s.is_active(1, 120));
        assert!(!s.is_active(2, 90));
        let wrap = Schedule {
            start_minute_of_day: 1380,
            stop_minute_of_day: Some(60),
            days_mask: 0x7f,
        };
        assert!(wrap.is_active(0, 1400));
        assert!(wrap.is_active(0, 30));
        assert!(!wrap.is_active(0, 600));
        let open = Schedule {
            start_minute_of_day: 600,
            stop_minute_of_day: None,
            days_mask: 0x7f,
        };
        assert!(open.is_active(3, 700) && !open.is_active(3, 500));
    }
    #[test]
    fn sanitize_and_unique() {
        assert_eq!(sanitize_file_name("a<b>:c?.zip"), "a_b__c_.zip");
        assert_eq!(sanitize_file_name("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_file_name("..."), "download.bin");
        assert_eq!(sanitize_file_name("name. "), "name.bin");
        let ex = vec!["file.zip".to_string(), "file (1).zip".to_string()];
        assert_eq!(unique_file_name("file.zip", &ex), "file (2).zip");
        assert_eq!(unique_file_name("other.zip", &ex), "other.zip");
        assert_eq!(unique_file_name("FILE.ZIP", &ex), "FILE (2).ZIP");
    }
}

#[cfg(test)]
mod tests_cov {
    use super::*;

    #[test]
    fn category_all_extensions_and_edges() {
        for (name, cat) in [
            ("a.pdf", "Documents"),
            ("a.DOCX", "Documents"),
            ("a.mp3", "Music"),
            ("a.flac", "Music"),
            ("a.tar.gz", "Compressed"),
            ("a.msi", "Programs"),
            ("a.webm", "Video"),
            ("archive.", "General"),
            (".zip", "Compressed"),
            ("", "General"),
            ("file.zip.backup", "General"),
        ] {
            assert_eq!(category_for_filename(name), cat, "{name}");
        }
        // Every seeded extension maps back to its own category.
        for cat in Category::defaults() {
            for ext in &cat.extensions {
                assert_eq!(category_for_filename(&format!("x.{ext}")), cat.name);
            }
        }
    }

    #[test]
    fn format_edges() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(format_size(u64::MAX), "16384.00 PB"); // caps at PB
        assert_eq!(format_speed(-5.0), "0 B/s");
        assert_eq!(format_speed(512.0), "512 B/s");
        assert_eq!(format_eta(0, 100.0), "0:00");
        assert_eq!(format_eta(59, 1.0), "0:59");
        assert_eq!(format_eta(61, 1.0), "1:01");
        assert_eq!(format_eta(100, -1.0), "--:--");
    }

    #[test]
    fn filename_and_percent_edges() {
        assert_eq!(file_name_from_url("http://h"), "h.bin");
        assert_eq!(file_name_from_url("http://h/a/b.txt#frag"), "b.txt");
        assert_eq!(file_name_from_url("http://h/%41%42.zip"), "AB.zip");
        assert_eq!(file_name_from_url("http://h/bad%zz.zip"), "bad%zz.zip");
        assert_eq!(file_name_from_url("http://h/trunc%2"), "trunc%2.bin");
        assert_eq!(file_name_from_url(""), "download.bin");
        assert_eq!(file_name_from_url("http://h/?q=1"), "download.bin");
    }

    #[test]
    fn item_percent_and_sanitize_unique_edges() {
        let mut d = DownloadItem::new("http://h/a", "a", ".");
        d.size = Some(0);
        d.downloaded = 10;
        assert_eq!(d.percent(), 0.0);
        d.size = Some(100);
        d.downloaded = 250;
        assert_eq!(d.percent(), 100.0); // clamped
        assert_eq!(sanitize_file_name(""), "download.bin");
        assert_eq!(sanitize_file_name("   "), "download.bin");
        assert_eq!(sanitize_file_name("lpt9"), "_lpt9.bin");
        assert_eq!(sanitize_file_name("com0.txt"), "com0.txt");
        assert_eq!(sanitize_file_name("a\u{1}b\u{7f}c"), "a_b\u{7f}c.bin");
        assert_eq!(
            sanitize_file_name("normal name (1).zip"),
            "normal name (1).zip"
        );
        let ex = vec!["noext".to_string(), "noext (1)".to_string()];
        assert_eq!(unique_file_name("noext", &ex), "noext (2)");
        let ex = vec![".hidden".to_string()];
        assert_eq!(unique_file_name(".hidden", &ex), ".hidden (1)");
        assert_eq!(unique_file_name("x.zip", &[]), "x.zip");
    }

    #[test]
    fn schedule_and_queue_edges() {
        let s = Schedule {
            start_minute_of_day: 0,
            stop_minute_of_day: Some(0), // stop == start wraps: always active
            days_mask: 0x7f,
        };
        assert!(s.is_active(0, 0) && s.is_active(6, 1439));
        // weekday wraps modulo 7; empty mask never active.
        assert!(s.is_active(7, 100));
        let none = Schedule { days_mask: 0, ..s };
        assert!(!none.is_active(0, 100));
        let q = Queue {
            name: "q".into(),
            max_parallel: 0,
        };
        assert_eq!(q.slots_free(0), 0);
    }
}

#[cfg(test)]
mod date_tests {
    use super::format_unix_dt;

    #[test]
    fn epoch_and_known_dates() {
        assert_eq!(format_unix_dt(0), "1970-01-01 00:00");
        // 2026-01-01 00:00:00 UTC = 1767225600.
        assert_eq!(format_unix_dt(1_767_225_600), "2026-01-01 00:00");
        // Leap year day: 2024-02-29 12:34 UTC = 1709210040.
        assert_eq!(format_unix_dt(1_709_210_040), "2024-02-29 12:34");
        // Before 1970 must not panic.
        assert_eq!(format_unix_dt(-1), "1969-12-31 23:59");
    }
}
