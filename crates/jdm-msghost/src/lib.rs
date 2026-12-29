//! JDM native-messaging host library.
//!
//! Wire format (Chrome/Edge/Firefox native messaging): each message is a
//! 4-byte little-endian length followed by that many bytes of UTF-8 JSON.
//! The shared message schema lives in `extension/shared/protocol.js` and
//! is mirrored here; both sides validate independently (never trust the
//! browser side just because it is ours — any local process could speak
//! to this host if the browser registration is bypassed).
//!
//! Browser headers (cookie/user-agent/referer/origin) are accepted only
//! for the requested download, validated/bounded, never logged, and
//! Debug-redacted. Signed video CDNs 403 without them.

pub mod json;

use json::Value;
use std::io::{self, Read, Write};
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

pub const HOST_NAME: &str = "com.jubayerhossain.jdm";
pub const PROTOCOL_VERSION: i64 = 1;
pub const HOST_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Inbound cap (extension -> host). Chrome allows far more; JDM messages
/// are small, so anything bigger is abuse or a bug.
pub const MAX_INBOUND_BYTES: usize = 4 * 1024 * 1024;
/// Outbound cap (host -> extension): Chrome hard limit is 1 MB.
pub const MAX_OUTBOUND_BYTES: usize = 1024 * 1024;
const MAX_URL_LEN: usize = 8192;
const MAX_BATCH_ITEMS: usize = 500;

/// Browser request headers for one download. Cookie is sensitive:
/// manual Debug redacts it; callers must never log this struct's values.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct RequestHeaders {
    pub cookie: Option<String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub origin: Option<String>,
}
impl std::fmt::Debug for RequestHeaders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestHeaders")
            .field("cookie", &self.cookie.as_ref().map(|_| "<redacted>"))
            .field("user_agent", &self.user_agent)
            .field("referer", &self.referer)
            .field("origin", &self.origin)
            .finish()
    }
}
impl RequestHeaders {
    pub fn is_empty(&self) -> bool {
        self.cookie.is_none()
            && self.user_agent.is_none()
            && self.referer.is_none()
            && self.origin.is_none()
    }
    /// Engine header pairs (cookie/origin; referer/UA also have fields).
    pub fn pairs(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(v) = &self.cookie {
            out.push(("cookie".into(), v.clone()));
        }
        if let Some(v) = &self.origin {
            out.push(("origin".into(), v.clone()));
        }
        out
    }
    pub fn merged(&self, over: &RequestHeaders) -> RequestHeaders {
        RequestHeaders {
            cookie: over.cookie.clone().or_else(|| self.cookie.clone()),
            user_agent: over.user_agent.clone().or_else(|| self.user_agent.clone()),
            referer: over.referer.clone().or_else(|| self.referer.clone()),
            origin: over.origin.clone().or_else(|| self.origin.clone()),
        }
    }
}
pub fn parse_headers(obj: &Value) -> Result<RequestHeaders, ProtocolError> {
    let Some(h) = obj.get("headers") else {
        return Ok(RequestHeaders::default());
    };
    if matches!(h, Value::Null) {
        return Ok(RequestHeaders::default());
    }
    let clean =
        |key: &'static str, max: usize| -> Result<Option<String>, ProtocolError> {
            Ok(opt_string(h, key, max)?
                .filter(|v| !v.is_empty() && !v.chars().any(|c| c.is_control())))
        };
    Ok(RequestHeaders {
        cookie: clean("cookie", 8192)?,
        user_agent: clean("userAgent", 1024)?,
        referer: clean("referer", MAX_URL_LEN)?,
        origin: clean("origin", 2048)?,
    })
}
pub fn headers_value(h: &RequestHeaders) -> Value {
    let mut pairs = Vec::new();
    let mut push = |k: &str, v: &Option<String>| {
        if let Some(v) = v {
            pairs.push((k.to_string(), Value::Str(v.clone())));
        }
    };
    push("cookie", &h.cookie);
    push("userAgent", &h.user_agent);
    push("referer", &h.referer);
    push("origin", &h.origin);
    Value::Obj(pairs)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRequest {
    pub url: String,
    pub referer: Option<String>,
    pub page_url: Option<String>,
    pub filename: Option<String>,
    pub user_agent: Option<String>,
    pub mime: Option<String>,
    pub size: Option<i64>,
    /// True when the user explicitly asked (context menu / popup / panel),
    /// false for automatic capture. The app may confirm automatic ones.
    pub explicit: bool,
    pub headers: RequestHeaders,
}

/// One discovered video format (extension shared/video-formats.js).
/// `url` is empty only for protected formats (signature cipher),
/// which are listed in the app but cannot be downloaded directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoFormat {
    pub itag: i64,
    pub kind: String, // direct | hls | dash
    pub url: String,
    pub protected: bool,
    pub mime: String,
    pub container: String,
    pub width: i64,
    pub height: i64,
    pub fps: i64,
    pub bitrate: i64,
    pub size: i64,
    pub has_video: bool,
    pub has_audio: bool,
    pub label: String,
    pub headers: RequestHeaders,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Ping,
    GetStatus,
    Download(DownloadRequest),
    DownloadBatch(Vec<DownloadRequest>),
    VideoCandidate {
        page_url: String,
        media_url: Option<String>,
        title: Option<String>,
        formats: Vec<VideoFormat>,
        headers: RequestHeaders,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub id: String,
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    BadJson(String),
    UnsupportedVersion(i64),
    UnknownType(String),
    InvalidField(&'static str),
    MessageTooLarge(usize),
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadJson(e) => write!(f, "bad JSON: {e}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported protocol version {v}"),
            Self::UnknownType(t) => write!(f, "unknown message type {t:?}"),
            Self::InvalidField(name) => write!(f, "invalid or missing field {name}"),
            Self::MessageTooLarge(n) => write!(f, "message too large: {n} bytes"),
        }
    }
}
impl std::error::Error for ProtocolError {}

