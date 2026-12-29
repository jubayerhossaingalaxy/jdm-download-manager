//! Phase 4 pure logic for the remaining catalog dialogs (#2-#5,
//! #7, #8, #11, #16, #20-#24, #27, #30, #31, #34, #36, #37, #41,
//! #50, #68, #71, #74-#77, #87, #89, #91-#94) and for queue
//! on-complete actions. Cross-platform and unit-tested; `win.rs` /
//! `win::dialogs` only bind Win32 controls to these functions.
//! No Win32, no store, no network in here.

use jdm_core::{DownloadItem, DownloadStatus};

use crate::props::QueueCompleteAction;

// ---------------------------------------------------------------------
// #2 Column chooser
// ---------------------------------------------------------------------

/// Main-table columns, in display order (mirrors `win::COLUMNS`).
pub const COLUMN_NAMES: [&str; 8] = [
    "File Name",
    "Q",
    "Size",
    "Status",
    "Time Left",
    "Transfer Rate",
    "Last Try",
    "Description",
];

/// Parse a comma/space separated list of column names (case-insensitive,
/// partial names allowed, e.g. "name, size, status") into a visibility
/// mask. Unknown names are reported, not silently dropped. An empty
/// list means "show all". File Name can never be hidden: a table with
/// no name column is unusable, so it is forced back on.
pub fn parse_column_visibility(text: &str) -> Result<Vec<bool>, String> {
    let mut mask = vec![false; COLUMN_NAMES.len()];
    let mut any = false;
    for token in text.split([',', ';']) {
        let token = token.trim().to_ascii_lowercase();
        if token.is_empty() {
            continue;
        }
        any = true;
        let found = COLUMN_NAMES.iter().position(|name| {
            let name = name.to_ascii_lowercase();
            name == token || name.contains(&token)
        });
        match found {
            Some(i) => mask[i] = true,
            None => return Err(format!("Unknown column \"{token}\".")),
        }
    }
    if !any {
        return Ok(vec![true; COLUMN_NAMES.len()]);
    }
    mask[0] = true;
    Ok(mask)
}

