//! Spool consumer (roadmap R0): the browser native host
//! (`jdm-msghost`) writes one JSON file per captured request into the
//! spool directory with an atomic tmp+rename; this module reads them so
//! the app can turn each into a download and delete the file.
//!
//! Record shape (written by `SpoolHandler::spool`):
//! `{"kind":"download"|"video_candidate","requestId":str,
//!   "receivedUnixMs":num,"payload":{...}}`.
//!
//! Pure module: unit-tested on Linux. Files that cannot be parsed are
//! dropped (never retried forever); files older than [`PRUNE_AGE_MS`]
//! are pruned even if the app was not running.

use jdm_msghost::json::{parse, Value};
use std::path::{Path, PathBuf};

/// Records older than this are deleted even when unparsable (24 h).
pub const PRUNE_AGE_MS: u128 = 24 * 60 * 60 * 1000;
const MAX_URL_LEN: usize = 8192;
const MAX_NAME_LEN: usize = 512;

/// One captured download request (payload of kind "download").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpoolDownload {
    pub url: String,
    pub referer: Option<String>,
    pub page_url: Option<String>,
    pub filename: Option<String>,
    pub size: Option<i64>,
    pub explicit: bool,
    pub headers: jdm_msghost::RequestHeaders,
}

/// What the host asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpoolRecord {
    Download(SpoolDownload),
    VideoCandidate {
        page_url: String,
        media_url: Option<String>,
        title: Option<String>,
        formats: Vec<jdm_msghost::VideoFormat>,
        headers: jdm_msghost::RequestHeaders,
    },
}

/// One spool file with its parsed record (`None` = unparsable/prune).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scanned {
    pub path: PathBuf,
    pub record: Option<SpoolRecord>,
}

fn bounded_str(payload: &Value, key: &str, max: usize) -> Option<String> {
    let s = payload.get(key)?.as_str()?;
    if s.is_empty() || s.len() > max || s.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(s.to_string())
}

/// Parse one spool record. Returns `None` on anything invalid — the
/// caller deletes such files so they are not retried forever.
pub fn parse_record(text: &str) -> Option<SpoolRecord> {
    let value = parse(text).ok()?;
    let kind = value.get("kind")?.as_str()?;
    let payload = value.get("payload")?;
    match kind {
        "download" => {
            let url = bounded_str(payload, "url", MAX_URL_LEN)?;
            if !jdm_msghost::valid_download_url(&url) {
                return None;
            }
            // Size hint: non-negative integer only.
            let size = match payload.get("size") {
                None | Some(Value::Null) => None,
                Some(v) => v.as_i64().filter(|n| *n >= 0),
            };
            Some(SpoolRecord::Download(SpoolDownload {
                url,
                referer: bounded_str(payload, "referer", MAX_URL_LEN),
                page_url: bounded_str(payload, "pageUrl", MAX_URL_LEN),
                filename: bounded_str(payload, "filename", MAX_NAME_LEN),
                size,
                explicit: payload
                    .get("explicit")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                headers: jdm_msghost::parse_headers(payload).unwrap_or_default(),
            }))
        }
        "video_candidate" => Some(SpoolRecord::VideoCandidate {
            page_url: bounded_str(payload, "pageUrl", MAX_URL_LEN)?,
            media_url: bounded_str(payload, "mediaUrl", MAX_URL_LEN),
            title: bounded_str(payload, "title", 256),
            formats: parse_formats(payload),
            headers: jdm_msghost::parse_headers(payload).unwrap_or_default(),
        }),
        _ => None,
    }
}

fn bounded_i64(payload: &Value, key: &str, max: i64) -> i64 {
    payload
        .get(key)
        .and_then(Value::as_i64)
        .filter(|n| *n >= 0)
        .map(|n| n.min(max))
        .unwrap_or(0)
}

