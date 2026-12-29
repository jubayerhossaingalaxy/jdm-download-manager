//! HLS (RFC 8216 m3u8) and DASH (ISO 23009 MPD) support, clean-room.
//!
//! Parsers are own, dependency-free, and deliberately scoped:
//! - HLS: master playlists (variants + audio renditions noted), media
//!   playlists (segments, EXT-X-MAP init, EXT-X-BYTERANGE, EXT-X-KEY
//!   noted). Encrypted playlists (AES-128/SAMPLE-AES) are reported as
//!   an error at download time, never written out as garbage.
//! - DASH: SegmentTemplate (with SegmentTimeline or duration math),
//!   SegmentList, BaseURL, `$Number$`/`$Time$`/`$RepresentationID$`/
//!   `$Bandwidth$` substitution. Live/dynamic MPDs without a known
//!   duration are an honest error.
//!
//! Downloads fetch init segment (when present) then media segments
//! sequentially into one file — the right shape for fMP4/TS VOD.
//! Separate audio+video rendition merging (muxing) is out of scope:
//! the chosen variant is downloaded as-is, and a master playlist's
//! separate audio rendition is noted in the parse result, not merged.
//! Live HLS playlists are downloaded as currently listed (no polling).

use crate::{
    parse_url, request_follow, resolve_url, Ctx, DownloadOptions, DownloadOutcome, EngineError,
    Result, SpeedMeter,
};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::Ordering;

#[derive(Debug, Clone, PartialEq)]
pub struct HlsVariant {
    pub uri: String,
    pub bandwidth: Option<u64>,
    pub resolution: Option<String>,
    pub codecs: Option<String>,
    pub audio_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsSegment {
    pub uri: String,
    pub duration: f64,
    /// (offset, length) when EXT-X-BYTERANGE applies.
    pub byte_range: Option<(u64, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsKey {
    pub method: String,
    pub uri: Option<String>,
    pub iv: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsPlaylist {
    pub is_master: bool,
    pub variants: Vec<HlsVariant>,
    /// Separate audio rendition URIs from EXT-X-MEDIA (noted, not muxed).
    pub audio_renditions: Vec<String>,
    pub segments: Vec<HlsSegment>,
    pub init_uri: Option<String>,
    pub init_byte_range: Option<(u64, u64)>,
    pub key: Option<HlsKey>,
    pub target_duration: Option<f64>,
    pub media_sequence: u64,
    pub endlist: bool,
}

/// Parse an attribute list `KEY=value,KEY="quoted,value",…`.
fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(c) if *c == ',' || c.is_whitespace()) {
            chars.next();
        }
        let mut key = String::new();
        while matches!(chars.peek(), Some(c) if *c != '=') {
            key.push(chars.next().unwrap());
        }
        if chars.next() != Some('=') {
            break;
        }
        let mut val = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                val.push(c);
            }
        } else {
            while matches!(chars.peek(), Some(c) if *c != ',') {
                val.push(chars.next().unwrap());
            }
        }
        if !key.trim().is_empty() {
            out.push((key.trim().to_ascii_uppercase(), val.trim().to_string()));
        }
        if chars.peek().is_none() {
            break;
        }
    }
    out
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// `length[@offset]` byte-range; offset defaults to `prev_end`.
fn parse_byte_range(s: &str, prev_end: u64) -> Option<(u64, u64)> {
    let (len, offset) = match s.trim().split_once('@') {
        Some((l, o)) => (l.parse::<u64>().ok()?, o.parse::<u64>().ok()?),
        None => (s.trim().parse::<u64>().ok()?, prev_end),
    };
    Some((offset, len))
}