pub fn column_visibility_text(mask: &[bool]) -> String {
    COLUMN_NAMES
        .iter()
        .zip(mask.iter().chain(std::iter::repeat(&true)))
        .filter(|(_, visible)| **visible)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Persisted form: "1,0,1,..." (one flag per column).
pub fn serialize_column_mask(mask: &[bool]) -> String {
    (0..COLUMN_NAMES.len())
        .map(|i| {
            if mask.get(i).copied().unwrap_or(true) {
                "1"
            } else {
                "0"
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn parse_column_mask(text: &str) -> Vec<bool> {
    let mut mask: Vec<bool> = text.split(',').map(|t| t.trim() != "0").collect();
    mask.resize(COLUMN_NAMES.len(), true);
    mask.truncate(COLUMN_NAMES.len());
    if !mask.is_empty() {
        mask[0] = true;
    }
    mask
}

// ---------------------------------------------------------------------
// #3 Search, #4 status filter, #5 sort (download list)
// ---------------------------------------------------------------------

/// Case-insensitive substring search over the fields a user would
/// type: file name, URL, category, description, status. Empty query
/// matches everything.
pub fn matches_search(item: &DownloadItem, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    [
        item.file_name.as_str(),
        item.url.as_str(),
        item.category.as_str(),
        item.description.as_str(),
        item.status.as_str(),
    ]
    .iter()
    .any(|field| field.to_ascii_lowercase().contains(&q))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    All,
    Unfinished,
    Finished,
    Only(DownloadStatus),
}

impl StatusFilter {
    pub fn label(self) -> String {
        match self {
            Self::All => "All".into(),
            Self::Unfinished => "Unfinished".into(),
            Self::Finished => "Finished".into(),
            Self::Only(s) => s.as_str().into(),
        }
    }
    pub fn matches(self, status: DownloadStatus) -> bool {
        match self {
            Self::All => true,
            Self::Unfinished => status != DownloadStatus::Complete,
            Self::Finished => status == DownloadStatus::Complete,
            Self::Only(s) => status == s,
        }
    }
}

/// Parse the #4 dialog field: all / unfinished / finished / a status
/// name (queued, probing, downloading, paused, complete, error,
/// stopped). Empty means All.
pub fn parse_status_filter(text: &str) -> Result<StatusFilter, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "" | "all" => Ok(StatusFilter::All),
        "unfinished" | "incomplete" => Ok(StatusFilter::Unfinished),
        "finished" | "done" => Ok(StatusFilter::Finished),
        "queued" => Ok(StatusFilter::Only(DownloadStatus::Queued)),
        "probing" => Ok(StatusFilter::Only(DownloadStatus::Probing)),
        "downloading" | "active" => Ok(StatusFilter::Only(DownloadStatus::Downloading)),
        "paused" => Ok(StatusFilter::Only(DownloadStatus::Paused)),
        "complete" | "completed" => Ok(StatusFilter::Only(DownloadStatus::Complete)),
        "error" | "failed" => Ok(StatusFilter::Only(DownloadStatus::Error)),
        "stopped" => Ok(StatusFilter::Only(DownloadStatus::Stopped)),
        other => Err(format!(
            "Unknown status \"{other}\". Use all, unfinished, finished, queued, downloading, paused, complete, error or stopped."
        )),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    /// Manual queue order (#87), the default.
    #[default]
    QueueOrder,
    Name,
    Size,
    Status,
    LastTry,
    Category,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortSpec {
    pub key: SortKey,
    pub ascending: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            key: SortKey::QueueOrder,
            ascending: true,
        }
    }
}

impl SortSpec {
    pub fn label(self) -> (String, String) {
        let key = match self.key {
            SortKey::QueueOrder => "queue",
            SortKey::Name => "name",
            SortKey::Size => "size",
            SortKey::Status => "status",
            SortKey::LastTry => "date",
            SortKey::Category => "category",
        };
        (
            key.into(),
            if self.ascending { "asc" } else { "desc" }.into(),
        )
    }
}

/// Parse the #5 dialog fields. Empty key means queue order.
pub fn parse_sort_spec(key_text: &str, dir_text: &str) -> Result<SortSpec, String> {
    let key = match key_text.trim().to_ascii_lowercase().as_str() {
        "" | "queue" | "queue order" | "manual" => SortKey::QueueOrder,
        "name" | "file name" | "filename" => SortKey::Name,
        "size" => SortKey::Size,
        "status" => SortKey::Status,
        "date" | "last try" | "last_try" => SortKey::LastTry,
        "category" => SortKey::Category,
        other => {
            return Err(format!(
                "Unknown sort \"{other}\". Use queue, name, size, status, date or category."
            ))
        }
    };
    let ascending = match dir_text.trim().to_ascii_lowercase().as_str() {
        "" | "asc" | "ascending" | "up" => true,
        "desc" | "descending" | "down" => false,
        other => return Err(format!("Unknown direction \"{other}\". Use asc or desc.")),
    };
    Ok(SortSpec { key, ascending })
}

/// Sort in place. QueueOrder is a no-op here (the caller applies the
/// manual order first); descending reverses the comparison, and ties
/// always fall back to file name so the order is deterministic.
pub fn sort_items(items: &mut [DownloadItem], spec: SortSpec) {
    if spec.key == SortKey::QueueOrder {
        if !spec.ascending {
            items.reverse();
        }
        return;
    }
    items.sort_by(|a, b| {
        let ord = match spec.key {
            SortKey::Name => a
                .file_name
                .to_ascii_lowercase()
                .cmp(&b.file_name.to_ascii_lowercase()),
            SortKey::Size => a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)),
            SortKey::Status => a.status.as_str().cmp(b.status.as_str()),
            SortKey::LastTry => a.last_try_unix.cmp(&b.last_try_unix),
            SortKey::Category => a.category.cmp(&b.category),
            SortKey::QueueOrder => std::cmp::Ordering::Equal,
        };
        let ord = if spec.ascending { ord } else { ord.reverse() };
        ord.then_with(|| {
            a.file_name
                .to_ascii_lowercase()
                .cmp(&b.file_name.to_ascii_lowercase())
        })
    });
}

// ---------------------------------------------------------------------
// #87 Queue order (manual move up/down)
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDir {
    Up,
    Down,
}

/// Move `id` one step in `order`. Ids not yet in the list are first
/// appended in `all_ids` order, so a fresh download can be moved too.
/// Returns the new order; moving past either end is a no-op.
pub fn move_in_order(order: &[i64], all_ids: &[i64], id: i64, dir: MoveDir) -> Vec<i64> {
    let mut out: Vec<i64> = order.to_vec();
    for candidate in all_ids {
        if !out.contains(candidate) {
            out.push(*candidate);
        }
    }
    out.retain(|candidate| all_ids.contains(candidate));
    let Some(pos) = out.iter().position(|candidate| *candidate == id) else {
        return out;
    };
    match dir {
        MoveDir::Up if pos > 0 => out.swap(pos, pos - 1),
        MoveDir::Down if pos + 1 < out.len() => out.swap(pos, pos + 1),
        _ => {}
    }
    out
}

/// Order items by the manual queue order; unlisted items keep their
/// relative order after the listed ones (stable).
pub fn apply_queue_order(items: &mut [DownloadItem], order: &[i64]) {
    if order.is_empty() {
        return;
    }
    let rank = |id: i64| order.iter().position(|c| *c == id).unwrap_or(usize::MAX);
    items.sort_by_key(|item| rank(item.id.0));
}

pub fn serialize_id_list(ids: &[i64]) -> String {
    ids.iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

pub fn parse_id_list(text: &str) -> Vec<i64> {
    let mut out = Vec::new();
    for token in text.split(',') {
        if let Ok(id) = token.trim().parse::<i64>() {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------
// #7 New category, #8 rename category, #30 category picker
// ---------------------------------------------------------------------

/// Category names double as store-key suffixes and list labels, so
/// keep them short and free of separators.
pub fn validate_category_name(name: &str, existing: &[String]) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Category name cannot be empty.".into());
    }
    if name.chars().count() > 40 {
        return Err("Category name is too long (max 40 characters).".into());
    }
    if name.contains(['\n', '\r', ';', '|', '/', '\\']) {
        return Err("Category name cannot contain ; | / or \\.".into());
    }
    // Reserved left-list entries.
    for reserved in ["All Downloads", "Unfinished", "Finished"] {
        if name.eq_ignore_ascii_case(reserved) {
            return Err(format!(
                "\"{reserved}\" is a built-in list, pick another name."
            ));
        }
    }
    if existing.iter().any(|e| e.eq_ignore_ascii_case(name)) {
        return Err(format!("Category \"{name}\" already exists."));
    }
    Ok(name.to_string())
}

/// Custom categories persist as one `;`-joined setting.
pub fn serialize_custom_categories(names: &[String]) -> String {
    names.join(";")
}

pub fn parse_custom_categories(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in text.split(';') {
        let token = token.trim();
        if !token.is_empty() && !out.iter().any(|e: &String| e.eq_ignore_ascii_case(token)) {
            out.push(token.to_string());
        }
    }
    out
}

/// Rename inside the custom list. Built-in categories are not in this
/// list, so renaming one returns an honest error instead of faking it.
pub fn rename_custom_category(
    names: &[String],
    old: &str,
    new: &str,
) -> Result<Vec<String>, String> {
    let Some(pos) = names
        .iter()
        .position(|n| n.eq_ignore_ascii_case(old.trim()))
    else {
        return Err(format!(
            "\"{}\" is not a custom category. Built-in categories keep their names; only categories you created can be renamed.",
            old.trim()
        ));
    };
    let others: Vec<String> = names
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != pos)
        .map(|(_, n)| n.clone())
        .collect();
    let new = validate_category_name(new, &others)?;
    let mut out = names.to_vec();
    out[pos] = new;
    Ok(out)
}

/// #30: resolve a typed category name against built-ins + customs
/// (case-insensitive, returns the canonical spelling).
pub fn resolve_category_name(text: &str, available: &[String]) -> Result<String, String> {
    let text = text.trim();
    available
        .iter()
        .find(|name| name.eq_ignore_ascii_case(text))
        .cloned()
        .ok_or_else(|| {
            format!(
                "Unknown category \"{text}\". Available: {}.",
                available.join(", ")
            )
        })
}

// ---------------------------------------------------------------------
// #21 Batch pattern, #22 preview
// ---------------------------------------------------------------------

pub const MAX_BATCH_URLS: usize = 500;

/// Expand a batch pattern. The numeric range is written in brackets,
/// IDM-style: `https://host/file[001-010].zip` gives file001..file010
/// (zero-padding follows the wider end). A pattern without brackets
/// expands to itself. Ranges may count down ([010-001]).
pub fn expand_batch_pattern(pattern: &str) -> Result<Vec<String>, String> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Err("Enter a batch address, for example https://host/file[001-010].zip".into());
    }
    let Some(open) = pattern.find('[') else {
        if pattern.contains(']') {
            return Err("Batch pattern has a ] without a [.".into());
        }
        return Ok(vec![pattern.to_string()]);
    };
    let Some(close_rel) = pattern[open..].find(']') else {
        return Err("Batch pattern is missing the closing ].".into());
    };
    let close = open + close_rel;
    let inside = &pattern[open + 1..close];
    let (start_text, end_text) = inside
        .split_once('-')
        .ok_or_else(|| "Batch range must look like [001-010].".to_string())?;
    let start: u64 = start_text
        .trim()
        .parse()
        .map_err(|_| format!("Batch range start \"{start_text}\" is not a number."))?;
    let end: u64 = end_text
        .trim()
        .parse()
        .map_err(|_| format!("Batch range end \"{end_text}\" is not a number."))?;
    let width = start_text.trim().len().max(end_text.trim().len());
    let count = start.abs_diff(end) + 1;
    if count > MAX_BATCH_URLS as u64 {
        return Err(format!(
            "Batch range makes {count} addresses; the limit is {MAX_BATCH_URLS} at a time."
        ));
    }
    let (prefix, suffix) = (&pattern[..open], &pattern[close + 1..]);
    if suffix.contains('[') {
        return Err("Only one [start-end] range per batch pattern.".into());
    }
    let step: i64 = if end >= start { 1 } else { -1 };
    let mut out = Vec::with_capacity(count as usize);
    let mut n = start as i64;
    for _ in 0..count {
        out.push(format!("{prefix}{n:0width$}{suffix}"));
        n += step;
    }
    Ok(out)
}