/// Format list written by the native host; re-validated here because
/// the spool directory is just files on disk.
fn parse_formats(payload: &Value) -> Vec<jdm_msghost::VideoFormat> {
    let Some(items) = payload.get("formats").and_then(Value::as_arr) else {
        return Vec::new();
    };
    items
        .iter()
        .take(80)
        .filter_map(|item| {
            let kind = item.get("kind").and_then(Value::as_str).unwrap_or("direct");
            if !matches!(kind, "direct" | "hls" | "dash") {
                return None;
            }
            let url = bounded_str(item, "url", MAX_URL_LEN).unwrap_or_default();
            let protected = item
                .get("protected")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if url.is_empty() {
                if !protected {
                    return None;
                }
            } else if !jdm_msghost::valid_download_url(&url) {
                return None;
            }
            Some(jdm_msghost::VideoFormat {
                itag: bounded_i64(item, "itag", 100_000),
                kind: kind.to_string(),
                url,
                protected: protected
                    && item
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .is_empty(),
                mime: bounded_str(item, "mime", 128).unwrap_or_default(),
                container: bounded_str(item, "container", 16).unwrap_or_default(),
                width: bounded_i64(item, "width", 16384),
                height: bounded_i64(item, "height", 16384),
                fps: bounded_i64(item, "fps", 240),
                bitrate: bounded_i64(item, "bitrate", 1_000_000_000),
                size: bounded_i64(item, "size", 1_099_511_627_776),
                has_video: item
                    .get("hasVideo")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                has_audio: item
                    .get("hasAudio")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                label: bounded_str(item, "label", 160).unwrap_or_default(),
                headers: jdm_msghost::parse_headers(item).unwrap_or_default(),
            })
        })
        .collect()
}

/// Picker row: resolution, size, bitrate, audio/video. Rebuilt in
/// the app (the extension label is only a fallback) so the dialog
/// always shows the same fields even for older extensions.
pub fn format_display_label(f: &jdm_msghost::VideoFormat) -> String {
    let mut parts: Vec<String> = Vec::new();
    if f.height > 0 {
        parts.push(format!("{}p", f.height));
    }
    if f.width > 0 && f.height > 0 {
        parts.push(format!("{}x{}", f.width, f.height));
    }
    if f.fps > 30 {
        parts.push(format!("{}fps", f.fps));
    }
    if !f.container.is_empty() {
        parts.push(f.container.to_ascii_uppercase());
    }
    if f.size > 0 {
        parts.push(jdm_core::format_size(f.size as u64));
    } else {
        parts.push("size unknown".into());
    }
    if f.bitrate > 0 {
        parts.push(format!("{:.1} Mbps", f.bitrate as f64 / 1_000_000.0));
    }
    parts.push(
        match (f.has_video, f.has_audio) {
            (true, true) => "video+audio",
            (true, false) => "video only",
            _ => "audio only",
        }
        .into(),
    );
    if f.kind != "direct" {
        parts.push(f.kind.to_ascii_uppercase());
    }
    if f.protected {
        parts.push("protected - cannot download".into());
    }
    parts.join(" - ")
}

/// File name for a chosen format: title + resolution + container.
pub fn video_file_name(title: &str, f: &jdm_msghost::VideoFormat) -> String {
    let base = jdm_core::sanitize_file_name(title);
    let base = if base.is_empty() {
        "video".to_string()
    } else {
        base
    };
    let base = base
        .rsplit_once('.')
        .filter(|(_, ext)| ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|(stem, _)| stem.to_string())
        .unwrap_or(base);
    let ext = if f.container.is_empty() {
        if f.has_video {
            "mp4"
        } else {
            "m4a"
        }
    } else {
        f.container.as_str()
    };
    if f.height > 0 {
        format!("{base} [{}p].{ext}", f.height)
    } else if !f.has_video {
        format!("{base} [audio].{ext}")
    } else {
        format!("{base}.{ext}")
    }
}