/// Parse an m3u8 playlist; segment/variant URIs are resolved against
/// `base_url` (the playlist's own URL).
pub fn parse_hls(text: &str, base_url: &str) -> Result<HlsPlaylist> {
    let base = parse_url(base_url)?;
    let mut pl = HlsPlaylist {
        is_master: false,
        variants: Vec::new(),
        audio_renditions: Vec::new(),
        segments: Vec::new(),
        init_uri: None,
        init_byte_range: None,
        key: None,
        target_duration: None,
        media_sequence: 0,
        endlist: false,
    };
    let mut pending_variant: Option<Vec<(String, String)>> = None;
    let mut pending_duration = 0.0f64;
    let mut pending_range: Option<(u64, u64)> = None;
    let mut prev_range_end = 0u64;
    let mut saw_header = false;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "#EXTM3U" {
            saw_header = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            pl.is_master = true;
            pending_variant = Some(parse_attrs(rest));
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = parse_attrs(rest);
            if attr(&attrs, "TYPE") == Some("AUDIO") {
                if let Some(uri) = attr(&attrs, "URI") {
                    pl.audio_renditions.push(resolve_url(&base, uri));
                }
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            pl.target_duration = rest.trim().parse().ok();
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            pl.media_sequence = rest.trim().parse().unwrap_or(0);
        } else if line == "#EXT-X-ENDLIST" {
            pl.endlist = true;
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attrs(rest);
            if let Some(uri) = attr(&attrs, "URI") {
                pl.init_uri = Some(resolve_url(&base, uri));
            }
            if let Some(range) = attr(&attrs, "BYTERANGE") {
                pl.init_byte_range = parse_byte_range(range, 0);
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = parse_attrs(rest);
            let method = attr(&attrs, "METHOD").unwrap_or("NONE").to_string();
            if method != "NONE" {
                pl.key = Some(HlsKey {
                    method,
                    uri: attr(&attrs, "URI").map(|u| resolve_url(&base, u)),
                    iv: attr(&attrs, "IV").map(|s| s.to_string()),
                });
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            pending_range = parse_byte_range(rest, prev_range_end);
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            pending_duration = rest
                .split(',')
                .next()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0.0);
        } else if line.starts_with('#') {
            continue; // other tags noted by omission, not fatal
        } else {
            let uri = resolve_url(&base, line);
            if let Some(attrs) = pending_variant.take() {
                pl.variants.push(HlsVariant {
                    uri,
                    bandwidth: attr(&attrs, "BANDWIDTH").and_then(|v| v.parse().ok()),
                    resolution: attr(&attrs, "RESOLUTION").map(|s| s.to_string()),
                    codecs: attr(&attrs, "CODECS").map(|s| s.to_string()),
                    audio_group: attr(&attrs, "AUDIO").map(|s| s.to_string()),
                });
            } else {
                if let Some((offset, len)) = pending_range {
                    prev_range_end = offset + len;
                }
                pl.segments.push(HlsSegment {
                    uri,
                    duration: pending_duration,
                    byte_range: pending_range.take(),
                });
                pending_duration = 0.0;
            }
        }
    }
    if !saw_header {
        return Err(EngineError::Protocol(
            "not an m3u8 playlist (missing #EXTM3U)".into(),
        ));
    }
    if pl.is_master && pl.variants.is_empty() {
        return Err(EngineError::Protocol(
            "master playlist without variants".into(),
        ));
    }
    Ok(pl)
}

// ---------------------------------------------------------------- DASH

#[derive(Debug, Clone, PartialEq)]
pub struct DashManifest {
    pub init_uri: Option<String>,
    pub segments: Vec<String>,
    pub duration_secs: Option<f64>,
    pub bandwidth: Option<u64>,
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Attributes of one XML tag's inner text (`name="value" …`).
fn xml_attrs(tag_inner: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = tag_inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && bytes[i] != b'=' && !(bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            // skip to next whitespace-separated token
            while i < bytes.len() && !(bytes[i] as char).is_whitespace() {
                i += 1;
            }
            continue;
        }
        let name = &tag_inner[name_start..i];
        i += 1; // '='
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let value = xml_unescape(&tag_inner[val_start..i]);
        i += 1;
        if !name.is_empty() {
            out.push((name.to_string(), value));
        }
    }
    out
}

fn xattr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// ISO-8601 duration `PT1H2M3.5S` / `P1DT2H` → seconds.
fn parse_iso8601_duration(s: &str) -> Option<f64> {
    let s = s.trim().strip_prefix('P')?;
    let (date, time) = match s.split_once('T') {
        Some((d, t)) => (d, t),
        None => (s, ""),
    };
    let mut total = 0.0;
    let mut num = String::new();
    for c in date.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else {
            let v: f64 = num.parse().ok()?;
            total += match c {
                'D' => v * 86400.0,
                'W' => v * 604800.0,
                _ => return None,
            };
            num.clear();
        }
    }
    for c in time.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else {
            let v: f64 = num.parse().ok()?;
            total += match c {
                'H' => v * 3600.0,
                'M' => v * 60.0,
                'S' => v,
                _ => return None,
            };
            num.clear();
        }
    }
    Some(total)
}