fn opt_string(
    obj: &Value,
    key: &'static str,
    max_len: usize,
) -> Result<Option<String>, ProtocolError> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Str(s)) if s.len() <= max_len => Ok(Some(s.clone())),
        Some(_) => Err(ProtocolError::InvalidField(key)),
    }
}

/// Only http/https downloads are accepted; file:, data:, javascript: etc.
/// are rejected here even if the extension already filtered them.
pub fn valid_download_url(url: &str) -> bool {
    if url.len() > MAX_URL_LEN || url.chars().any(|c| c.is_control() || c == ' ') {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    for scheme in ["http://", "https://"] {
        if let Some(rest) = lower.strip_prefix(scheme) {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            // Strip optional userinfo and port for the emptiness check.
            let host = host.rsplit('@').next().unwrap_or("");
            let host = host.split(':').next().unwrap_or("");
            return !host.is_empty();
        }
    }
    false
}

fn parse_download(obj: &Value) -> Result<DownloadRequest, ProtocolError> {
    let url = obj
        .get("url")
        .and_then(Value::as_str)
        .ok_or(ProtocolError::InvalidField("url"))?
        .to_string();
    if !valid_download_url(&url) {
        return Err(ProtocolError::InvalidField("url"));
    }
    let size = match obj.get("size") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_i64() {
            Some(n) if n >= 0 => Some(n),
            _ => return Err(ProtocolError::InvalidField("size")),
        },
    };
    Ok(DownloadRequest {
        url,
        referer: opt_string(obj, "referer", MAX_URL_LEN)?,
        page_url: opt_string(obj, "pageUrl", MAX_URL_LEN)?,
        filename: opt_string(obj, "filename", 512)?,
        user_agent: opt_string(obj, "userAgent", 1024)?,
        mime: opt_string(obj, "mime", 256)?,
        size,
        explicit: obj
            .get("explicit")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        headers: parse_headers(obj)?,
    })
}

fn bounded_i64(obj: &Value, key: &str, max: i64) -> i64 {
    obj.get(key)
        .and_then(Value::as_i64)
        .filter(|n| *n >= 0)
        .map(|n| n.min(max))
        .unwrap_or(0)
}

fn parse_formats(payload: &Value) -> Result<Vec<VideoFormat>, ProtocolError> {
    let Some(items) = payload.get("formats") else {
        return Ok(Vec::new());
    };
    let items = items
        .as_arr()
        .ok_or(ProtocolError::InvalidField("formats"))?;
    if items.len() > 80 {
        return Err(ProtocolError::InvalidField("formats"));
    }
    let mut out = Vec::new();
    for item in items {
        let kind = item.get("kind").and_then(Value::as_str).unwrap_or("direct");
        if !matches!(kind, "direct" | "hls" | "dash") {
            continue;
        }
        let url = item.get("url").and_then(Value::as_str).unwrap_or("");
        let protected = item
            .get("protected")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if url.is_empty() {
            if !protected {
                continue;
            }
        } else if !valid_download_url(url) {
            continue; // drop junk entries, keep the rest of the list
        }
        out.push(VideoFormat {
            itag: bounded_i64(item, "itag", 100_000),
            kind: kind.to_string(),
            url: url.to_string(),
            protected: protected && url.is_empty(),
            mime: opt_string(item, "mime", 128)?.unwrap_or_default(),
            container: opt_string(item, "container", 16)?.unwrap_or_default(),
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
            label: opt_string(item, "label", 160)?.unwrap_or_default(),
            headers: parse_headers(item)?,
        });
    }
    Ok(out)
}