/// #22 preview text: first `show` addresses plus a remainder line.
pub fn batch_preview_text(urls: &[String], show: usize) -> String {
    let mut lines: Vec<String> = urls.iter().take(show).cloned().collect();
    if urls.len() > show {
        lines.push(format!("… and {} more", urls.len() - show));
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------
// #23 Import URL list, #24 import/export selection
// ---------------------------------------------------------------------

/// Is this a download address JDM accepts from a list/clipboard?
pub fn looks_like_download_url(text: &str) -> bool {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ftp://"))
        && !text.contains(char::is_whitespace)
        && text.len() > 10
}

/// Parse an imported list: one address per line, blank lines and
/// `#` comment lines skipped, duplicates removed (first wins),
/// non-address lines reported back as skipped so the user sees what
/// was ignored instead of it vanishing.
pub fn parse_url_list(text: &str) -> (Vec<String>, Vec<String>) {
    let mut urls = Vec::new();
    let mut skipped = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_matches('"');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Tolerate "url  description" / "url,description" rows.
        let candidate = line
            .split([' ', '\t', ','])
            .next()
            .unwrap_or_default()
            .trim();
        if looks_like_download_url(candidate) {
            if !urls.iter().any(|u: &String| u == candidate) {
                urls.push(candidate.to_string());
            }
        } else {
            skipped.push(line.to_string());
        }
    }
    (urls, skipped)
}

/// #24 export format: comment header + one address per line, exactly
/// what `parse_url_list` reads back.
pub fn serialize_url_list(urls: &[String]) -> String {
    let mut out = String::from("# Jubayer Download Manager - exported download list\n");
    for url in urls {
        out.push_str(url);
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------
// #20 Add advanced, #27 save path, #16 move, #34 session refresh
// ---------------------------------------------------------------------

/// Validate the per-add fields of #20. Empty folder/category means
/// "use the defaults"; connections clamp to 1..=32 like everywhere.
pub fn validate_add_advanced(
    url: &str,
    folder: &str,
    connections_text: &str,
) -> Result<(String, Option<String>, u32), String> {
    let url = url.trim();
    if !looks_like_download_url(url) {
        return Err("Address must start with http://, https:// or ftp://".into());
    }
    let folder = folder.trim();
    let folder = if folder.is_empty() {
        None
    } else {
        Some(folder.to_string())
    };
    let connections = if connections_text.trim().is_empty() {
        0 // caller substitutes the Options default
    } else {
        connections_text
            .trim()
            .parse::<u32>()
            .map_err(|_| "Connections must be a number between 1 and 32.".to_string())?
            .clamp(1, 32)
    };
    Ok((url.to_string(), folder, connections))
}

/// #27/#16: a typed folder must be non-empty and not a file path
/// with a trailing separator problem; existence is the caller's
/// filesystem check (this stays pure).
pub fn validate_folder_path(text: &str) -> Result<String, String> {
    let text = text.trim().trim_matches('"').trim();
    if text.is_empty() {
        return Err("Enter a folder path, for example D:\\Downloads.".into());
    }
    if text.contains(['\n', '\r', '*', '?', '<', '>', '|']) {
        return Err("Folder path contains characters Windows does not allow.".into());
    }
    Ok(text.trim_end_matches(['\\', '/']).to_string())
}

/// #34: a refreshed session link must be a valid address; warn (do
/// not block) when it points at a different host than the original,
/// because that usually means the wrong link was pasted.
pub fn validate_session_refresh(old_url: &str, new_url: &str) -> Result<Option<String>, String> {
    let new_url = new_url.trim();
    if !looks_like_download_url(new_url) {
        return Err("New address must start with http://, https:// or ftp://".into());
    }
    if new_url == old_url.trim() {
        return Err("That is the same address as before; paste the fresh link.".into());
    }
    let old_host = crate::grabber::host_of(old_url);
    let new_host = crate::grabber::host_of(new_url);
    if old_host.is_some() && new_host.is_some() && old_host != new_host {
        return Ok(Some(format!(
            "Note: the new link is on {} but the download was from {}.",
            new_host.unwrap_or_default(),
            old_host.unwrap_or_default()
        )));
    }
    Ok(None)
}

// ---------------------------------------------------------------------
// #31 Start later
// ---------------------------------------------------------------------

/// Parse "in N minutes" (plain number) or a clock time "HH:MM"
/// (today, or tomorrow if already past) into a unix start time.
pub fn parse_start_later(text: &str, now_unix: i64, now_minute_of_day: u16) -> Result<i64, String> {
    let text = text.trim();
    if let Ok(minutes) = text.parse::<i64>() {
        if !(1..=60 * 24 * 7).contains(&minutes) {
            return Err("Delay must be between 1 minute and 7 days.".into());
        }
        return Ok(now_unix + minutes * 60);
    }
    let target = crate::settings::parse_time_hhmm(text).ok_or_else(|| {
        "Enter minutes from now (for example 30) or a time like 02:30.".to_string()
    })?;
    let mut delta_min = i64::from(target) - i64::from(now_minute_of_day % 1440);
    if delta_min <= 0 {
        delta_min += 1440; // tomorrow at that time
    }
    // Align to the start of the current minute so HH:MM means HH:MM:00-ish.
    Ok(now_unix - (now_unix.rem_euclid(60)) + delta_min * 60)
}

/// Persisted scheduled starts: "id:unix,id:unix".
pub fn serialize_scheduled_starts(map: &[(i64, i64)]) -> String {
    map.iter()
        .map(|(id, at)| format!("{id}:{at}"))
        .collect::<Vec<_>>()
        .join(",")
}

pub fn parse_scheduled_starts(text: &str) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    for token in text.split(',') {
        if let Some((id, at)) = token.trim().split_once(':') {
            if let (Ok(id), Ok(at)) = (id.parse::<i64>(), at.parse::<i64>()) {
                out.retain(|(existing, _)| *existing != id);
                out.push((id, at));
            }
        }
    }
    out
}

/// Ids whose start time has arrived (and which are not already
/// running/complete — the caller passes only startable ids).
pub fn due_scheduled_starts(map: &[(i64, i64)], now_unix: i64, startable: &[i64]) -> Vec<i64> {
    map.iter()
        .filter(|(id, at)| *at <= now_unix && startable.contains(id))
        .map(|(id, _)| *id)
        .collect()
}

// ---------------------------------------------------------------------
// #36 Segment detail, #37 progress speed limit
// ---------------------------------------------------------------------

/// Equal-share estimate per connection. Honest scope: the engine
/// does not expose live per-segment state to the UI yet, so this
/// splits downloaded/total evenly and the dialog says so.
pub fn segment_estimates(
    total: Option<u64>,
    downloaded: u64,
    connections: u32,
) -> Vec<(u64, Option<u64>)> {
    let n = u64::from(connections.clamp(1, 32));
    (0..n)
        .map(|i| {
            let done_share = downloaded / n + u64::from(i < downloaded % n);
            let total_share = total.map(|t| t / n + u64::from(i < t % n));
            (done_share, total_share)
        })
        .collect()
}

/// #37: KB/s field, 0 = unlimited, clamped like the Options field.
pub fn parse_speed_limit_kbps(text: &str) -> Result<u32, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(0);
    }
    text.parse::<u32>()
        .map(|v| v.min(1_000_000))
        .map_err(|_| "Speed limit must be a number of KB/s (0 = unlimited).".to_string())
}