/// Substitute `$Number$`, `$Number%04d$`, `$Time$`, `$RepresentationID$`,
/// `$Bandwidth$`, `$$` in a SegmentTemplate URL.
fn substitute_template(
    template: &str,
    number: u64,
    time: u64,
    representation_id: &str,
    bandwidth: u64,
) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(stripped) = after.strip_prefix('$') {
            out.push('$');
            rest = stripped;
            continue;
        }
        let Some(end) = after.find('$') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &after[..end];
        let (name, format) = match token.split_once('%') {
            Some((n, f)) => (n, Some(f)),
            None => (token, None),
        };
        let value = match name {
            "Number" => Some(number),
            "Time" => Some(time),
            "Bandwidth" => Some(bandwidth),
            _ => None,
        };
        match (name, value) {
            ("RepresentationID", _) => out.push_str(representation_id),
            (_, Some(v)) => {
                if let Some(fmt) = format {
                    // Only %0Nd zero-padding is used in practice.
                    let width: usize = fmt
                        .trim_start_matches('0')
                        .trim_end_matches('d')
                        .parse()
                        .unwrap_or(0);
                    out.push_str(&format!("{v:0width$}"));
                } else {
                    out.push_str(&v.to_string());
                }
            }
            _ => {
                out.push('$');
                out.push_str(token);
                out.push('$');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

struct TemplateInfo {
    media: Option<String>,
    initialization: Option<String>,
    timescale: f64,
    duration: Option<f64>,
    start_number: u64,
    timeline: Vec<(Option<u64>, u64, i64)>, // (t, d, r)
}

/// Parse an MPD. Chooses the highest-bandwidth Representation (at or
/// below `max_bandwidth_bps` when given) of the first AdaptationSet
/// that yields segments; SegmentTemplate may live on AdaptationSet or
/// Representation level, SegmentList likewise.
pub fn parse_dash(xml: &str, base_url: &str) -> Result<DashManifest> {
    parse_dash_capped(xml, base_url, None)
}

pub(crate) fn parse_dash_capped(
    xml: &str,
    base_url: &str,
    max_bandwidth_bps: Option<u64>,
) -> Result<DashManifest> {
    let base = parse_url(base_url)?;
    if !xml.contains("<MPD") {
        return Err(EngineError::Protocol("not an MPD manifest".into()));
    }
    // Tokenize tags crudely but robustly for well-formed MPDs.
    #[derive(Debug)]
    struct Tag {
        name: String,
        attrs: Vec<(String, String)>,
        closing: bool,
        self_closing: bool,
        text_after: String,
    }
    let mut tags: Vec<Tag> = Vec::new();
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        let after_lt = &rest[lt + 1..];
        let Some(gt) = after_lt.find('>') else { break };
        let inner = &after_lt[..gt];
        let tail = &after_lt[gt + 1..];
        let text_after = tail.split('<').next().unwrap_or("").trim().to_string();
        rest = tail;
        if inner.starts_with('?') || inner.starts_with('!') {
            continue;
        }
        let closing = inner.starts_with('/');
        let inner = inner.trim_start_matches('/').trim();
        let self_closing = inner.ends_with('/');
        let inner = inner.trim_end_matches('/').trim();
        let (name, attr_text) = match inner.split_once(char::is_whitespace) {
            Some((n, a)) => (n.to_string(), a),
            None => (inner.to_string(), ""),
        };
        tags.push(Tag {
            name,
            attrs: xml_attrs(attr_text),
            closing,
            self_closing,
            text_after,
        });
    }

    let mut mpd_duration: Option<f64> = None;
    // BaseURL scopes: (enclosing element, resolved base). A BaseURL
    // applies to its parent element's subtree, so it stays in effect
    // until that parent closes — not until </BaseURL>.
    let mut base_scopes: Vec<(String, String)> = Vec::new();
    let mut element_stack: Vec<String> = Vec::new();
    let effective_base = |scopes: &[(String, String)]| -> String {
        scopes
            .last()
            .map(|(_, u)| u.clone())
            .unwrap_or_else(|| base_url.to_string())
    };
    let mut period_duration: Option<f64> = None;
    // Candidate results per representation, in document order.
    struct Candidate {
        bandwidth: u64,
        manifest: DashManifest,
    }
    let mut candidates: Vec<Candidate> = Vec::new();

    let mut i = 0;
    let mut current_template: Option<TemplateInfo> = None;
    let mut adaptation_template: Option<TemplateInfo> = None;
    let mut in_adaptation = false;
    while i < tags.len() {
        let tag = &tags[i];
        match (tag.name.as_str(), tag.closing) {
            ("MPD", false) => {
                mpd_duration =
                    xattr(&tag.attrs, "mediaPresentationDuration").and_then(parse_iso8601_duration);
            }
            ("Period", false) => {
                period_duration = xattr(&tag.attrs, "duration").and_then(parse_iso8601_duration);
            }
            ("BaseURL", false) => {
                if !tag.text_after.is_empty() {
                    let parent = effective_base(&base_scopes);
                    let parent_parsed = parse_url(&parent).unwrap_or_else(|_| base.clone());
                    let enclosing = element_stack
                        .last()
                        .cloned()
                        .unwrap_or_else(|| "MPD".to_string());
                    base_scopes.push((enclosing, resolve_url(&parent_parsed, &tag.text_after)));
                }
            }
            ("AdaptationSet", false) => {
                in_adaptation = true;
                adaptation_template = None;
            }
            ("AdaptationSet", true) => {
                in_adaptation = false;
                adaptation_template = None;
                // First adaptation set with usable candidates wins
                // (video before audio in typical MPDs).
                if !candidates.is_empty() {
                    break;
                }
            }
            ("SegmentTemplate", false) => {
                let mut tpl = TemplateInfo {
                    media: xattr(&tag.attrs, "media").map(|s| s.to_string()),
                    initialization: xattr(&tag.attrs, "initialization").map(|s| s.to_string()),
                    timescale: xattr(&tag.attrs, "timescale")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1.0),
                    duration: xattr(&tag.attrs, "duration").and_then(|v| v.parse().ok()),
                    start_number: xattr(&tag.attrs, "startNumber")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1),
                    timeline: Vec::new(),
                };
                if !tag.self_closing {
                    // Collect SegmentTimeline S entries until close.
                    let mut j = i + 1;
                    let mut depth = 1;
                    while j < tags.len() && depth > 0 {
                        let t = &tags[j];
                        if t.name == "SegmentTemplate" && t.closing {
                            depth -= 1;
                        } else if t.name == "S" && !t.closing {
                            tpl.timeline.push((
                                xattr(&t.attrs, "t").and_then(|v| v.parse().ok()),
                                xattr(&t.attrs, "d")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0),
                                xattr(&t.attrs, "r")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0),
                            ));
                        }
                        j += 1;
                    }
                    i = j - 1;
                }
                if in_adaptation {
                    adaptation_template = Some(tpl);
                } else {
                    current_template = Some(tpl);
                }
            }
            ("Representation", false) => {
                let bandwidth: u64 = xattr(&tag.attrs, "bandwidth")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let rep_id = xattr(&tag.attrs, "id").unwrap_or("").to_string();
                // Scan this representation's children for its own
                // SegmentTemplate / SegmentList / BaseURL.
                let mut rep_template: Option<TemplateInfo> = None;
                let mut seg_list_init: Option<String> = None;
                let mut seg_list: Vec<String> = Vec::new();
                let mut rep_base: Option<String> = None;
                if !tag.self_closing {
                    let mut j = i + 1;
                    while j < tags.len() {
                        let t = &tags[j];
                        if t.name == "Representation" && t.closing {
                            break;
                        }
                        match t.name.as_str() {
                            "BaseURL" if !t.closing && !t.text_after.is_empty() => {
                                rep_base = Some(t.text_after.clone());
                            }
                            "SegmentTemplate" if !t.closing => {
                                let mut tpl = TemplateInfo {
                                    media: xattr(&t.attrs, "media").map(|s| s.to_string()),
                                    initialization: xattr(&t.attrs, "initialization")
                                        .map(|s| s.to_string()),
                                    timescale: xattr(&t.attrs, "timescale")
                                        .and_then(|v| v.parse().ok())
                                        .unwrap_or(1.0),
                                    duration: xattr(&t.attrs, "duration")
                                        .and_then(|v| v.parse().ok()),
                                    start_number: xattr(&t.attrs, "startNumber")
                                        .and_then(|v| v.parse().ok())
                                        .unwrap_or(1),
                                    timeline: Vec::new(),
                                };
                                if !t.self_closing {
                                    let mut k = j + 1;
                                    while k < tags.len()
                                        && !(tags[k].name == "SegmentTemplate" && tags[k].closing)
                                    {
                                        if tags[k].name == "S" && !tags[k].closing {
                                            tpl.timeline.push((
                                                xattr(&tags[k].attrs, "t")
                                                    .and_then(|v| v.parse().ok()),
                                                xattr(&tags[k].attrs, "d")
                                                    .and_then(|v| v.parse().ok())
                                                    .unwrap_or(0),
                                                xattr(&tags[k].attrs, "r")
                                                    .and_then(|v| v.parse().ok())
                                                    .unwrap_or(0),
                                            ));
                                        }
                                        k += 1;
                                    }
                                    j = k;
                                }
                                rep_template = Some(tpl);
                            }
                            "Initialization" if !t.closing => {
                                if let Some(u) = xattr(&t.attrs, "sourceURL") {
                                    seg_list_init = Some(u.to_string());
                                }
                            }
                            "SegmentURL" if !t.closing => {
                                if let Some(u) = xattr(&t.attrs, "media") {
                                    seg_list.push(u.to_string());
                                }
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j;
                }
                let effective_base_str = match &rep_base {
                    Some(b) => {
                        let parent = effective_base(&base_scopes);
                        let parent_parsed = parse_url(&parent).unwrap_or_else(|_| base.clone());
                        resolve_url(&parent_parsed, b)
                    }
                    None => effective_base(&base_scopes),
                };
                let effective_base =
                    parse_url(&effective_base_str).unwrap_or_else(|_| base.clone());
                let duration_secs = period_duration.or(mpd_duration);
                let template = rep_template.as_ref().or(adaptation_template.as_ref());
                if !seg_list.is_empty() {
                    candidates.push(Candidate {
                        bandwidth,
                        manifest: DashManifest {
                            init_uri: seg_list_init
                                .as_deref()
                                .map(|u| resolve_url(&effective_base, u)),
                            segments: seg_list
                                .iter()
                                .map(|u| resolve_url(&effective_base, u))
                                .collect(),
                            duration_secs,
                            bandwidth: Some(bandwidth),
                        },
                    });
                } else if let Some(tpl) = template {
                    if let Some(media) = &tpl.media {
                        let mut segments = Vec::new();
                        if !tpl.timeline.is_empty() {
                            let mut number = tpl.start_number;
                            let mut time: u64 = 0;
                            for (t, d, r) in &tpl.timeline {
                                if let Some(t) = t {
                                    time = *t;
                                }
                                if *d == 0 {
                                    continue;
                                }
                                // r=-1 (repeat to period end) needs the
                                // total duration; without it we stop at
                                // the known entries (honest limit).
                                let repeats = if *r >= 0 {
                                    (*r as u64) + 1
                                } else if let Some(total) = duration_secs {
                                    let end = (total * tpl.timescale) as u64;
                                    end.saturating_sub(time).div_ceil(*d)
                                } else {
                                    1
                                };
                                for _ in 0..repeats {
                                    segments.push(resolve_url(
                                        &effective_base,
                                        &substitute_template(
                                            media, number, time, &rep_id, bandwidth,
                                        ),
                                    ));
                                    number += 1;
                                    time += d;
                                }
                            }
                        } else if let (Some(seg_dur), Some(total)) = (tpl.duration, duration_secs) {
                            let seg_secs = seg_dur / tpl.timescale;
                            if seg_secs > 0.0 {
                                let count = (total / seg_secs).ceil() as u64;
                                for n in 0..count {
                                    let number = tpl.start_number + n;
                                    let time = (n as f64 * seg_dur) as u64;
                                    segments.push(resolve_url(
                                        &effective_base,
                                        &substitute_template(
                                            media, number, time, &rep_id, bandwidth,
                                        ),
                                    ));
                                }
                            }
                        }
                        if !segments.is_empty() {
                            candidates.push(Candidate {
                                bandwidth,
                                manifest: DashManifest {
                                    init_uri: tpl.initialization.as_deref().map(|u| {
                                        resolve_url(
                                            &effective_base,
                                            &substitute_template(
                                                u,
                                                tpl.start_number,
                                                0,
                                                &rep_id,
                                                bandwidth,
                                            ),
                                        )
                                    }),
                                    segments,
                                    duration_secs,
                                    bandwidth: Some(bandwidth),
                                },
                            });
                        }
                    }
                }
            }
            _ => {}
        }
        // Track element nesting for BaseURL scoping. (Representation
        // children were consumed by the scan above; their closing tag
        // is the current tag, handled by the pop below.)
        if tag.closing {
            if element_stack
                .last()
                .map(|n| n == &tag.name)
                .unwrap_or(false)
            {
                element_stack.pop();
            }
            base_scopes.retain(|(enclosing, _)| enclosing != &tag.name);
        } else if !tag.self_closing {
            element_stack.push(tag.name.clone());
        }
        i += 1;
    }
    let _ = current_template;
    if candidates.is_empty() {
        return Err(EngineError::Protocol(
            "no downloadable segments in MPD (live/dynamic or unsupported layout)".into(),
        ));
    }
    // Best bandwidth at or below the cap, else the lowest above it.
    let chosen = match max_bandwidth_bps {
        Some(cap) => candidates
            .iter()
            .filter(|c| c.bandwidth <= cap)
            .max_by_key(|c| c.bandwidth)
            .or_else(|| candidates.iter().min_by_key(|c| c.bandwidth)),
        None => candidates.iter().max_by_key(|c| c.bandwidth),
    }
    .expect("candidates non-empty");
    Ok(chosen.manifest.clone())
}