fn format_value(f: &VideoFormat) -> Value {
    Value::Obj(vec![
        ("itag".into(), Value::Num(f.itag as f64)),
        ("kind".into(), Value::Str(f.kind.clone())),
        ("url".into(), Value::Str(f.url.clone())),
        ("protected".into(), Value::Bool(f.protected)),
        ("mime".into(), Value::Str(f.mime.clone())),
        ("container".into(), Value::Str(f.container.clone())),
        ("width".into(), Value::Num(f.width as f64)),
        ("height".into(), Value::Num(f.height as f64)),
        ("fps".into(), Value::Num(f.fps as f64)),
        ("bitrate".into(), Value::Num(f.bitrate as f64)),
        ("size".into(), Value::Num(f.size as f64)),
        ("hasVideo".into(), Value::Bool(f.has_video)),
        ("hasAudio".into(), Value::Bool(f.has_audio)),
        ("label".into(), Value::Str(f.label.clone())),
        ("headers".into(), headers_value(&f.headers)),
    ])
}

/// Parse and validate one message body (JSON text, no length prefix).
pub fn parse_envelope(body: &str) -> Result<Envelope, ProtocolError> {
    let value = json::parse(body).map_err(|e| ProtocolError::BadJson(e.0))?;
    let version = value
        .get("v")
        .and_then(Value::as_i64)
        .ok_or(ProtocolError::InvalidField("v"))?;
    if version != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(version));
    }
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .ok_or(ProtocolError::InvalidField("id"))?
        .to_string();
    let msg_type = value
        .get("type")
        .and_then(Value::as_str)
        .ok_or(ProtocolError::InvalidField("type"))?;
    let payload = value.get("payload").cloned().unwrap_or(Value::Null);
    let request = match msg_type {
        "ping" => Request::Ping,
        "get_status" => Request::GetStatus,
        "download" => Request::Download(parse_download(&payload)?),
        "download_batch" => {
            let items = payload
                .get("items")
                .and_then(Value::as_arr)
                .ok_or(ProtocolError::InvalidField("items"))?;
            if items.is_empty() || items.len() > MAX_BATCH_ITEMS {
                return Err(ProtocolError::InvalidField("items"));
            }
            Request::DownloadBatch(
                items
                    .iter()
                    .map(parse_download)
                    .collect::<Result<Vec<_>, _>>()?,
            )
        }
        "video_candidate" => {
            let page_url = payload
                .get("pageUrl")
                .and_then(Value::as_str)
                .filter(|u| valid_download_url(u))
                .ok_or(ProtocolError::InvalidField("pageUrl"))?
                .to_string();
            let media_url = opt_string(&payload, "mediaUrl", MAX_URL_LEN)?;
            if let Some(u) = &media_url {
                if !valid_download_url(u) {
                    return Err(ProtocolError::InvalidField("mediaUrl"));
                }
            }
            Request::VideoCandidate {
                page_url,
                media_url,
                title: opt_string(&payload, "title", 512)?,
                formats: parse_formats(&payload)?,
                headers: parse_headers(&payload)?,
            }
        }
        other => return Err(ProtocolError::UnknownType(other.to_string())),
    };
    Ok(Envelope { id, request })
}

/// Build a response body. `ok=false` carries a human-readable `error`.
pub fn response_json(id: &str, ok: bool, extra: Vec<(String, Value)>) -> String {
    let mut pairs = vec![
        ("v".to_string(), Value::Num(PROTOCOL_VERSION as f64)),
        ("id".to_string(), Value::Str(id.to_string())),
        ("ok".to_string(), Value::Bool(ok)),
    ];
    pairs.extend(extra);
    Value::Obj(pairs).to_json()
}

pub fn error_response(id: &str, message: &str) -> String {
    response_json(
        id,
        false,
        vec![("error".to_string(), Value::Str(message.to_string()))],
    )
}

// ---- Framing ---------------------------------------------------------------

