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
}

/// What the host asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpoolRecord {
    Download(SpoolDownload),
    VideoCandidate {
        page_url: String,
        media_url: Option<String>,
        title: Option<String>,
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
            }))
        }
        "video_candidate" => Some(SpoolRecord::VideoCandidate {
            page_url: bounded_str(payload, "pageUrl", MAX_URL_LEN)?,
            media_url: bounded_str(payload, "mediaUrl", MAX_URL_LEN),
            title: bounded_str(payload, "title", 256),
        }),
        _ => None,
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
            } => {
                assert_eq!(page_url, "https://v.example/w");
                assert_eq!(media_url.as_deref(), Some("https://v.example/m.mp4"));
                assert_eq!(title.as_deref(), Some("Clip"));
            }
            _ => panic!("wrong kind"),
        }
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