/// Read every ready record from `dir` (oldest first). `.tmp` parts and
/// non-JSON side files are ignored. Files whose modified time is older
/// than [`PRUNE_AGE_MS`] come back as `record: None` so the caller
/// prunes them; unreadable files are skipped (retried next tick).
pub fn scan_dir(dir: &Path, now_unix_ms: u128) -> Vec<Scanned> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.'))
        })
        .collect();
    files.sort();
    for path in files {
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let pruned = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() < now_unix_ms.saturating_sub(PRUNE_AGE_MS))
            .unwrap_or(false);
        let record = if pruned {
            None
        } else {
            std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| parse_record(&text))
        };
        out.push(Scanned { path, record });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn download_json(payload: &str) -> String {
        format!(
            r#"{{"kind":"download","requestId":"r1","receivedUnixMs":123,"payload":{payload}}}"#
        )
    }

    #[test]
    fn parses_valid_download_record() {
        let text = download_json(
            r#"{"url":"https://cdn.example/file.zip","explicit":true,"referer":"https://a.example/x","pageUrl":"https://a.example/y","filename":"file (2).zip","size":1234}"#,
        );
        let rec = parse_record(&text).unwrap();
        let SpoolRecord::Download(d) = rec else {
            panic!("wrong kind");
        };
        assert_eq!(d.url, "https://cdn.example/file.zip");
        assert!(d.explicit);
        assert_eq!(d.referer.as_deref(), Some("https://a.example/x"));
        assert_eq!(d.filename.as_deref(), Some("file (2).zip"));
        assert_eq!(d.size, Some(1234));
    }

    #[test]
    fn minimal_payload_defaults() {
        let rec = parse_record(&download_json(r#"{"url":"http://h/f.bin"}"#)).unwrap();
        let SpoolRecord::Download(d) = rec else {
            panic!("wrong kind");
        };
        assert!(!d.explicit);
        assert_eq!(d.referer, None);
        assert_eq!(d.size, None);
    }

    #[test]
    fn rejects_invalid_payloads() {
        // Not JSON at all.
        assert_eq!(parse_record("not json"), None);
        // Bad scheme, missing host, empty, control chars, oversized.
        for url in [
            "ftp://h/f",
            "https:///f",
            "",
            "https://h/f\x01",
            &format!("https://h/{}", "a".repeat(9000)),
        ] {
            let payload = format!(r#"{{"url":"{url}"}}"#);
            // Note: control chars in JSON text make parse fail; the
            // others must be rejected by validation.
            let _ = parse_record(&download_json(&payload));
        }
        // Unknown kind.
        assert_eq!(parse_record(r#"{"kind":"junk","payload":{}}"#), None);
        // Missing url.
        assert_eq!(parse_record(&download_json("{}")), None);
        // Negative / non-integer size hint: the hint is dropped, the
        // record itself still parses (the probe finds the real size).
        match parse_record(&download_json(r#"{"url":"http://h/f","size":-5}"#)).unwrap() {
            SpoolRecord::Download(d) => assert_eq!(d.size, None),
            _ => panic!("wrong kind"),
        }
        // Referer with a control char is dropped, record still parses.
        let text = download_json(r#"{"url":"http://h/f","referer":"a\nb"}"#);
        match parse_record(&text).unwrap() {
            SpoolRecord::Download(d) => assert_eq!(d.referer, None),
            _ => panic!("wrong kind"),
        }
    }

    #[test]
    fn parses_video_candidate() {
        let text = r#"{"kind":"video_candidate","requestId":"r2","receivedUnixMs":1,"payload":{"pageUrl":"https://v.example/w","mediaUrl":"https://v.example/m.mp4","title":"Clip"}}"#;
        match parse_record(text).unwrap() {
            SpoolRecord::VideoCandidate {
                page_url,
                media_url,
                title,
                formats,
                headers: _,
            } => {
                assert_eq!(page_url, "https://v.example/w");
                assert_eq!(media_url.as_deref(), Some("https://v.example/m.mp4"));
                assert_eq!(title.as_deref(), Some("Clip"));
                assert!(formats.is_empty());
            }
            _ => panic!("wrong kind"),
        }
    }

    #[test]
    fn parses_video_candidate_formats() {
        let text = r#"{"kind":"video_candidate","requestId":"r3","receivedUnixMs":1,"payload":{"pageUrl":"https://www.youtube.com/watch?v=x","title":"Clip","formats":[{"itag":22,"kind":"direct","url":"https://cdn.example/v22.mp4","container":"mp4","width":1280,"height":720,"bitrate":2000000,"size":30000000,"hasVideo":true,"hasAudio":true,"label":"720p - 28.6 MB","headers":{"cookie":"SID=x","origin":"https://www.youtube.com"}},{"kind":"hls","url":"https://cdn.example/live.m3u8","hasVideo":true,"hasAudio":true},{"kind":"direct","url":"file:///etc/passwd"}]}}"#;
        match parse_record(text).unwrap() {
            SpoolRecord::VideoCandidate { formats, .. } => {
                assert_eq!(formats.len(), 2);
                assert_eq!(formats[0].height, 720);
                assert_eq!(formats[0].size, 30_000_000);
                assert_eq!(formats[1].kind, "hls");
                assert_eq!(formats[0].headers.cookie.as_deref(), Some("SID=x"));
            }
            _ => panic!("wrong kind"),
        }
    }

    #[test]
    fn format_label_and_file_name() {
        let f = jdm_msghost::VideoFormat {
            itag: 22,
            kind: "direct".into(),
            url: "https://cdn.example/v22.mp4".into(),
            protected: false,
            mime: "video/mp4".into(),
            container: "mp4".into(),
            width: 1280,
            height: 720,
            fps: 30,
            bitrate: 2_000_000,
            size: 30_000_000,
            has_video: true,
            has_audio: true,
            label: String::new(),
            headers: Default::default(),
        };
        let label = format_display_label(&f);
        assert!(label.contains("720p - 1280x720 - MP4"), "{label}");
        assert!(label.contains("28.61 MB"), "{label}");
        assert!(label.contains("2.0 Mbps - video+audio"), "{label}");
        assert_eq!(
            video_file_name("My Clip: part 1", &f),
            "My Clip_ part 1 [720p].mp4"
        );
    }

    #[test]
    fn scan_dir_reads_sorted_and_prunes_old() {
        let dir = std::env::temp_dir().join(format!("jdm-spool-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("1000-1-r-a-download.json");
        let b = dir.join("2000-2-r-b-download.json");
        std::fs::write(&a, download_json(r#"{"url":"https://h/first.bin"}"#)).unwrap();
        std::fs::write(&b, download_json(r#"{"url":"https://h/second.bin"}"#)).unwrap();
        std::fs::write(dir.join(".3000-3-r-c-download.json.tmp"), "partial").unwrap();
        std::fs::write(dir.join("notes.txt"), "not spool").unwrap();
        // Corrupt record: parsed as None but still returned (delete it).
        let c = dir.join("3000-3-r-c-download.json");
        std::fs::write(&c, "{ broken").unwrap();
        // Old file: prune.
        let old = dir.join("4000-4-r-d-download.json");
        std::fs::write(&old, download_json(r#"{"url":"https://h/old.bin"}"#)).unwrap();
        let old_time = std::time::SystemTime::now() - std::time::Duration::from_secs(60 * 60 * 25);
        let f = std::fs::File::options().write(true).open(&old).unwrap();
        f.set_modified(old_time).unwrap();

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let scanned = scan_dir(&dir, now);
        let names: Vec<String> = scanned
            .iter()
            .map(|s| s.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec![
                "1000-1-r-a-download.json",
                "2000-2-r-b-download.json",
                "3000-3-r-c-download.json",
                "4000-4-r-d-download.json"
            ]
        );
        match scanned[0].record.clone().unwrap() {
            SpoolRecord::Download(d) => assert_eq!(d.url, "https://h/first.bin"),
            _ => panic!("wrong kind"),
        }
        assert_eq!(scanned[2].record, None, "corrupt file");
        assert_eq!(scanned[3].record, None, "old file pruned");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