/// Read one framed message. `Ok(None)` = clean EOF before a new message.
pub fn read_message(reader: &mut impl Read) -> io::Result<Option<String>> {
    let mut header = [0u8; 4];
    match reader.read_exact(&mut header) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(header) as usize;
    if len > MAX_INBOUND_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            ProtocolError::MessageTooLarge(len).to_string(),
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    String::from_utf8(body)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write_message(writer: &mut impl Write, body: &str) -> io::Result<()> {
    if body.len() > MAX_OUTBOUND_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            ProtocolError::MessageTooLarge(body.len()).to_string(),
        ));
    }
    writer.write_all(&(body.len() as u32).to_le_bytes())?;
    writer.write_all(body.as_bytes())?;
    writer.flush()
}

// ---- Handling --------------------------------------------------------------

/// What the host does with a validated request. The app integration can
/// implement this over IPC; the standalone default spools to disk.
pub trait Handler {
    /// Returns extra response fields on success, or an error message.
    fn handle(&mut self, envelope: &Envelope) -> Result<Vec<(String, Value)>, String>;
}

/// Default standalone handler: ping/status answered directly; downloads
/// and video candidates are written as one JSON file per request into a
/// spool directory (atomic tmp+rename) for the JDM app to pick up. This
/// keeps capture working even while the app window is closed, and is the
/// honest fallback until the parent wires direct IPC.
pub struct SpoolHandler {
    pub spool_dir: PathBuf,
    counter: u64,
}

impl SpoolHandler {
    pub fn new(spool_dir: PathBuf) -> Self {
        Self {
            spool_dir,
            counter: 0,
        }
    }

    fn spool(&mut self, envelope: &Envelope, kind: &str, body: &Value) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.spool_dir)
            .map_err(|e| format!("cannot create spool dir: {e}"))?;
        self.counter += 1;
        let safe_id: String = envelope
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(64)
            .collect();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let name = format!("{stamp}-{}-{safe_id}-{kind}.json", self.counter);
        let record = Value::Obj(vec![
            ("kind".to_string(), Value::Str(kind.to_string())),
            ("requestId".to_string(), Value::Str(envelope.id.clone())),
            ("receivedUnixMs".to_string(), Value::Num(stamp as f64)),
            ("payload".to_string(), body.clone()),
        ]);
        let tmp = self.spool_dir.join(format!(".{name}.tmp"));
        let dest = self.spool_dir.join(&name);
        std::fs::write(&tmp, record.to_json()).map_err(|e| format!("spool write failed: {e}"))?;
        std::fs::rename(&tmp, &dest).map_err(|e| format!("spool rename failed: {e}"))?;
        Ok(dest)
    }
}

fn download_value(d: &DownloadRequest) -> Value {
    let mut pairs = vec![
        ("url".to_string(), Value::Str(d.url.clone())),
        ("explicit".to_string(), Value::Bool(d.explicit)),
    ];
    let mut push_opt = |key: &str, val: &Option<String>| {
        if let Some(v) = val {
            pairs.push((key.to_string(), Value::Str(v.clone())));
        }
    };
    push_opt("referer", &d.referer);
    push_opt("pageUrl", &d.page_url);
    push_opt("filename", &d.filename);
    push_opt("userAgent", &d.user_agent);
    push_opt("mime", &d.mime);
    if !d.headers.is_empty() {
        pairs.push(("headers".to_string(), headers_value(&d.headers)));
    }
    if let Some(size) = d.size {
        pairs.push(("size".to_string(), Value::Num(size as f64)));
    }
    Value::Obj(pairs)
}