// ---------------------------------------------------------------------
// #68 Site logins, #71 sounds, #75 hotkeys, #76 clipboard, #77 video
// ---------------------------------------------------------------------

/// #68 list text: host + username only. Passwords are session-only
/// and are never shown, logged, or persisted.
pub fn format_site_logins(logins: &[(String, String)]) -> String {
    if logins.is_empty() {
        return "No site logins in this session.\nWhen a site or proxy asks for a username and password, JDM keeps it for this session only and lists it here.".into();
    }
    let mut lines =
        vec!["Logins kept for this session only (passwords are never shown or saved):".to_string()];
    for (host, user) in logins {
        lines.push(format!("• {host} — user {user}"));
    }
    lines.join("\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEvent {
    Complete,
    Error,
    QueueFinished,
}

/// #71 decision: master switch + per-event switch.
pub fn should_play_sound(
    master: bool,
    on_complete: bool,
    on_error: bool,
    event: SoundEvent,
) -> bool {
    if !master {
        return false;
    }
    match event {
        SoundEvent::Complete | SoundEvent::QueueFinished => on_complete,
        SoundEvent::Error => on_error,
    }
}

/// #75: the add-download hotkey is Ctrl+<letter>. Parse one letter.
pub fn parse_hotkey_letter(text: &str) -> Result<char, String> {
    let text = text.trim().to_ascii_uppercase();
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Ok(c),
        _ => Err("Hotkey must be one letter A-Z (used as Ctrl+letter).".into()),
    }
}

/// #76: first download address inside clipboard text, if any. The
/// whole clipboard must be basically the address (a copied link),
/// not a paragraph that happens to contain one — that avoids
/// prompting while the user copies documents.
pub fn extract_clipboard_url(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.len() > 2048 {
        return None;
    }
    // Single token, or first line only.
    let first = trimmed.lines().next()?.trim();
    if looks_like_download_url(first) {
        return Some(first.to_string());
    }
    None
}

/// #77: video-capture formats field, normalised like file types.
pub fn normalize_video_formats(text: &str) -> String {
    crate::grabber::normalize_extensions(text).join(" ")
}

// ---------------------------------------------------------------------
// #89 Timed speed limit
// ---------------------------------------------------------------------

/// Is the timed limit window active at this minute? Handles windows
/// that wrap past midnight (23:00-06:00). start == stop = all day.
pub fn timed_limit_active(enabled: bool, start_minute: u16, stop_minute: u16, now: u16) -> bool {
    if !enabled {
        return false;
    }
    let (start, stop, now) = (start_minute % 1440, stop_minute % 1440, now % 1440);
    if start == stop {
        return true;
    }
    if start < stop {
        now >= start && now < stop
    } else {
        now >= start || now < stop
    }
}

/// Effective KB/s cap for a download starting now: the timed limit
/// wins inside its window when it is stricter (or the base is
/// unlimited); outside the window the base limit applies.
pub fn effective_speed_limit_kbps(
    base_kbps: u32,
    timed_enabled: bool,
    timed_start: u16,
    timed_stop: u16,
    timed_kbps: u32,
    now_minute: u16,
) -> u32 {
    if !timed_limit_active(timed_enabled, timed_start, timed_stop, now_minute) {
        return base_kbps;
    }
    match (base_kbps, timed_kbps) {
        (0, t) => t,
        (b, 0) => b,
        (b, t) => b.min(t),
    }
}

// ---------------------------------------------------------------------
// #92 Video quality, #93 tracks, #94 subtitles (pure pickers; the
// browser overlay that feeds them is the extension unit)
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoQuality {
    pub label: String,
    pub height: u32,
    pub bitrate_kbps: u32,
}

/// Parse "1080p:4500, 720p:2500, 480p" style quality lists.
pub fn parse_video_qualities(text: &str) -> Vec<VideoQuality> {
    let mut out = Vec::new();
    for token in text.split([',', ';', '\n']) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let (label, bitrate) = match token.split_once(':') {
            Some((l, b)) => (l.trim().to_string(), b.trim().parse().unwrap_or(0)),
            None => (token.to_string(), 0),
        };
        let height: u32 = label.trim_end_matches(['p', 'P']).parse().unwrap_or(0);
        out.push(VideoQuality {
            label,
            height,
            bitrate_kbps: bitrate,
        });
    }
    out
}

