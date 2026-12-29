//! Own clean-room state-data formats and generators.
//!
//! Behaviour learned from the owner's supplied reference archive at the
//! file-role level only: small persistent tables for capture exclusions,
//! extension/category mapping, queue/schedule state, generated proxy
//! auto-config, save-folder history, a bounded global error log, and a
//! pending URL-list state. No reference code, assets, strings, lists, or
//! binary layout are copied here; every format below is JDM's own,
//! versioned, human-readable text with explicit validation.

use crate::Category;

pub const STATE_FORMAT_VERSION: u32 = 1;
const MAX_LIST_ENTRIES: usize = 10_000;
const MAX_LINE_LEN: usize = 8_192;

fn clean_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && line.len() <= MAX_LINE_LEN)
}

fn split_url(url: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(end) = authority.strip_prefix('[').and_then(|s| s.find(']')) {
        authority[1..=end].to_ascii_lowercase()
    } else {
        authority
            .split(':')
            .next()
            .unwrap_or("")
            .trim_end_matches('.')
            .to_ascii_lowercase()
    };
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("/").to_string();
    Some((scheme, host, path))
}

fn host_matches(pattern_host: &str, host: &str) -> bool {
    let pattern = pattern_host
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if pattern == "*" {
        return true;
    }
    if let Some(suffix) = pattern.strip_prefix("*.") {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    if let Some(suffix) = pattern.strip_prefix('.') {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    // A plain host rule covers its subdomains too, matching the
    // extension helper's exclusion behaviour.
    host == pattern || host.ends_with(&format!(".{pattern}"))
}

fn path_matches(pattern_path: &str, path: &str) -> bool {
    if pattern_path.is_empty() || pattern_path == "/*" || pattern_path == "*" {
        return true;
    }
    if let Some(prefix) = pattern_path.strip_suffix('*') {
        return path.starts_with(prefix);
    }
    path == pattern_path
}

/// One capture-exclusion rule. Accepted own syntax:
/// `example.com`, `*.example.com`, `example.com/private/*`,
/// `https://example.com/private/*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionPattern {
    pub scheme: Option<String>,
    pub host: String,
    pub path: String,
}

impl ExclusionPattern {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.is_empty() || raw.len() > MAX_LINE_LEN || raw.chars().any(char::is_whitespace) {
            return None;
        }
        let (scheme, rest) = match raw.split_once("://") {
            Some((scheme, rest)) => {
                let scheme = scheme.to_ascii_lowercase();
                if scheme != "http" && scheme != "https" {
                    return None;
                }
                (Some(scheme), rest)
            }
            None => (None, raw),
        };
        let (host, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, ""),
        };
        if host.is_empty() {
            return None;
        }
        Some(Self {
            scheme,
            host: host.to_ascii_lowercase(),
            path: path.split(['?', '#']).next().unwrap_or("").to_string(),
        })
    }

    pub fn matches_url(&self, url: &str) -> bool {
        let Some((scheme, host, path)) = split_url(url) else {
            return false;
        };
        self.scheme.as_deref().is_none_or(|s| s == scheme)
            && host_matches(&self.host, &host)
            && path_matches(&self.path, &path)
    }

    pub fn to_line(&self) -> String {
        match &self.scheme {
            Some(scheme) => format!("{scheme}://{}{}", self.host, self.path),
            None => format!("{}{}", self.host, self.path),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExclusionList {
    pub patterns: Vec<ExclusionPattern>,
}

impl ExclusionList {
    pub fn defaults() -> Self {
        Self::parse("*.local\nlocalhost\n127.0.0.1\n[::1]\n*.bank.*\naccounts.google.com\n")
    }

    pub fn parse(text: &str) -> Self {
        let mut patterns = Vec::new();
        for line in clean_lines(text).take(MAX_LIST_ENTRIES) {
            if let Some(pattern) = ExclusionPattern::parse(line) {
                if !patterns.contains(&pattern) {
                    patterns.push(pattern);
                }
            }
        }
        Self { patterns }
    }

    pub fn generate(&self) -> String {
        let mut out = format!(
            "# JDM capture exclusion list v{STATE_FORMAT_VERSION}\n\
             # One rule per line: host, *.host, host/path/*, or https://host/path/*\n"
        );
        for pattern in &self.patterns {
            out.push_str(&pattern.to_line());
            out.push('\n');
        }
        out
    }

    pub fn is_excluded(&self, url: &str) -> bool {
        self.patterns.iter().any(|p| p.matches_url(url))
    }
}

/// Pending URL-list state (own equivalent of a click-to-load queue):
/// validated http/https URLs, de-duplicated, bounded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingUrlList {
    pub urls: Vec<String>,
}

impl PendingUrlList {
    pub fn parse(text: &str) -> Self {
        let mut urls = Vec::new();
        for line in clean_lines(text).take(MAX_LIST_ENTRIES) {
            if split_url(line).is_some() && !urls.iter().any(|u| u == line) {
                urls.push(line.to_string());
            }
        }
        Self { urls }
    }

    pub fn generate(&self) -> String {
        let mut out = format!("# JDM pending URL list v{STATE_FORMAT_VERSION}\n");
        for url in &self.urls {
            out.push_str(url);
            out.push('\n');
        }
        out
    }

    pub fn push(&mut self, url: &str) -> bool {
        if split_url(url).is_none() || self.urls.len() >= MAX_LIST_ENTRIES {
            return false;
        }
        if self.urls.iter().any(|u| u == url) {
            return false;
        }
        self.urls.push(url.to_string());
        true
    }
}

/// Category table plus the derived extension -> category map. The two
/// generated files (`jdmfc.dat`, `JDMFType.dat`) are views of one model,
/// so they can never disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryData {
    pub categories: Vec<Category>,
}