// ------------------------------------------------------------ download

fn fetch_text(ctx: &Ctx, url: &str) -> Result<(String, String)> {
    let (mut resp, final_url) = request_follow(ctx, "GET", url, None)?;
    if resp.head.status >= 400 {
        return Err(EngineError::Http {
            status: resp.head.status,
            message: "manifest fetch failed".into(),
        });
    }
    let mut text = String::new();
    resp.body.read_to_string(&mut text)?;
    Ok((text, final_url))
}

/// Download one segment (with byte-range when given) appending at the
/// file's current end; retries transient failures up to 3 attempts,
/// truncating any partial bytes from a failed attempt.
struct SegmentSink {
    file: File,
    downloaded: u64,
    meter: SpeedMeter,
    http2_used: bool,
}

fn download_segment(
    ctx: &Ctx,
    url: &str,
    byte_range: Option<(u64, u64)>,
    sink: &mut SegmentSink,
    on_progress: &mut dyn FnMut(u64, Option<u64>, f64),
) -> Result<()> {
    let start_pos = sink.file.stream_position()?;
    let range = byte_range.map(|(offset, len)| (offset, offset + len - 1));
    let mut last_err: Option<EngineError> = None;
    for attempt in 0..3 {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(EngineError::Cancelled);
        }
        if attempt > 0 {
            sink.file.set_len(start_pos)?;
            sink.file.seek(SeekFrom::Start(start_pos))?;
        }
        match request_follow(ctx, "GET", url, range) {
            Ok((mut resp, _)) => {
                if resp.http2 {
                    sink.http2_used = true;
                }
                if resp.head.status >= 400 {
                    last_err = Some(EngineError::Http {
                        status: resp.head.status,
                        message: format!("segment fetch failed: {url}"),
                    });
                    continue;
                }
                if range.is_some() && resp.head.status != 206 {
                    return Err(EngineError::Protocol(format!(
                        "server ignored byte-range for segment {url}"
                    )));
                }
                let mut buf = vec![0u8; 64 * 1024];
                let mut segment_bytes = 0u64;
                let mut read_err: Option<EngineError> = None;
                loop {
                    if ctx.cancel.load(Ordering::Relaxed) {
                        return Err(EngineError::Cancelled);
                    }
                    match resp.body.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            ctx.throttle(n as u64)?;
                            sink.file.write_all(&buf[..n])?;
                            segment_bytes += n as u64;
                            sink.downloaded += n as u64;
                            on_progress(sink.downloaded, None, sink.meter.sample(sink.downloaded));
                        }
                        Err(e) => {
                            read_err = Some(EngineError::Io(e));
                            break;
                        }
                    }
                }
                match read_err {
                    None => {
                        if let Some((_, len)) = byte_range {
                            if segment_bytes != len {
                                last_err = Some(EngineError::Protocol(format!(
                                    "segment byte-range short: {segment_bytes}/{len}"
                                )));
                                sink.downloaded -= segment_bytes;
                                continue;
                            }
                        }
                        return Ok(());
                    }
                    Some(e) => {
                        sink.downloaded -= segment_bytes;
                        last_err = Some(e);
                    }
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| EngineError::Protocol("segment failed".into())))
}