/// Best quality at or under the height cap (0 cap = best overall).
/// Falls back to the smallest available when all exceed the cap.
pub fn pick_video_quality(qualities: &[VideoQuality], max_height: u32) -> Option<&VideoQuality> {
    if qualities.is_empty() {
        return None;
    }
    let mut sorted: Vec<&VideoQuality> = qualities.iter().collect();
    sorted.sort_by_key(|q| (q.height, q.bitrate_kbps));
    if max_height == 0 {
        return sorted.last().copied();
    }
    sorted
        .iter()
        .rev()
        .find(|q| q.height <= max_height)
        .copied()
        .or_else(|| sorted.first().copied())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTrack {
    pub id: String,
    pub kind: String, // "video" / "audio" / "subtitle"
    pub language: String,
    pub label: String,
}

/// Parse "id|kind|language|label" lines (the shape the extension
/// will send; own format, documented here).
pub fn parse_media_tracks(text: &str) -> Vec<MediaTrack> {
    text.lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('|').map(|p| p.trim()).collect();
            if parts.len() < 2 || parts[0].is_empty() {
                return None;
            }
            Some(MediaTrack {
                id: parts[0].to_string(),
                kind: parts[1].to_ascii_lowercase(),
                language: parts.get(2).copied().unwrap_or_default().to_string(),
                label: parts.get(3).copied().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// #93 default: first video track + first audio track (either may be
/// absent for audio-only / video-only streams).
pub fn pick_default_tracks(tracks: &[MediaTrack]) -> (Option<&MediaTrack>, Option<&MediaTrack>) {
    (
        tracks.iter().find(|t| t.kind == "video"),
        tracks.iter().find(|t| t.kind == "audio"),
    )
}

/// #94: subtitle track matching the preferred language (prefix match,
/// so "bn" matches "bn-BD"); falls back to English, then the first.
pub fn pick_subtitle<'a>(tracks: &'a [MediaTrack], preferred: &str) -> Option<&'a MediaTrack> {
    let subs: Vec<&MediaTrack> = tracks.iter().filter(|t| t.kind == "subtitle").collect();
    let preferred = preferred.trim().to_ascii_lowercase();
    if !preferred.is_empty() {
        if let Some(found) = subs
            .iter()
            .find(|t| t.language.to_ascii_lowercase().starts_with(&preferred))
        {
            return Some(found);
        }
    }
    subs.iter()
        .find(|t| t.language.to_ascii_lowercase().starts_with("en"))
        .copied()
        .or_else(|| subs.first().copied())
}

// ---------------------------------------------------------------------
// Queue on-complete actions (props::QueueCompleteAction execution)
// ---------------------------------------------------------------------

/// Which action really runs: the Queue Properties choice, with the
/// older Scheduler "shut down after queue" checkbox honoured when
/// the queue choice is still "Do nothing".
pub fn resolve_queue_action(
    queue_choice: QueueCompleteAction,
    scheduler_shutdown: bool,
) -> QueueCompleteAction {
    if queue_choice == QueueCompleteAction::Nothing && scheduler_shutdown {
        QueueCompleteAction::ShutdownPc
    } else {
        queue_choice
    }
}

/// Snapshot of the whole list for drain detection. `busy` counts
/// live Downloading/Probing, `queued` counts items waiting to start
/// (not busy, not finished), the rest are terminal-ish counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueSnapshot {
    pub busy: usize,
    pub queued: usize,
    pub complete: usize,
    pub paused: usize,
    pub error: usize,
}

/// Build a snapshot from (stored status, live status text) pairs.
/// Live text wins while a worker thread is running, because the
/// stored status only changes at the end of a download.
pub fn queue_snapshot<'a, I>(rows: I) -> QueueSnapshot
where
    I: IntoIterator<Item = (DownloadStatus, Option<&'a str>)>,
{
    let mut snap = QueueSnapshot::default();
    for (stored, live) in rows {
        match live {
            Some("Downloading") | Some("Probing") => snap.busy += 1,
            Some("Complete") => snap.complete += 1,
            Some("Paused") => snap.paused += 1,
            Some(text) if text.starts_with("Error") || text == "Authentication required" => {
                snap.error += 1
            }
            _ => match stored {
                DownloadStatus::Downloading | DownloadStatus::Probing => snap.busy += 1,
                DownloadStatus::Queued => snap.queued += 1,
                DownloadStatus::Complete => snap.complete += 1,
                DownloadStatus::Paused | DownloadStatus::Stopped => snap.paused += 1,
                DownloadStatus::Error => snap.error += 1,
            },
        }
    }
    snap
}

/// Fires exactly once when the queue drains: it was busy, now
/// nothing is busy or waiting, at least one download completed
/// during the busy period, and the user did not pause/stop or hit
/// new errors on the way (a manual Stop All or a failed queue must
/// never trigger shutdown/run-program). Re-arms on the next busy
/// period, so a second queue run fires again — once.
#[derive(Debug, Clone, Default)]
pub struct QueueDrainTracker {
    armed: bool,
    complete_at_arm: usize,
    paused_at_arm: usize,
    error_at_arm: usize,
}

impl QueueDrainTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Observe one snapshot; returns true on the single tick where
    /// the on-complete action should run.
    pub fn observe(&mut self, snap: QueueSnapshot) -> bool {
        if snap.busy > 0 {
            if !self.armed {
                self.armed = true;
                self.complete_at_arm = snap.complete;
                self.paused_at_arm = snap.paused;
                self.error_at_arm = snap.error;
            }
            return false;
        }
        if !self.armed {
            return false;
        }
        if snap.queued > 0 {
            return false; // still waiting to start; stay armed
        }
        // Drained. Disarm first so it can only ever fire once.
        self.armed = false;
        snap.complete > self.complete_at_arm
            && snap.paused <= self.paused_at_arm
            && snap.error <= self.error_at_arm
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }
}

/// Split a Run-Program command into program + arguments, honouring a
/// quoted program path: `"C:\My Tools\done.exe" --flag` ->
/// (`C:\My Tools\done.exe`, `--flag`).
pub fn split_program_command(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    if command.is_empty() {
        return None;
    }
    if let Some(rest) = command.strip_prefix('"') {
        let (program, args) = rest.split_once('"')?;
        let program = program.trim();
        if program.is_empty() {
            return None;
        }
        return Some((program.to_string(), args.trim().to_string()));
    }
    match command.split_once(char::is_whitespace) {
        Some((program, args)) => Some((program.to_string(), args.trim().to_string())),
        None => Some((command.to_string(), String::new())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, status: DownloadStatus) -> DownloadItem {
        let mut it = DownloadItem::new(format!("https://host/{name}"), name, "C:\\DL");
        it.status = status;
        it
    }

    #[test]
    fn columns_parse_mask_round_trip() {
        let mask = parse_column_visibility("name, size, status").unwrap();
        assert_eq!(
            mask,
            vec![true, false, true, true, false, false, false, false]
        );
        assert_eq!(column_visibility_text(&mask), "File Name, Size, Status");
        assert_eq!(parse_column_mask(&serialize_column_mask(&mask)), mask);
        assert!(parse_column_visibility("").unwrap().iter().all(|v| *v));
        assert!(parse_column_visibility("bogus").is_err());
        // File Name forced on even if only Size was asked for.
        assert!(parse_column_visibility("size").unwrap()[0]);
    }

    #[test]
    fn search_filter_sort() {
        let mut a = item("Movie.MKV", DownloadStatus::Complete);
        a.category = "Video".into();
        a.size = Some(500);
        let mut b = item("setup.exe", DownloadStatus::Paused);
        b.size = Some(50);
        assert!(matches_search(&a, "movie"));
        assert!(matches_search(&a, "VIDEO"));
        assert!(!matches_search(&a, "setup"));
        assert!(matches_search(&b, ""));
        assert_eq!(
            parse_status_filter("paused").unwrap(),
            StatusFilter::Only(DownloadStatus::Paused)
        );
        assert!(parse_status_filter("bogus").is_err());
        assert!(StatusFilter::Unfinished.matches(DownloadStatus::Error));
        assert!(!StatusFilter::Unfinished.matches(DownloadStatus::Complete));

        let mut items = vec![a.clone(), b.clone()];
        sort_items(&mut items, parse_sort_spec("size", "asc").unwrap());
        assert_eq!(items[0].file_name, "setup.exe");
        sort_items(&mut items, parse_sort_spec("size", "desc").unwrap());
        assert_eq!(items[0].file_name, "Movie.MKV");
        sort_items(&mut items, parse_sort_spec("name", "asc").unwrap());
        assert_eq!(items[0].file_name, "Movie.MKV");
        assert!(parse_sort_spec("bogus", "asc").is_err());
        assert!(parse_sort_spec("name", "sideways").is_err());
    }

    #[test]
    fn queue_order_move_and_apply() {
        let all = vec![1, 2, 3];
        assert_eq!(move_in_order(&[], &all, 3, MoveDir::Up), vec![1, 3, 2]);
        assert_eq!(
            move_in_order(&[1, 3, 2], &all, 1, MoveDir::Up),
            vec![1, 3, 2]
        );
        assert_eq!(
            move_in_order(&[1, 3, 2], &all, 1, MoveDir::Down),
            vec![3, 1, 2]
        );
        // Stale ids are dropped, missing ids appended.
        assert_eq!(
            move_in_order(&[9, 2], &all, 2, MoveDir::Down),
            vec![1, 2, 3]
        );
        assert_eq!(parse_id_list(&serialize_id_list(&all)), all);

        let mut items = vec![
            item("a", DownloadStatus::Queued),
            item("b", DownloadStatus::Queued),
            item("c", DownloadStatus::Queued),
        ];
        for (i, it) in items.iter_mut().enumerate() {
            it.id = jdm_core::DownloadId(i as i64 + 1);
        }
        apply_queue_order(&mut items, &[3, 1]);
        assert_eq!(
            items.iter().map(|i| i.id.0).collect::<Vec<_>>(),
            vec![3, 1, 2]
        );
    }

    #[test]
    fn categories_validate_rename_resolve() {
        let existing = vec!["General".to_string(), "Games".to_string()];
        assert_eq!(
            validate_category_name("  Books ", &existing).unwrap(),
            "Books"
        );
        assert!(validate_category_name("games", &existing).is_err());
        assert!(validate_category_name("Finished", &existing).is_err());
        assert!(validate_category_name("a/b", &existing).is_err());
        assert!(validate_category_name("", &existing).is_err());

        let customs = parse_custom_categories("Games; Books ;games;");
        assert_eq!(customs, vec!["Games".to_string(), "Books".to_string()]);
        assert_eq!(
            rename_custom_category(&customs, "books", "Ebooks").unwrap(),
            vec!["Games".to_string(), "Ebooks".to_string()]
        );
        assert!(rename_custom_category(&customs, "Video", "Movies").is_err());
        assert_eq!(serialize_custom_categories(&customs), "Games;Books");
        assert_eq!(
            resolve_category_name("video", &["Video".to_string()]).unwrap(),
            "Video"
        );
        assert!(resolve_category_name("nope", &existing).is_err());
    }

    #[test]
    fn batch_expand_and_preview() {
        let urls = expand_batch_pattern("https://h/file[001-003].zip").unwrap();
        assert_eq!(
            urls,
            vec![
                "https://h/file001.zip",
                "https://h/file002.zip",
                "https://h/file003.zip"
            ]
        );
        let down = expand_batch_pattern("https://h/f[3-1].bin").unwrap();
        assert_eq!(down[0], "https://h/f3.bin");
        assert_eq!(down[2], "https://h/f1.bin");
        assert_eq!(expand_batch_pattern("https://h/one.zip").unwrap().len(), 1);
        assert!(expand_batch_pattern("https://h/f[1-9999].zip").is_err());
        assert!(expand_batch_pattern("https://h/f[abc].zip").is_err());
        assert!(expand_batch_pattern("https://h/f[1-2][3-4].zip").is_err());
        assert!(expand_batch_pattern("").is_err());
        let preview = batch_preview_text(&urls, 2);
        assert!(preview.contains("… and 1 more"));
    }

    #[test]
    fn url_list_parse_export_round_trip() {
        let text =
            "# comment\nhttps://h/a.zip\n\nhttps://h/a.zip\nnot a url\nhttps://h/b.zip,desc\n";
        let (urls, skipped) = parse_url_list(text);
        assert_eq!(urls, vec!["https://h/a.zip", "https://h/b.zip"]);
        assert_eq!(skipped, vec!["not a url"]);
        let exported = serialize_url_list(&urls);
        let (back, skipped) = parse_url_list(&exported);
        assert_eq!(back, urls);
        assert!(skipped.is_empty());
        assert!(looks_like_download_url("https://h/a.zip"));
        assert!(!looks_like_download_url("https://h/a b.zip"));
        assert!(!looks_like_download_url("file:///etc/passwd"));
    }

    #[test]
    fn advanced_folder_session_validation() {
        let (url, folder, conn) =
            validate_add_advanced(" https://h/a.zip ", " D:\\DL ", "99").unwrap();
        assert_eq!(url, "https://h/a.zip");
        assert_eq!(folder.as_deref(), Some("D:\\DL"));
        assert_eq!(conn, 32);
        assert_eq!(validate_add_advanced("https://h/a", "", "").unwrap().2, 0);
        assert!(validate_add_advanced("notaurl", "", "").is_err());
        assert_eq!(validate_folder_path("\"D:\\DL\\\"").unwrap(), "D:\\DL");
        assert!(validate_folder_path("").is_err());
        assert!(validate_folder_path("D:\\a*b").is_err());
        assert_eq!(
            validate_session_refresh("https://h/old?x=1", "https://h/new?x=2").unwrap(),
            None
        );
        assert!(
            validate_session_refresh("https://h/old", "https://other/new")
                .unwrap()
                .is_some()
        );
        assert!(validate_session_refresh("https://h/old", "https://h/old").is_err());
    }

    #[test]
    fn start_later_parse_and_due() {
        let now = 1_700_000_000;
        assert_eq!(parse_start_later("30", now, 600).unwrap(), now + 1800);
        assert!(parse_start_later("0", now, 600).is_err());
        // 10:00 now, target 02:30 -> tomorrow (+16.5h from minute start).
        let at = parse_start_later("02:30", now, 600).unwrap();
        assert_eq!(at, now - (now.rem_euclid(60)) + (990 * 60));
        assert!(parse_start_later("soon", now, 600).is_err());
        let map = parse_scheduled_starts(&serialize_scheduled_starts(&[(1, 100), (2, 200)]));
        assert_eq!(map, vec![(1, 100), (2, 200)]);
        assert_eq!(due_scheduled_starts(&map, 150, &[1, 2]), vec![1]);
        assert!(due_scheduled_starts(&map, 150, &[2]).is_empty());
    }

    #[test]
    fn segments_speed_logins_sounds_hotkey_clipboard() {
        let segs = segment_estimates(Some(100), 40, 4);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs.iter().map(|(d, _)| d).sum::<u64>(), 40);
        assert_eq!(segs.iter().filter_map(|(_, t)| *t).sum::<u64>(), 100);
        assert_eq!(parse_speed_limit_kbps("512").unwrap(), 512);
        assert_eq!(parse_speed_limit_kbps("").unwrap(), 0);
        assert!(parse_speed_limit_kbps("-1").is_err());

        let text = format_site_logins(&[("example.com".into(), "jubayer".into())]);
        assert!(text.contains("example.com"));
        assert!(format_site_logins(&[]).contains("No site logins"));

        assert!(should_play_sound(true, true, false, SoundEvent::Complete));
        assert!(!should_play_sound(true, true, false, SoundEvent::Error));
        assert!(!should_play_sound(false, true, true, SoundEvent::Complete));

        assert_eq!(parse_hotkey_letter("n").unwrap(), 'N');
        assert!(parse_hotkey_letter("NN").is_err());
        assert!(parse_hotkey_letter("1").is_err());

        assert_eq!(
            extract_clipboard_url("  https://h/a.zip \n").as_deref(),
            Some("https://h/a.zip")
        );
        assert_eq!(
            extract_clipboard_url("read this https://h/a.zip please"),
            None
        );
        assert_eq!(normalize_video_formats("MP4, .mkv WEBM"), "mp4 mkv webm");
    }

    #[test]
    fn timed_limit_window_and_effective() {
        // 23:00-06:00 wraps midnight.
        assert!(timed_limit_active(true, 23 * 60, 6 * 60, 23 * 60 + 30));
        assert!(timed_limit_active(true, 23 * 60, 6 * 60, 5 * 60));
        assert!(!timed_limit_active(true, 23 * 60, 6 * 60, 12 * 60));
        assert!(!timed_limit_active(false, 0, 0, 12 * 60));
        assert!(timed_limit_active(true, 60, 60, 12 * 60)); // all day
        assert_eq!(effective_speed_limit_kbps(0, true, 0, 0, 256, 100), 256);
        assert_eq!(effective_speed_limit_kbps(128, true, 0, 0, 256, 100), 128);
        assert_eq!(
            effective_speed_limit_kbps(128, true, 600, 660, 256, 100),
            128
        );
    }

    #[test]
    fn video_quality_tracks_subtitles() {
        let qualities = parse_video_qualities("1080p:4500, 720p:2500, 480p");
        assert_eq!(qualities.len(), 3);
        assert_eq!(pick_video_quality(&qualities, 720).unwrap().label, "720p");
        assert_eq!(pick_video_quality(&qualities, 0).unwrap().label, "1080p");
        assert_eq!(pick_video_quality(&qualities, 360).unwrap().label, "480p");
        assert!(pick_video_quality(&[], 720).is_none());

        let tracks = parse_media_tracks(
            "v1|video||1080p\n a1|audio|en|English\n s1|subtitle|bn-BD|Bangla\n s2|subtitle|en|English subs",
        );
        assert_eq!(tracks.len(), 4);
        let (video, audio) = pick_default_tracks(&tracks);
        assert_eq!(video.unwrap().id, "v1");
        assert_eq!(audio.unwrap().id, "a1");
        assert_eq!(pick_subtitle(&tracks, "bn").unwrap().id, "s1");
        assert_eq!(pick_subtitle(&tracks, "fr").unwrap().id, "s2");
    }

    #[test]
    fn queue_drain_fires_once_and_rearms() {
        let snap = |busy, queued, complete, paused, error| QueueSnapshot {
            busy,
            queued,
            complete,
            paused,
            error,
        };
        let mut tracker = QueueDrainTracker::new();
        assert!(!tracker.observe(snap(0, 0, 5, 0, 0))); // idle, never armed
        assert!(!tracker.observe(snap(2, 1, 5, 0, 0))); // busy: arm
        assert!(tracker.is_armed());
        assert!(!tracker.observe(snap(1, 0, 6, 0, 0))); // one done, one running
        assert!(tracker.observe(snap(0, 0, 7, 0, 0))); // drained: fire
        assert!(!tracker.observe(snap(0, 0, 7, 0, 0))); // once only
                                                        // Second run fires again, once.
        assert!(!tracker.observe(snap(1, 0, 7, 0, 0)));
        assert!(tracker.observe(snap(0, 0, 8, 0, 0)));
    }

    #[test]
    fn queue_drain_never_fires_on_pause_error_or_waiting() {
        let snap = |busy, queued, complete, paused, error| QueueSnapshot {
            busy,
            queued,
            complete,
            paused,
            error,
        };
        // Manual stop-all: paused grows -> no fire.
        let mut t = QueueDrainTracker::new();
        t.observe(snap(2, 0, 0, 0, 0));
        assert!(!t.observe(snap(0, 0, 1, 1, 0)));
        // A download errored during the run -> no fire.
        let mut t = QueueDrainTracker::new();
        t.observe(snap(2, 0, 0, 0, 0));
        assert!(!t.observe(snap(0, 0, 1, 0, 1)));
        // Nothing completed (all were already complete) -> no fire.
        let mut t = QueueDrainTracker::new();
        t.observe(snap(1, 0, 3, 0, 0));
        assert!(!t.observe(snap(0, 0, 3, 0, 0)));
        // Queued items still waiting: stay armed until they run.
        let mut t = QueueDrainTracker::new();
        t.observe(snap(1, 2, 0, 0, 0));
        assert!(!t.observe(snap(0, 2, 1, 0, 0)));
        assert!(t.is_armed());
        t.observe(snap(2, 0, 1, 0, 0));
        assert!(t.observe(snap(0, 0, 3, 0, 0)));
        // Pre-existing paused/error items do not block a clean run.
        let mut t = QueueDrainTracker::new();
        t.observe(snap(1, 0, 0, 2, 1));
        assert!(t.observe(snap(0, 0, 1, 2, 1)));
    }

    #[test]
    fn queue_snapshot_and_action_resolution() {
        let snap = queue_snapshot([
            (DownloadStatus::Queued, Some("Downloading")),
            (DownloadStatus::Queued, None),
            (DownloadStatus::Downloading, Some("Complete")),
            (DownloadStatus::Paused, None),
            (DownloadStatus::Error, Some("Error: boom")),
        ]);
        assert_eq!(
            snap,
            QueueSnapshot {
                busy: 1,
                queued: 1,
                complete: 1,
                paused: 1,
                error: 1
            }
        );
        assert_eq!(
            resolve_queue_action(QueueCompleteAction::Nothing, true),
            QueueCompleteAction::ShutdownPc
        );
        assert_eq!(
            resolve_queue_action(QueueCompleteAction::RunProgram, true),
            QueueCompleteAction::RunProgram
        );
        assert_eq!(
            split_program_command("\"C:\\My Tools\\done.exe\" --flag"),
            Some(("C:\\My Tools\\done.exe".into(), "--flag".into()))
        );
        assert_eq!(
            split_program_command("notepad.exe"),
            Some(("notepad.exe".into(), String::new()))
        );
        assert_eq!(split_program_command("  "), None);
    }
}

/// Plan for the download-table diff (R1: BUG-FN-02/FN-03/PERF-01):
/// turn the current ListView rows (row order = download ids kept in
/// each row's `lParam`) into the desired order with minimal churn so
/// the selection and scroll position survive and nothing flickers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowPlan {
    /// Original row indices to delete (caller iterates descending).
    pub delete_rows: Vec<usize>,
    /// Rows to insert: (download id, desired position).
    pub inserts: Vec<(i64, usize)>,
    /// True when the surviving rows would land in a different order:
    /// the caller rebuilds the whole list instead of diffing.
    pub rebuild: bool,
}