impl Default for CategoryData {
    fn default() -> Self {
        Self {
            categories: Category::defaults(),
        }
    }
}

impl CategoryData {
    pub fn generate_category_file(&self) -> String {
        let mut out = format!("JDMFC{STATE_FORMAT_VERSION}\n");
        for cat in &self.categories {
            out.push_str(&format!(
                "{}\t{}\t{}\n",
                cat.name,
                cat.folder,
                cat.extensions.join(",")
            ));
        }
        out
    }

    pub fn parse_category_file(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?.trim() != format!("JDMFC{STATE_FORMAT_VERSION}") {
            return None;
        }
        let mut categories = Vec::new();
        for line in lines.filter(|l| !l.trim().is_empty()).take(256) {
            let mut fields = line.split('\t');
            let name = fields.next()?.trim();
            if name.is_empty() {
                return None;
            }
            let folder = fields.next().unwrap_or(name).trim();
            let extensions = fields
                .next()
                .unwrap_or("")
                .split(',')
                .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|e| !e.is_empty())
                .collect();
            categories.push(Category {
                id: categories.len() as i64 + 1,
                name: name.to_string(),
                folder: if folder.is_empty() {
                    name.to_string()
                } else {
                    folder.to_string()
                },
                extensions,
            });
        }
        (!categories.is_empty()).then_some(Self { categories })
    }

    pub fn generate_filetype_file(&self) -> String {
        let mut out = format!("JDMFT{STATE_FORMAT_VERSION}\n");
        for cat in &self.categories {
            for ext in &cat.extensions {
                out.push_str(&format!("{ext}\t{}\n", cat.name));
            }
        }
        out
    }

    pub fn category_for_filename(&self, file_name: &str) -> &str {
        let ext = file_name
            .rsplit('.')
            .next()
            .filter(|e| *e != file_name)
            .unwrap_or("")
            .to_ascii_lowercase();
        self.categories
            .iter()
            .find(|cat| cat.extensions.contains(&ext))
            .map(|cat| cat.name.as_str())
            .unwrap_or("General")
    }
}

/// Most-recent-first save-folder history, de-duplicated and capped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderHistory {
    pub folders: Vec<String>,
}

impl FolderHistory {
    pub const CAP: usize = 20;

    pub fn parse(text: &str) -> Self {
        let mut history = Self::default();
        for line in clean_lines(text) {
            history.push(line);
        }
        history
    }