impl Handler for SpoolHandler {
    fn handle(&mut self, envelope: &Envelope) -> Result<Vec<(String, Value)>, String> {
        match &envelope.request {
            Request::Ping => Ok(vec![
                ("type".into(), Value::Str("pong".into())),
                ("host".into(), Value::Str(HOST_NAME.into())),
                ("hostVersion".into(), Value::Str(HOST_VERSION.into())),
            ]),
            Request::GetStatus => Ok(vec![
                ("type".into(), Value::Str("status".into())),
                ("hostVersion".into(), Value::Str(HOST_VERSION.into())),
                (
                    "spoolDir".into(),
                    Value::Str(self.spool_dir.display().to_string()),
                ),
            ]),
            Request::Download(d) => {
                self.spool(envelope, "download", &download_value(d))?;
                Ok(vec![("queued".into(), Value::Num(1.0))])
            }
            Request::DownloadBatch(items) => {
                for item in items {
                    self.spool(envelope, "download", &download_value(item))?;
                }
                Ok(vec![("queued".into(), Value::Num(items.len() as f64))])
            }
            Request::VideoCandidate {
                page_url,
                media_url,
                title,
                formats,
                headers,
            } => {
                let mut pairs = vec![("pageUrl".to_string(), Value::Str(page_url.clone()))];
                if let Some(u) = media_url {
                    pairs.push(("mediaUrl".to_string(), Value::Str(u.clone())));
                }
                if let Some(t) = title {
                    pairs.push(("title".to_string(), Value::Str(t.clone())));
                }
                if !headers.is_empty() {
                    pairs.push(("headers".to_string(), headers_value(headers)));
                }
                if !formats.is_empty() {
                    pairs.push((
                        "formats".to_string(),
                        Value::Arr(formats.iter().map(format_value).collect()),
                    ));
                }
                self.spool(envelope, "video_candidate", &Value::Obj(pairs))?;
                Ok(vec![("queued".into(), Value::Num(1.0))])
            }
        }
    }
}

/// Serve framed messages until EOF. Protocol errors get an error reply
/// (id "unknown" when the envelope itself could not be parsed); framing
/// errors end the loop because the stream can no longer be trusted.
pub fn serve(
    reader: &mut impl Read,
    writer: &mut impl Write,
    handler: &mut impl Handler,
) -> io::Result<()> {
    while let Some(body) = read_message(reader)? {
        let reply = match parse_envelope(&body) {
            Ok(envelope) => match handler.handle(&envelope) {
                Ok(extra) => response_json(&envelope.id, true, extra),
                Err(message) => error_response(&envelope.id, &message),
            },
            Err(e) => error_response("unknown", &e.to_string()),
        };
        write_message(writer, &reply)?;
    }
    Ok(())
}

/// Default spool location: `$JDM_SPOOL_DIR`, else a per-user data folder.
/// On Windows the parent/installer should set JDM_SPOOL_DIR under
/// `%LOCALAPPDATA%\JDM\spool`; the fallback here keeps the host usable
/// standalone on any OS for testing.
pub fn default_spool_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("JDM_SPOOL_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return Path::new(&local).join("JDM").join("spool");
        }
    }
    std::env::temp_dir().join("jdm-spool")
}

/// Validate the caller argument browsers pass to a native host.
/// Chrome/Edge: `chrome-extension://<32-char id>/`.
/// Firefox: the host manifest path, then the extension id as argv[2].
/// If `JDM_ALLOWED_ORIGINS` (comma-separated) is set, the origin/id must
/// be listed; otherwise any well-formed browser caller is accepted
/// (the browser itself already restricts by the host manifest).
pub fn caller_allowed(args: &[String]) -> bool {
    let origin = args.get(1).map(String::as_str).unwrap_or("");
    let firefox_id = args.get(2).map(String::as_str);
    let well_formed = is_chrome_origin(origin)
        || firefox_id.is_some_and(|id| !id.is_empty() && id.len() <= 128 && !id.contains('/'));
    if !well_formed {
        // No recognisable browser caller (e.g. run by hand): still allow
        // only when no allowlist is configured, so manual smoke tests work
        // but a locked-down install stays locked down.
        return std::env::var_os("JDM_ALLOWED_ORIGINS").is_none() && origin.is_empty();
    }
    match std::env::var("JDM_ALLOWED_ORIGINS") {
        Ok(list) if !list.trim().is_empty() => list
            .split(',')
            .map(str::trim)
            .any(|allowed| allowed == origin || Some(allowed) == firefox_id),
        _ => true,
    }
}