/// Diff the current row ids against the desired row ids. Deletes are
/// applied first (descending), then inserts (ascending desired
/// position), then every row is updated in place.
pub fn row_plan(existing: &[i64], desired: &[i64]) -> RowPlan {
    let desired_set: std::collections::HashSet<i64> = desired.iter().copied().collect();
    let existing_set: std::collections::HashSet<i64> = existing.iter().copied().collect();
    let delete_rows: Vec<usize> = existing
        .iter()
        .enumerate()
        .filter(|(_, id)| !desired_set.contains(id))
        .map(|(i, _)| i)
        .collect();
    let surviving: Vec<i64> = existing
        .iter()
        .copied()
        .filter(|id| desired_set.contains(id))
        .collect();
    let desired_surviving: Vec<i64> = desired
        .iter()
        .copied()
        .filter(|id| existing_set.contains(id))
        .collect();
    let inserts: Vec<(i64, usize)> = desired
        .iter()
        .enumerate()
        .filter(|(_, id)| !existing_set.contains(id))
        .map(|(k, id)| (*id, k))
        .collect();
    // Duplicates (a download listed twice) or a reordering cannot be
    // expressed as insert+update: rebuild once instead.
    if surviving != desired_surviving {
        return RowPlan {
            delete_rows,
            inserts: Vec::new(),
            rebuild: true,
        };
    }
    RowPlan {
        delete_rows,
        inserts,
        rebuild: false,
    }
}