    pub fn generate(&self) -> String {
        let mut out = format!("# JDM save-folder history v{STATE_FORMAT_VERSION}\n");
        for folder in &self.folders {
            out.push_str(folder);
            out.push('\n');
        }
        out
    }

    pub fn push(&mut self, folder: &str) {
        let folder = folder.trim();
        if folder.is_empty() || folder.len() > MAX_LINE_LEN {
            return;
        }
        self.folders.retain(|f| !f.eq_ignore_ascii_case(folder));
        self.folders.insert(0, folder.to_string());
        self.folders.truncate(Self::CAP);
    }
}

/// Bounded global error log. Messages are flattened and URL query
/// strings are stripped so tokens never land in the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalErrorLog {
    pub lines: Vec<String>,
}

impl GlobalErrorLog {
    pub const CAP: usize = 200;

    pub fn parse(text: &str) -> Self {
        let mut lines: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
        if lines.len() > Self::CAP {
            lines.drain(..lines.len() - Self::CAP);
        }
        Self { lines }
    }

    pub fn generate(&self) -> String {
        let mut out = self.lines.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }

    pub fn append(&mut self, unix_seconds: u64, component: &str, message: &str) {
        let safe = sanitize_log_message(message);
        let component: String = component
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(32)
            .collect();
        self.lines.push(format!(
            "[unix {unix_seconds}] {} {safe}",
            if component.is_empty() {
                "jdm"
            } else {
                &component
            }
        ));
        if self.lines.len() > Self::CAP {
            self.lines.drain(..self.lines.len() - Self::CAP);
        }
    }
}

fn sanitize_log_message(message: &str) -> String {
    let flattened: String = message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut out = String::new();
    for word in flattened.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        if word.contains("://") {
            out.push_str(word.split(['?', '#']).next().unwrap_or(word));
        } else {
            out.push_str(word);
        }
        if out.len() > 512 {
            out.truncate(512);
            break;
        }
    }
    out
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn checksummed(body: &str) -> String {
    format!("{body}checksum={:016x}\n", fnv1a64(body.as_bytes()))
}

fn verify_checksum(text: &str) -> Option<&str> {
    let (body, tail) = text.rsplit_once("checksum=")?;
    let expected = tail.trim();
    (expected == format!("{:016x}", fnv1a64(body.as_bytes()))).then_some(body)
}

fn field<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    body.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k == key).then_some(v)
    })
}

/// Queue state file (`Scheduler/queue-<n>.jdmstate`): identity,
/// parallelism, and ordered download ids. Empty queue = valid file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueState {
    pub id: u32,
    pub name: String,
    pub max_parallel: u32,
    pub download_ids: Vec<i64>,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Main download queue".to_string(),
            max_parallel: 1,
            download_ids: Vec::new(),
        }
    }
}

impl QueueState {
    pub fn generate(&self) -> String {
        let ids = self
            .download_ids
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        checksummed(&format!(
            "JDMQUEUE{STATE_FORMAT_VERSION}\nid={}\nname={}\nmax_parallel={}\ndownload_ids={ids}\n",
            self.id,
            self.name.replace(['\n', '\r'], " "),
            self.max_parallel.clamp(1, 32),
        ))
    }

    pub fn parse(text: &str) -> Option<Self> {
        let body = verify_checksum(text)?;
        if body.lines().next()? != format!("JDMQUEUE{STATE_FORMAT_VERSION}") {
            return None;
        }
        Some(Self {
            id: field(body, "id")?.parse().ok()?,
            name: field(body, "name")?.to_string(),
            max_parallel: field(body, "max_parallel")?
                .parse::<u32>()
                .ok()?
                .clamp(1, 32),
            download_ids: field(body, "download_ids")?
                .split(',')
                .filter(|s| !s.is_empty())
                .map(str::parse)
                .collect::<Result<Vec<_>, _>>()
                .ok()?,
        })
    }
}

/// Schedule state file (`Scheduler/schedule-<n>.jdmstate`): one
/// start/stop window plus repeat days (bit 0 = Monday .. bit 6 = Sunday).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleState {
    pub id: u32,
    pub queue_id: u32,
    pub enabled: bool,
    pub start_minute: u16,
    pub stop_minute: Option<u16>,
    pub repeat_days_mask: u8,
}