fn is_chrome_origin(origin: &str) -> bool {
    let Some(id) = origin
        .strip_prefix("chrome-extension://")
        .and_then(|rest| rest.strip_suffix('/'))
    else {
        return false;
    };
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn msg(body: &str) -> String {
        body.to_string()
    }

    #[test]
    fn framing_roundtrip_and_eof() {
        let mut wire = Vec::new();
        write_message(&mut wire, &msg(r#"{"v":1}"#)).unwrap();
        write_message(&mut wire, &msg(r#"{"v":1,"x":"ঢাকা"}"#)).unwrap();
        let mut cursor = Cursor::new(wire);
        assert_eq!(read_message(&mut cursor).unwrap().unwrap(), r#"{"v":1}"#);
        assert!(read_message(&mut cursor).unwrap().unwrap().contains("ঢাকা"));
        assert_eq!(read_message(&mut cursor).unwrap(), None);
        // Oversize header is rejected without allocating the body.
        let mut evil = Cursor::new((u32::MAX).to_le_bytes().to_vec());
        assert!(read_message(&mut evil).is_err());
    }

    #[test]
    fn envelope_validation() {
        let ok = parse_envelope(
            r#"{"v":1,"id":"a1","type":"download","payload":{"url":"https://example.com/f.zip","explicit":true,"size":123}}"#,
        )
        .unwrap();
        match ok.request {
            Request::Download(d) => {
                assert_eq!(d.url, "https://example.com/f.zip");
                assert!(d.explicit);
                assert_eq!(d.size, Some(123));
            }
            other => panic!("unexpected {other:?}"),
        }
        for (body, why) in [
            (r#"{"v":2,"id":"a","type":"ping"}"#, "version"),
            (r#"{"v":1,"id":"a","type":"nope"}"#, "type"),
            (
                r#"{"v":1,"id":"a","type":"download","payload":{"url":"file:///etc/passwd"}}"#,
                "scheme",
            ),
            (
                r#"{"v":1,"id":"a","type":"download","payload":{"url":"javascript:alert(1)"}}"#,
                "scheme2",
            ),
            (r#"{"v":1,"type":"ping"}"#, "id"),
            ("not json", "json"),
        ] {
            assert!(parse_envelope(body).is_err(), "{why} must be rejected");
        }
        assert!(valid_download_url("http://127.0.0.1:8080/x"));
        assert!(!valid_download_url("https:///no-host"));
        assert!(!valid_download_url("https://exa mple.com/"));
    }

    #[test]
    fn serve_ping_and_spool_download() {
        let dir = std::env::temp_dir().join(format!("jdm-msghost-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut input = Vec::new();
        write_message(&mut input, r#"{"v":1,"id":"p1","type":"ping"}"#).unwrap();
        write_message(
            &mut input,
            r#"{"v":1,"id":"d1","type":"download","payload":{"url":"https://example.com/a.zip","filename":"a.zip"}}"#,
        )
        .unwrap();
        write_message(&mut input, r#"{"v":1,"id":"x","type":"bogus"}"#).unwrap();
        let mut output = Vec::new();
        let mut handler = SpoolHandler::new(dir.clone());
        serve(&mut Cursor::new(input), &mut output, &mut handler).unwrap();

        let mut cursor = Cursor::new(output);
        let pong = read_message(&mut cursor).unwrap().unwrap();
        assert!(
            pong.contains("\"pong\"") && pong.contains("\"ok\":true"),
            "{pong}"
        );
        let ack = read_message(&mut cursor).unwrap().unwrap();
        assert!(ack.contains("\"queued\":1"), "{ack}");
        let err = read_message(&mut cursor).unwrap().unwrap();
        assert!(err.contains("\"ok\":false"), "{err}");

        let spooled: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(spooled.len(), 1);
        let text = std::fs::read_to_string(spooled[0].as_ref().unwrap().path()).unwrap();
        let parsed = json::parse(&text).unwrap();
        assert_eq!(
            parsed.get("payload").unwrap().get("url").unwrap().as_str(),
            Some("https://example.com/a.zip")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn video_candidate_formats_validated_and_spooled() {
        let body = r#"{"v":1,"id":"v1","type":"video_candidate","payload":{"pageUrl":"https://www.youtube.com/watch?v=x","title":"Clip","formats":[{"itag":22,"kind":"direct","url":"https://cdn.example/v22.mp4","mime":"video/mp4","container":"mp4","width":1280,"height":720,"fps":30,"bitrate":2000000,"size":30000000,"hasVideo":true,"hasAudio":true,"label":"720p"},{"itag":248,"kind":"direct","url":"","protected":true,"height":1080,"hasVideo":true},{"kind":"direct","url":"javascript:alert(1)","height":9999}]}}"#;
        let env = parse_envelope(body).unwrap();
        let Request::VideoCandidate { formats, .. } = &env.request else {
            panic!("wrong request");
        };
        assert_eq!(formats.len(), 2, "junk format dropped");
        assert_eq!(formats[0].height, 720);
        assert_eq!(formats[0].size, 30_000_000);
        assert!(formats[1].protected && formats[1].url.is_empty());
    }

    #[test]
    fn caller_origin_shapes() {
        assert!(is_chrome_origin(
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/"
        ));
        assert!(!is_chrome_origin("chrome-extension://short/"));
        assert!(!is_chrome_origin("https://example.com/"));
    }
}