#[cfg(test)]
mod row_plan_tests {
    use super::row_plan;

    #[test]
    fn identical_rows_need_nothing() {
        let plan = row_plan(&[1, 2, 3], &[1, 2, 3]);
        assert_eq!(
            plan,
            super::RowPlan {
                delete_rows: vec![],
                inserts: vec![],
                rebuild: false
            }
        );
    }

    #[test]
    fn append_and_prepend_insert_only() {
        assert_eq!(row_plan(&[1, 2], &[1, 2, 3]).inserts, vec![(3, 2)]);
        assert_eq!(row_plan(&[2], &[1, 2]).inserts, vec![(1, 0)]);
    }

    #[test]
    fn removed_row_is_deleted() {
        let plan = row_plan(&[1, 2, 3], &[1, 3]);
        assert_eq!(plan.delete_rows, vec![1]);
        assert!(plan.inserts.is_empty());
        assert!(!plan.rebuild);
    }

    #[test]
    fn mixed_delete_and_insert() {
        let plan = row_plan(&[1, 2, 5], &[1, 3, 4, 5]);
        assert_eq!(plan.delete_rows, vec![1]);
        assert_eq!(plan.inserts, vec![(3, 1), (4, 2)]);
        assert!(!plan.rebuild);
    }

    #[test]
    fn reordering_rebuilds() {
        assert!(row_plan(&[1, 2, 3], &[3, 2, 1]).rebuild);
    }