impl Default for ScheduleState {
    fn default() -> Self {
        Self {
            id: 1,
            queue_id: 1,
            enabled: false,
            start_minute: 0,
            stop_minute: None,
            repeat_days_mask: 0x7f,
        }
    }
}

impl ScheduleState {
    pub fn is_active_at(&self, weekday_mon0: u8, minute: u16) -> bool {
        if !self.enabled || weekday_mon0 > 6 || self.repeat_days_mask & (1 << weekday_mon0) == 0 {
            return false;
        }
        match self.stop_minute {
            None => minute >= self.start_minute,
            Some(stop) if stop > self.start_minute => minute >= self.start_minute && minute < stop,
            Some(stop) => minute >= self.start_minute || minute < stop,
        }
    }

    pub fn generate(&self) -> String {
        checksummed(&format!(
            "JDMSCHEDULE{STATE_FORMAT_VERSION}\nid={}\nqueue_id={}\nenabled={}\nstart_minute={}\nstop_minute={}\nrepeat_days_mask={}\n",
            self.id,
            self.queue_id,
            u8::from(self.enabled),
            self.start_minute.min(1439),
            self.stop_minute.map_or(-1, i32::from),
            self.repeat_days_mask & 0x7f,
        ))
    }

    pub fn parse(text: &str) -> Option<Self> {
        let body = verify_checksum(text)?;
        if body.lines().next()? != format!("JDMSCHEDULE{STATE_FORMAT_VERSION}") {
            return None;
        }
        let start: u16 = field(body, "start_minute")?.parse().ok()?;
        let stop: i32 = field(body, "stop_minute")?.parse().ok()?;
        if start > 1439 || !(-1..=1439).contains(&stop) {
            return None;
        }
        Some(Self {
            id: field(body, "id")?.parse().ok()?,
            queue_id: field(body, "queue_id")?.parse().ok()?,
            enabled: field(body, "enabled")? == "1",
            start_minute: start,
            stop_minute: (stop >= 0).then_some(stop as u16),
            repeat_days_mask: field(body, "repeat_days_mask")?.parse::<u8>().ok()? & 0x7f,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyAction {
    Direct,
    Proxy(String, u16),
    Socks(String, u16),
}

impl ProxyAction {
    fn pac_result(&self) -> String {
        match self {
            Self::Direct => "DIRECT".to_string(),
            Self::Proxy(host, port) => format!("PROXY {host}:{port}"),
            Self::Socks(host, port) => format!("SOCKS {host}:{port}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyPacRule {
    pub host_pattern: String,
    pub action: ProxyAction,
}

fn js_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Generate JDM's own PAC script (`jdm_proxy.pac`) from ordered host
/// rules. First match wins; plain hostnames and loopback stay direct.
pub fn generate_pac(rules: &[ProxyPacRule], fallback: &ProxyAction) -> String {
    let mut out = format!(
        "// JDM proxy auto-config v{STATE_FORMAT_VERSION} (generated; edit rules in JDM)\n\
         function FindProxyForURL(url, host) {{\n\
         \x20 host = host.toLowerCase();\n\
         \x20 if (isPlainHostName(host) || host === \"localhost\" || host === \"127.0.0.1\") return \"DIRECT\";\n"
    );
    for rule in rules.iter().take(1024) {
        let pattern = rule.host_pattern.trim().to_ascii_lowercase();
        if pattern.is_empty() {
            continue;
        }
        let condition = if let Some(suffix) = pattern.strip_prefix("*.") {
            format!(
                "host === {} || dnsDomainIs(host, {})",
                js_string(suffix),
                js_string(&format!(".{suffix}"))
            )
        } else if pattern.contains('*') {
            format!("shExpMatch(host, {})", js_string(&pattern))
        } else {
            format!("host === {}", js_string(&pattern))
        };
        out.push_str(&format!(
            "  if ({condition}) return {};\n",
            js_string(&rule.action.pac_result())
        ));
    }
    out.push_str(&format!(
        "  return {};\n}}\n",
        js_string(&fallback.pac_result())
    ));
    out
}

/// Browser-helper capture decision, shared semantics with the
/// extension: prevent key wins over everything, force key bypasses
/// type/size checks but never a disabled toggle or an exclusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureDecision {
    Capture,
    SkipDisabled,
    SkipExcluded,
    SkipPrevented,
    SkipType,
    SkipTooSmall,
    SkipInvalidUrl,
}

#[derive(Debug, Clone, Copy)]
pub struct CaptureContext<'a> {
    pub enabled: bool,
    pub exclusions: &'a ExclusionList,
    pub capture_extensions: &'a [String],
    pub min_size_bytes: u64,
    pub force_key: bool,
    pub prevent_key: bool,
}

pub fn decide_capture(
    url: &str,
    file_name: &str,
    size: Option<u64>,
    ctx: &CaptureContext<'_>,
) -> CaptureDecision {
    if ctx.prevent_key {
        return CaptureDecision::SkipPrevented;
    }
    if !ctx.enabled {
        return CaptureDecision::SkipDisabled;
    }
    if split_url(url).is_none() {
        return CaptureDecision::SkipInvalidUrl;
    }
    if ctx.exclusions.is_excluded(url) {
        return CaptureDecision::SkipExcluded;
    }
    if ctx.force_key {
        return CaptureDecision::Capture;
    }
    let ext = file_name
        .rsplit('.')
        .next()
        .filter(|e| *e != file_name)
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = if ext.is_empty() {
        split_url(url)
            .map(|(_, _, path)| {
                path.rsplit('.')
                    .next()
                    .filter(|e| !e.contains('/'))
                    .unwrap_or("")
                    .to_ascii_lowercase()
            })
            .unwrap_or_default()
    } else {
        ext
    };
    if !ctx.capture_extensions.iter().any(|e| e == &ext) {
        return CaptureDecision::SkipType;
    }
    if let Some(size) = size {
        if size < ctx.min_size_bytes {
            return CaptureDecision::SkipTooSmall;
        }
    }
    CaptureDecision::Capture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusion_host_path_and_scheme_rules() {
        let list = ExclusionList::parse(
            "# comment\nexample.com\n*.cdn.test/private/*\nhttps://secure.test/*\nbad line\n",
        );
        assert_eq!(list.patterns.len(), 3);
        assert!(list.is_excluded("https://www.example.com/a.zip"));
        assert!(list.is_excluded("http://example.com/a.zip"));
        assert!(list.is_excluded("https://x.cdn.test/private/a.zip"));
        assert!(!list.is_excluded("https://x.cdn.test/public/a.zip"));
        assert!(list.is_excluded("https://secure.test/a.zip"));
        assert!(!list.is_excluded("http://secure.test/a.zip"));
        assert_eq!(ExclusionList::parse(&list.generate()), list);
        assert!(ExclusionList::defaults().is_excluded("http://localhost:8080/a.zip"));
    }

    #[test]
    fn pending_url_list_validates_and_dedupes() {
        let mut list = PendingUrlList::parse(
            "https://example.com/a.zip\nfile:///etc/passwd\nhttps://example.com/a.zip\n",
        );
        assert_eq!(list.urls.len(), 1);
        assert!(list.push("https://example.com/b.zip"));
        assert!(!list.push("https://example.com/b.zip"));
        assert_eq!(PendingUrlList::parse(&list.generate()), list);
    }

    #[test]
    fn category_files_round_trip_and_agree() {
        let data = CategoryData::default();
        let parsed = CategoryData::parse_category_file(&data.generate_category_file()).unwrap();
        assert_eq!(parsed.categories.len(), data.categories.len());
        assert_eq!(parsed.category_for_filename("movie.MKV"), "Video");
        assert_eq!(parsed.category_for_filename("mystery.xyz"), "General");
        let map = data.generate_filetype_file();
        assert!(map.starts_with("JDMFT1\n"));
        assert!(map.contains("mkv\tVideo\n"));
        assert!(CategoryData::parse_category_file("NOPE\n").is_none());
    }

    #[test]
    fn folder_history_recent_first_capped() {
        let mut history = FolderHistory::default();
        for i in 0..25 {
            history.push(&format!(r"C:\Downloads\{i}"));
        }
        history.push(r"c:\downloads\24");
        assert_eq!(history.folders.len(), FolderHistory::CAP);
        assert_eq!(history.folders[0], r"c:\downloads\24");
        assert_eq!(FolderHistory::parse(&history.generate()).folders.len(), 20);
    }

    #[test]
    fn error_log_bounded_and_query_stripped() {
        let mut log = GlobalErrorLog::default();
        for i in 0..205 {
            log.append(
                i,
                "engine",
                "failed https://example.com/a.zip?token=secret now",
            );
        }
        assert_eq!(log.lines.len(), GlobalErrorLog::CAP);
        assert!(!log.generate().contains("secret"));
        assert_eq!(GlobalErrorLog::parse(&log.generate()).lines.len(), 200);
    }

    #[test]
    fn scheduler_state_round_trip_and_checksum() {
        let queue = QueueState {
            download_ids: vec![3, 1, 2],
            ..QueueState::default()
        };
        assert_eq!(QueueState::parse(&queue.generate()), Some(queue.clone()));
        let tampered = queue.generate().replace("max_parallel=1", "max_parallel=9");
        assert!(QueueState::parse(&tampered).is_none());
        let schedule = ScheduleState {
            enabled: true,
            start_minute: 22 * 60,
            stop_minute: Some(6 * 60),
            repeat_days_mask: 0b001_1111,
            ..ScheduleState::default()
        };
        assert_eq!(
            ScheduleState::parse(&schedule.generate()),
            Some(schedule.clone())
        );
        assert!(schedule.is_active_at(0, 23 * 60));
        assert!(schedule.is_active_at(0, 5 * 60));
        assert!(!schedule.is_active_at(0, 12 * 60));
        assert!(!schedule.is_active_at(6, 23 * 60));
    }

    #[test]
    fn pac_generation_escapes_and_orders_rules() {
        let pac = generate_pac(
            &[
                ProxyPacRule {
                    host_pattern: "*.corp.example".into(),
                    action: ProxyAction::Proxy("proxy.corp".into(), 8080),
                },
                ProxyPacRule {
                    host_pattern: "video-*.example".into(),
                    action: ProxyAction::Socks("socks.corp".into(), 1080),
                },
            ],
            &ProxyAction::Direct,
        );
        assert!(pac.contains("function FindProxyForURL(url, host)"));
        assert!(pac.contains("dnsDomainIs(host, \".corp.example\")"));
        assert!(pac.contains("return \"PROXY proxy.corp:8080\";"));
        assert!(pac.contains("shExpMatch(host, \"video-*.example\")"));
        assert!(pac.trim_end().ends_with('}'));
    }

    #[test]
    fn capture_decision_precedence() {
        let exclusions = ExclusionList::parse("example.com\n");
        let exts = vec!["zip".to_string()];
        let decide = |url, name, enabled, force, prevent| {
            decide_capture(
                url,
                name,
                Some(10),
                &CaptureContext {
                    enabled,
                    exclusions: &exclusions,
                    capture_extensions: &exts,
                    min_size_bytes: 100,
                    force_key: force,
                    prevent_key: prevent,
                },
            )
        };
        assert_eq!(
            decide("https://cdn.test/a.zip", "a.zip", true, false, true),
            CaptureDecision::SkipPrevented
        );
        assert_eq!(
            decide("https://cdn.test/a.zip", "a.zip", false, true, false),
            CaptureDecision::SkipDisabled
        );
        assert_eq!(
            decide("https://example.com/a.zip", "a.zip", true, true, false),
            CaptureDecision::SkipExcluded
        );
        assert_eq!(
            decide("https://cdn.test/page", "page", true, true, false),
            CaptureDecision::Capture
        );
        assert_eq!(
            decide("https://cdn.test/a.zip", "a.zip", true, false, false),
            CaptureDecision::SkipTooSmall
        );
        assert_eq!(
            decide("file:///a.zip", "a.zip", true, false, false),
            CaptureDecision::SkipInvalidUrl
        );
    }
}