fn prepare_dest(dest: &Path) -> Result<File> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(File::create(dest)?)
}

/// Download an HLS stream (master or media playlist URL) to `dest`.
/// Picks the highest-bandwidth variant at or below
/// `opts.max_bandwidth_bps`. Progress total is unknown (`None`).
pub fn download_hls<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64),
{
    let mut ctx = Ctx::from_options(opts, None);
    ctx.bind_credentials(&parse_url(url)?);
    let (text, final_url) = fetch_text(&ctx, url)?;
    let mut playlist = parse_hls(&text, &final_url)?;
    if playlist.is_master {
        let variant = pick_variant(&playlist.variants, ctx.max_bandwidth_bps)
            .ok_or_else(|| EngineError::Protocol("no HLS variant".into()))?
            .clone();
        let (text, final_url) = fetch_text(&ctx, &variant.uri)?;
        playlist = parse_hls(&text, &final_url)?;
    }
    if let Some(key) = &playlist.key {
        return Err(EngineError::Protocol(format!(
            "encrypted HLS ({}) is not supported",
            key.method
        )));
    }
    if playlist.segments.is_empty() && playlist.init_uri.is_none() {
        return Err(EngineError::Protocol("HLS playlist has no segments".into()));
    }
    let mut sink = SegmentSink {
        file: prepare_dest(dest)?,
        downloaded: 0,
        meter: SpeedMeter::new(),
        http2_used: false,
    };
    let segments_used = playlist.segments.len();
    if let Some(init) = &playlist.init_uri {
        download_segment(
            &ctx,
            init,
            playlist.init_byte_range,
            &mut sink,
            &mut on_progress,
        )?;
    }
    for segment in &playlist.segments {
        download_segment(
            &ctx,
            &segment.uri,
            segment.byte_range,
            &mut sink,
            &mut on_progress,
        )?;
    }
    sink.file.flush()?;
    on_progress(sink.downloaded, Some(sink.downloaded), sink.meter.current());
    Ok(DownloadOutcome {
        total: Some(sink.downloaded),
        downloaded: sink.downloaded,
        segments_used,
        resumable: false,
        http2: sink.http2_used,
    })
}