    #[test]
    fn duplicate_existing_rebuilds() {
        assert!(row_plan(&[1, 1], &[1]).rebuild);
    }

    #[test]
    fn from_empty_all_inserts() {
        let plan = row_plan(&[], &[7, 8]);
        assert_eq!(plan.inserts, vec![(7, 0), (8, 1)]);
    }
}

/// R6 (BUG-FN-20): truncate to at most `max_bytes` without slicing
/// through a multi-byte character — a byte-oriented fallback in the
/// "Download complete" dialog could panic (panic = abort) on file
/// names longer than 60 bytes with Bangla/other multi-byte characters.
pub fn truncate_at_boundary(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut cut = max_bytes;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    &s[..cut]
}

#[cfg(test)]
mod truncate_tests {
    use super::truncate_at_boundary;

    #[test]
    fn short_strings_pass_through() {
        assert_eq!(truncate_at_boundary("hello", 60), "hello");
    }

    #[test]
    fn ascii_cut() {
        assert_eq!(truncate_at_boundary(&"a".repeat(100), 57), &"a".repeat(57));
    }

    #[test]
    fn multibyte_never_panic() {
        // Bangla letters are 3 bytes: 40 chars = 120 bytes.
        let s = "ক".repeat(40);
        assert_eq!(truncate_at_boundary(&s, 57).len(), 57);
        // Mixed: 1 ascii + 30 Bangla = 91 bytes; byte 60 is mid-char.
        let mixed = format!("a{}", "ক".repeat(30));
        let cut = truncate_at_boundary(&mixed, 60);
        assert!(mixed.starts_with(cut));
        assert!(cut.is_char_boundary(cut.len()));
        assert!(cut.len() <= 60);
    }
}

/// R7 (BUG-FN-08): pick the next downloads to start so that at most
/// `max_parallel` run at once. Returns the ids to start, in queue
/// order. Only items that are neither finished nor already running are
/// considered.
pub fn next_queued(
    items: &[(i64, u8, bool, bool, bool)],
    max_parallel: u32,
    running: usize,
) -> Vec<i64> {
    // Tuple items: (id, status_code, complete, downloading, probing).
    let slots = (max_parallel.clamp(1, 32) as usize).saturating_sub(running);
    let mut out = Vec::new();
    if slots == 0 {
        return out;
    }
    for (id, _status, complete, downloading, probing) in items {
        if out.len() >= slots {
            break;
        }
        if *complete || *downloading || *probing {
            continue;
        }
        out.push(*id);
    }
    out
}

#[cfg(test)]
mod queue_tests {
    use super::next_queued;

    #[test]
    fn respects_max_parallel() {
        let items = vec![
            (1, 0, false, false, false),
            (2, 0, false, false, false),
            (3, 0, false, false, false),
            (4, 0, false, false, false),
        ];
        assert_eq!(next_queued(&items, 3, 0), vec![1, 2, 3]);
        assert_eq!(next_queued(&items, 3, 2), vec![1]);
        assert!(next_queued(&items, 3, 3).is_empty());
    }

    #[test]
    fn skips_complete_and_running() {
        let items = vec![
            (1, 0, true, false, false),
            (2, 0, false, true, false),
            (3, 0, false, false, true),
            (4, 0, false, false, false),
        ];
        assert_eq!(next_queued(&items, 8, 0), vec![4]);
    }

    #[test]
    fn clamps_parallel() {
        let items = vec![(1, 0, false, false, false), (2, 0, false, false, false)];
        assert_eq!(next_queued(&items, 99, 0).len(), 2);
    }
}

/// R15 (reference comparison #3): saved site logins — the IDM-style
/// "Sites Logins" Configuration page. One record per line, fields
/// separated by single tabs: `host<TAB>username<TAB>password`. The
/// password stays inside the local settings store only; nothing ever
/// prints or logs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteLogin {
    pub host: String,
    pub username: String,
    pub password: String,
}

fn site_login_field_ok(s: &str) -> bool {
    // Tabs cannot appear inside a field (the line is tab-split), so
    // only control characters are dangerous here.
    !s.is_empty() && s.len() <= 255 && !s.chars().any(char::is_control)
}

/// Parse the stored text; malformed lines are skipped (a hand-edited
/// store file must never break startup).
pub fn parse_site_logins(text: &str) -> Vec<SiteLogin> {
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        let host = parts[0].trim();
        let username = parts[1].trim();
        let password = parts.get(2).copied().unwrap_or("");
        if !site_login_field_ok(host) || !site_login_field_ok(username) {
            continue;
        }
        out.push(SiteLogin {
            host: host.to_string(),
            username: username.to_string(),
            password: password.to_string(),
        });
    }
    out
}

/// Serialise back to the store format (host, username, password).
pub fn site_logins_to_text(logins: &[SiteLogin]) -> String {
    logins
        .iter()
        .map(|l| format!("{}\t{}\t{}", l.host, l.username, l.password))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Find the login for a host: exact match first, then suffix match so
/// "example.com" also serves "www.example.com" and "cdn.example.com".
pub fn find_site_login<'a>(logins: &'a [SiteLogin], host: &str) -> Option<&'a SiteLogin> {
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    logins
        .iter()
        .find(|l| l.host.to_ascii_lowercase() == host)
        .or_else(|| {
            logins.iter().find(|l| {
                let saved = l.host.to_ascii_lowercase();
                host.ends_with(&format!(".{saved}"))
            })
        })
}

#[cfg(test)]
mod site_login_tests {
    use super::*;

    #[test]
    fn round_trip_and_find() {
        let logins = vec![
            SiteLogin {
                host: "example.com".into(),
                username: "bob".into(),
                password: "secret".into(),
            },
            SiteLogin {
                host: "host.org".into(),
                username: "ali".into(),
                password: String::new(),
            },
        ];
        let text = site_logins_to_text(&logins);
        assert_eq!(parse_site_logins(&text), logins);
        assert_eq!(
            find_site_login(&logins, "example.com").unwrap().username,
            "bob"
        );
        // Suffix match serves subdomains.
        assert_eq!(
            find_site_login(&logins, "www.example.com")
                .unwrap()
                .username,
            "bob"
        );
        assert_eq!(find_site_login(&logins, "notexample.com"), None);
        assert_eq!(find_site_login(&logins, ""), None);
    }

    #[test]
    fn malformed_lines_are_skipped() {
        let text = "badline\nhost\tonly-two\n\th\t\nhost3\tuser3\tpass3";
        let out = parse_site_logins(text);
        // "host<tab>only-two" is a valid passwordless login.
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(out[0].host, "host");
        assert_eq!(out[0].password, "");
        assert_eq!(out[1].password, "pass3");
    }

    #[test]
    fn control_characters_are_rejected() {
        let text = "ho\u{0007}st\tuser";
        assert!(parse_site_logins(text).is_empty());
        let text2 = "host\tu\u{0001}ser";
        assert!(parse_site_logins(text2).is_empty());
    }
}