fn pick_variant(variants: &[HlsVariant], max_bandwidth_bps: Option<u64>) -> Option<&HlsVariant> {
    match max_bandwidth_bps {
        Some(cap) => variants
            .iter()
            .filter(|v| v.bandwidth.unwrap_or(0) <= cap)
            .max_by_key(|v| v.bandwidth.unwrap_or(0))
            .or_else(|| variants.iter().min_by_key(|v| v.bandwidth.unwrap_or(0))),
        None => variants.iter().max_by_key(|v| v.bandwidth.unwrap_or(0)),
    }
}

/// Download a DASH stream (MPD URL) to `dest`: init segment then media
/// segments of the chosen Representation, sequentially.
pub fn download_dash<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64),
{
    let mut ctx = Ctx::from_options(opts, None);
    ctx.bind_credentials(&parse_url(url)?);
    let (text, final_url) = fetch_text(&ctx, url)?;
    let manifest = parse_dash_capped(&text, &final_url, ctx.max_bandwidth_bps)?;
    let mut sink = SegmentSink {
        file: prepare_dest(dest)?,
        downloaded: 0,
        meter: SpeedMeter::new(),
        http2_used: false,
    };
    let segments_used = manifest.segments.len();
    if let Some(init) = &manifest.init_uri {
        download_segment(&ctx, init, None, &mut sink, &mut on_progress)?;
    }
    for segment in &manifest.segments {
        download_segment(&ctx, segment, None, &mut sink, &mut on_progress)?;
    }
    sink.file.flush()?;
    on_progress(sink.downloaded, Some(sink.downloaded), sink.meter.current());
    Ok(DownloadOutcome {
        total: Some(sink.downloaded),
        downloaded: sink.downloaded,
        segments_used,
        resumable: false,
        http2: sink.http2_used,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hls_master_and_media_parse() {
        let master = "#EXTM3U\n#EXT-X-VERSION:6\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"en\",URI=\"audio/en.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS=\"avc1.4d401f,mp4a.40.2\",AUDIO=\"aud\"\n\
            low/index.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720\n\
            hi/index.m3u8\n";
        let pl = parse_hls(master, "http://cdn.example.com/v/master.m3u8").unwrap();
        assert!(pl.is_master);
        assert_eq!(pl.variants.len(), 2);
        assert_eq!(pl.variants[0].bandwidth, Some(800000));
        assert_eq!(
            pl.variants[0].codecs.as_deref(),
            Some("avc1.4d401f,mp4a.40.2")
        );
        assert_eq!(pl.variants[1].uri, "http://cdn.example.com/v/hi/index.m3u8");
        assert_eq!(
            pl.audio_renditions,
            vec!["http://cdn.example.com/v/audio/en.m3u8"]
        );
        assert_eq!(
            pick_variant(&pl.variants, None).unwrap().bandwidth,
            Some(2500000)
        );
        assert_eq!(
            pick_variant(&pl.variants, Some(1_000_000))
                .unwrap()
                .bandwidth,
            Some(800000)
        );

        let media = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:42\n\
            #EXT-X-MAP:URI=\"init.mp4\"\n\
            #EXTINF:6.0,\nseg1.m4s\n#EXTINF:5.5,\n../shared/seg2.m4s\n#EXT-X-ENDLIST\n";
        let pl = parse_hls(media, "http://h/v/hi/index.m3u8").unwrap();
        assert!(!pl.is_master && pl.endlist);
        assert_eq!(pl.media_sequence, 42);
        assert_eq!(pl.init_uri.as_deref(), Some("http://h/v/hi/init.mp4"));
        assert_eq!(pl.segments.len(), 2);
        assert_eq!(pl.segments[1].uri, "http://h/v/shared/seg2.m4s");
        assert_eq!(pl.segments[0].duration, 6.0);

        // Byte-range segments + key noted.
        let ranged = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\",IV=0x1234\n\
            #EXT-X-BYTERANGE:1000@0\n#EXTINF:4,\nfile.ts\n\
            #EXT-X-BYTERANGE:500\n#EXTINF:4,\nfile.ts\n#EXT-X-ENDLIST\n";
        let pl = parse_hls(ranged, "http://h/pl.m3u8").unwrap();
        assert_eq!(pl.segments[0].byte_range, Some((0, 1000)));
        assert_eq!(pl.segments[1].byte_range, Some((1000, 500)));
        let key = pl.key.unwrap();
        assert_eq!(key.method, "AES-128");
        assert_eq!(key.uri.as_deref(), Some("http://h/key.bin"));

        assert!(parse_hls("not a playlist", "http://h/x.m3u8").is_err());
    }

    #[test]
    fn dash_template_timeline_and_list_parse() {
        let mpd = r#"<?xml version="1.0"?>
<MPD mediaPresentationDuration="PT0H1M0S" type="static">
 <Period>
  <AdaptationSet mimeType="video/mp4">
   <SegmentTemplate timescale="1000" duration="4000" startNumber="1"
     initialization="init-$RepresentationID$.mp4" media="seg-$Number%04d$.m4s"/>
   <Representation id="v1" bandwidth="800000"/>
   <Representation id="v2" bandwidth="2000000"/>
  </AdaptationSet>
  <AdaptationSet mimeType="audio/mp4">
   <SegmentTemplate timescale="1000" duration="4000" media="a-$Number$.m4s"/>
   <Representation id="a1" bandwidth="128000"/>
  </AdaptationSet>
 </Period>
</MPD>"#;
        let m = parse_dash(mpd, "http://cdn.example.com/d/manifest.mpd").unwrap();
        assert_eq!(m.bandwidth, Some(2000000));
        assert_eq!(
            m.init_uri.as_deref(),
            Some("http://cdn.example.com/d/init-v2.mp4")
        );
        assert_eq!(m.segments.len(), 15); // 60s / 4s
        assert_eq!(m.segments[0], "http://cdn.example.com/d/seg-0001.m4s");
        assert_eq!(m.segments[14], "http://cdn.example.com/d/seg-0015.m4s");
        let capped = parse_dash_capped(
            mpd,
            "http://cdn.example.com/d/manifest.mpd",
            Some(1_000_000),
        )
        .unwrap();
        assert_eq!(capped.bandwidth, Some(800000));

        // SegmentTimeline with repeats and $Time$.
        let mpd = r#"<MPD mediaPresentationDuration="PT30S"><Period><AdaptationSet>
          <Representation id="v" bandwidth="100">
           <SegmentTemplate timescale="1" startNumber="7"
             initialization="i.mp4" media="s-$Time$.m4s">
            <SegmentTimeline><S t="0" d="10" r="2"/></SegmentTimeline>
           </SegmentTemplate>
          </Representation></AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/m.mpd").unwrap();
        assert_eq!(
            m.segments,
            vec!["http://h/s-0.m4s", "http://h/s-10.m4s", "http://h/s-20.m4s"]
        );

        // SegmentList + BaseURL.
        let mpd = r#"<MPD><Period><BaseURL>http://cdn2.example.com/x/</BaseURL>
          <AdaptationSet><Representation id="v" bandwidth="5">
           <SegmentList><Initialization sourceURL="init.mp4"/>
            <SegmentURL media="1.m4s"/><SegmentURL media="2.m4s"/>
           </SegmentList>
          </Representation></AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/m.mpd").unwrap();
        assert_eq!(
            m.init_uri.as_deref(),
            Some("http://cdn2.example.com/x/init.mp4")
        );
        assert_eq!(m.segments.len(), 2);
        assert_eq!(m.segments[1], "http://cdn2.example.com/x/2.m4s");

        assert!(parse_dash("<html></html>", "http://h/m.mpd").is_err());
        assert_eq!(parse_iso8601_duration("PT1H2M3.5S"), Some(3723.5));
        assert_eq!(
            substitute_template("a-$$-$Number%03d$-$Bandwidth$", 7, 0, "v", 42),
            "a-$-007-42"
        );
    }
}
