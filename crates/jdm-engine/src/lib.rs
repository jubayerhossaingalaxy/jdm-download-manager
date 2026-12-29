//! JDM download engine (Phase 2: HTTPS).
//!
//! Own clean-room code, low dependency:
//! - HTTP/1.1 probe: HEAD, then `Range: bytes=0-0` to prove resume support.
//!   Range support is the main split condition (study-33..41 evidence).
//! - Segmented parallel download: each worker thread owns a connection
//!   and a file handle, seeks to its segment offset and writes directly
//!   (sparse/direct offset write — no end-of-download assembly).
//! - `http://` plain and `https://` via rustls (TLS 1.3, 1.2 fallback,
//!   ring provider, Mozilla roots from webpki-roots, SNI + certificate
//!   verification always on). Segmented Range works over both.
//! - Resume state file `<file>.jdmstate` (own simple text format).
//! - Speed calculation with exponential smoothing.
//!
//! Honest limits: HTTP/2 and HTTP/3 are later phases — ALPN offers only
//! `http/1.1`, so a TLS server can never pick a protocol we cannot speak.
//! Certificate errors are hard failures, never a silent downgrade.

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum EngineError {
    InvalidUrl(String),
    UnsupportedScheme(String),
    Http {
        status: u16,
        message: String,
    },
    /// TLS handshake / certificate verification failure (https only).
    Tls(String),
    Io(io::Error),
    Cancelled,
    Protocol(String),
}
impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidUrl(u) => write!(f, "invalid URL: {u}"),
            Self::UnsupportedScheme(s) => {
                write!(f, "scheme '{s}' not supported (http/https only)")
            }
            Self::Http { status, message } => write!(f, "HTTP {status}: {message}"),
            Self::Tls(m) => write!(f, "TLS error: {m}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Cancelled => write!(f, "cancelled"),
            Self::Protocol(m) => write!(f, "protocol error: {m}"),
        }
    }
}
impl std::error::Error for EngineError {}
impl From<io::Error> for EngineError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
pub type Result<T> = std::result::Result<T, EngineError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path: String, // path + query
}

pub fn parse_url(url: &str) -> Result<ParsedUrl> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| EngineError::InvalidUrl(url.to_string()))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(EngineError::UnsupportedScheme(scheme));
    }
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        // IPv6 literal [::1]:8080
        let (h, tail) = stripped
            .split_once(']')
            .ok_or_else(|| EngineError::InvalidUrl(url.to_string()))?;
        let port = tail
            .strip_prefix(':')
            .map(|p| p.parse::<u16>())
            .transpose()
            .map_err(|_| EngineError::InvalidUrl(url.to_string()))?;
        (h.to_string(), port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (
            h.to_string(),
            Some(
                p.parse::<u16>()
                    .map_err(|_| EngineError::InvalidUrl(url.to_string()))?,
            ),
        )
    } else {
        (authority.to_string(), None)
    };
    if host.is_empty() {
        return Err(EngineError::InvalidUrl(url.to_string()));
    }
    let port = port.unwrap_or(if scheme == "https" { 443 } else { 80 });
    Ok(ParsedUrl {
        scheme,
        host,
        port,
        path: path.to_string(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    pub status: u16,
    pub content_length: Option<u64>,
    pub accept_ranges: bool,
    pub resumable: bool,
    pub content_type: Option<String>,
    pub file_name: Option<String>,
    pub final_url: String,
}

struct ResponseHead {
    status: u16,
    headers: Vec<(String, String)>,
}
impl ResponseHead {
    fn get(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// One connection to a server: plain TCP for `http://`, rustls-wrapped
/// TCP for `https://`. Everything above this layer (probe, Range,
/// segmented workers, chunked) is identical for both schemes.
enum Conn {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}
impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.read(buf),
            Conn::Tls(s) => s.read(buf),
        }
    }
}
impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.write(buf),
            Conn::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Conn::Plain(s) => s.flush(),
            Conn::Tls(s) => s.flush(),
        }
    }
}

/// Build a client config trusting `roots`. ALPN offers only `http/1.1`
/// (HTTP/2 is a later phase) so negotiation can never strand us.
// ring has no post-quantum key exchange yet (rustls deprecates its
// provider for that reason); ring is still our choice for Phase 2 —
// small, no aws-lc-rs C/nasm build on Windows. Revisit for PQ later.
#[allow(deprecated)]
fn build_tls_config(roots: RootCertStore) -> Arc<ClientConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring provider supports TLS 1.2/1.3")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(config)
}

/// Process-wide HTTPS config: Mozilla roots via webpki-roots, built once
/// and shared by every connection (probe + all segment workers).
fn tls_client_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            };
            build_tls_config(roots)
        })
        .clone()
}

/// SNI / certificate name for `host` (DNS name or IP literal).
fn server_name(host: &str) -> Result<ServerName<'static>> {
    ServerName::try_from(host.to_string())
        .map_err(|_| EngineError::Tls(format!("invalid TLS server name: {host}")))
}

/// `tls` overrides the default webpki-roots config — used by tests with a
/// local self-signed server; production callers always pass `None`.
fn connect_with(url: &ParsedUrl, tls: Option<&Arc<ClientConfig>>) -> Result<Conn> {
    let mut stream = TcpStream::connect((url.host.as_str(), url.port))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let _ = stream.set_nodelay(true);
    if url.scheme != "https" {
        return Ok(Conn::Plain(stream));
    }
    let config = tls.cloned().unwrap_or_else(tls_client_config);
    let mut conn = ClientConnection::new(config, server_name(&url.host)?)
        .map_err(|e| EngineError::Tls(e.to_string()))?;
    // Handshake eagerly so certificate/protocol failures surface here as
    // Tls errors, not later as confusing mid-download I/O errors.
    while conn.is_handshaking() {
        conn.complete_io(&mut stream)
            .map_err(|e| EngineError::Tls(e.to_string()))?;
    }
    Ok(Conn::Tls(Box::new(StreamOwned::new(conn, stream))))
}

fn send_request(
    stream: &mut Conn,
    method: &str,
    url: &ParsedUrl,
    range: Option<(u64, u64)>,
) -> Result<()> {
    let host_hdr = if url.host.contains(':') {
        format!("[{}]:{}", url.host, url.port)
    } else {
        format!("{}:{}", url.host, url.port)
    };
    let mut req = format!(
        "{method} {} HTTP/1.1\r\nHost: {host_hdr}\r\nUser-Agent: JDM/0.1 (Jubayer Download Manager)\r\nAccept: */*\r\nConnection: close\r\n",
        url.path
    );
    if let Some((a, b)) = range {
        req.push_str(&format!("Range: bytes={a}-{b}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;
    Ok(())
}

fn read_head(reader: &mut BufReader<Conn>) -> Result<ResponseHead> {
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| EngineError::Protocol(format!("bad status line: {}", line.trim())))?;
    let mut headers = Vec::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    Ok(ResponseHead { status, headers })
}

fn file_name_from_disposition(v: &str) -> Option<String> {
    // filename*=UTF-8''name  or  filename="name"
    if let Some(i) = v.to_ascii_lowercase().find("filename*=") {
        let rest = &v[i + 10..];
        let name = rest
            .split("''")
            .nth(1)
            .unwrap_or(rest)
            .trim()
            .trim_matches('"');
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    let i = v.to_ascii_lowercase().find("filename=")?;
    let name = v[i + 9..].trim().trim_matches('"').trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Probe a URL: follow up to 5 redirects, HEAD first; if size/range is
/// unclear, prove resume with a 1-byte Range GET (206 = resumable).
pub fn probe(url: &str) -> Result<ProbeResult> {
    probe_with(url, None)
}

fn probe_with(url: &str, tls: Option<&Arc<ClientConfig>>) -> Result<ProbeResult> {
    let mut current = url.to_string();
    for _ in 0..=5 {
        let parsed = parse_url(&current)?;
        let mut stream = connect_with(&parsed, tls)?;
        send_request(&mut stream, "HEAD", &parsed, None)?;
        let mut reader = BufReader::new(stream);
        let head = read_head(&mut reader)?;
        if (300..400).contains(&head.status) {
            if let Some(loc) = head.get("location") {
                current = resolve_redirect(&parsed, loc);
                continue;
            }
        }
        if head.status >= 400 {
            return Err(EngineError::Http {
                status: head.status,
                message: "probe failed".into(),
            });
        }
        let content_length = head.get("content-length").and_then(|v| v.parse().ok());
        let accept_ranges = head
            .get("accept-ranges")
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false);
        let content_type = head.get("content-type").map(|s| s.to_string());
        let file_name = head
            .get("content-disposition")
            .and_then(file_name_from_disposition);

        // Prove Range support with a real 1-byte request when size is known.
        let mut resumable = false;
        let mut total = content_length;
        if let Some(len) = content_length.filter(|l| *l > 0) {
            let mut s2 = connect_with(&parsed, tls)?;
            send_request(&mut s2, "GET", &parsed, Some((0, 0)))?;
            let mut r2 = BufReader::new(s2);
            let h2 = read_head(&mut r2)?;
            if h2.status == 206 {
                resumable = true;
                if let Some(cr) = h2.get("content-range") {
                    // bytes 0-0/12345
                    if let Some(t) = cr.rsplit('/').next().and_then(|v| v.parse::<u64>().ok()) {
                        total = Some(t);
                    }
                }
            }
            let _ = len;
        }
        return Ok(ProbeResult {
            status: head.status,
            content_length: total,
            accept_ranges,
            resumable,
            content_type,
            file_name,
            final_url: current,
        });
    }
    Err(EngineError::Protocol("too many redirects".into()))
}

fn resolve_redirect(base: &ParsedUrl, location: &str) -> String {
    if location.contains("://") {
        location.to_string()
    } else if let Some(rest) = location.strip_prefix("//") {
        format!("{}://{}", base.scheme, rest)
    } else if location.starts_with('/') {
        format!("{}://{}:{}{}", base.scheme, base.host, base.port, location)
    } else {
        let dir = base.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        format!(
            "{}://{}:{}/{}/{}",
            base.scheme,
            base.host,
            base.port,
            dir.trim_start_matches('/'),
            location
        )
        .replace("//", "/")
        .replacen(":/", "://", 1)
    }
}

/// Plan `connections` segments over `total` bytes. Restrained: tiny files
/// get fewer segments; never more than MAX_CONNECTIONS (32).
pub fn plan_segments(total: u64, connections: u32) -> Vec<(u64, u64)> {
    if total == 0 {
        return Vec::new();
    }
    let max_by_size = (total / (256 * 1024)).max(1); // >=256 KiB per segment
    let n = (connections.max(1) as u64)
        .min(jdm_core::MAX_CONNECTIONS as u64)
        .min(max_by_size)
        .min(total);
    let base = total / n;
    let rem = total % n;
    let mut out = Vec::with_capacity(n as usize);
    let mut start = 0u64;
    for i in 0..n {
        let len = base + if i < rem { 1 } else { 0 };
        out.push((start, start + len - 1));
        start += len;
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeState {
    pub url: String,
    pub total: u64,
    /// (start, end_inclusive, done_bytes_from_start)
    pub segments: Vec<(u64, u64, u64)>,
}

impl ResumeState {
    pub fn downloaded(&self) -> u64 {
        self.segments.iter().map(|s| s.2).sum()
    }
    pub fn is_complete(&self) -> bool {
        self.total > 0 && self.downloaded() >= self.total
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut s = format!("jdmstate=1\nurl={}\ntotal={}\n", self.url, self.total);
        for (a, b, done) in &self.segments {
            s.push_str(&format!("seg={a},{b},{done}\n"));
        }
        let tmp = path.with_extension("jdmstate.tmp");
        std::fs::write(&tmp, s)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
    pub fn load(path: &Path) -> Option<ResumeState> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut url = String::new();
        let mut total = 0u64;
        let mut segments = Vec::new();
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("url=") {
                url = v.to_string();
            } else if let Some(v) = line.strip_prefix("total=") {
                total = v.parse().ok()?;
            } else if let Some(v) = line.strip_prefix("seg=") {
                let p: Vec<u64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                if p.len() == 3 {
                    segments.push((p[0], p[1], p[2]));
                }
            }
        }
        if url.is_empty() || total == 0 || segments.is_empty() {
            return None;
        }
        Some(ResumeState {
            url,
            total,
            segments,
        })
    }
}

pub fn state_path_for(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_os_string();
    s.push(".jdmstate");
    PathBuf::from(s)
}

/// Exponentially-smoothed speed meter.
#[derive(Debug, Clone)]
pub struct SpeedMeter {
    last_bytes: u64,
    last_time: Instant,
    smoothed: f64,
}
impl SpeedMeter {
    pub fn new() -> Self {
        Self {
            last_bytes: 0,
            last_time: Instant::now(),
            smoothed: 0.0,
        }
    }
    pub fn sample(&mut self, total_downloaded: u64) -> f64 {
        let now = Instant::now();
        let dt = now.duration_since(self.last_time).as_secs_f64();
        if dt >= 0.25 {
            let inst = total_downloaded.saturating_sub(self.last_bytes) as f64 / dt;
            self.smoothed = if self.smoothed == 0.0 {
                inst
            } else {
                self.smoothed * 0.7 + inst * 0.3
            };
            self.last_bytes = total_downloaded;
            self.last_time = now;
        }
        self.smoothed
    }
    pub fn current(&self) -> f64 {
        self.smoothed
    }
}
impl Default for SpeedMeter {
    fn default() -> Self {
        Self::new()
    }
}

pub struct DownloadOptions {
    pub connections: u32,
    pub cancel: Arc<AtomicBool>,
}
impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            connections: jdm_core::DEFAULT_CONNECTIONS,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub total: Option<u64>,
    pub downloaded: u64,
    pub segments_used: usize,
    pub resumable: bool,
}

/// Download `url` to `dest`. Progress callback: (downloaded, total, B/s).
/// Resumes from an existing `.jdmstate` when URL+size match.
pub fn download<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64),
{
    download_with(url, dest, opts, None, on_progress)
}

fn download_with<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    tls: Option<Arc<ClientConfig>>,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64),
{
    let probe = probe_with(url, tls.as_ref())?;
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    match (probe.content_length, probe.resumable) {
        (Some(total), true) if total > 0 => {
            download_segmented(&probe.final_url, dest, total, opts, tls, &mut on_progress)
        }
        _ => download_single(
            &probe.final_url,
            dest,
            probe.content_length,
            opts,
            tls.as_ref(),
            &mut on_progress,
        ),
    }
}

fn download_segmented<F>(
    url: &str,
    dest: &Path,
    total: u64,
    opts: &DownloadOptions,
    tls: Option<Arc<ClientConfig>>,
    on_progress: &mut F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64),
{
    let state_path = state_path_for(dest);
    let mut state = ResumeState::load(&state_path)
        .filter(|s| s.url == url && s.total == total && dest.exists())
        .unwrap_or_else(|| ResumeState {
            url: url.to_string(),
            total,
            segments: plan_segments(total, opts.connections)
                .into_iter()
                .map(|(a, b)| (a, b, 0))
                .collect(),
        });
    // Pre-size the file (sparse where the FS supports it) so workers can
    // write at offsets immediately — no assembly step at the end.
    {
        let f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dest)?;
        if f.metadata()?.len() != total {
            f.set_len(total)?;
        }
    }
    let downloaded = Arc::new(AtomicU64::new(state.downloaded()));
    let seg_done: Vec<Arc<AtomicU64>> = state
        .segments
        .iter()
        .map(|s| Arc::new(AtomicU64::new(s.2)))
        .collect();
    let parsed = parse_url(url)?;

    let mut handles = Vec::new();
    for (idx, (start, end, done)) in state.segments.iter().copied().enumerate() {
        if done > end - start {
            continue;
        }
        let (parsed, dest, downloaded, seg_done, cancel, tls) = (
            parsed.clone(),
            dest.to_path_buf(),
            Arc::clone(&downloaded),
            Arc::clone(&seg_done[idx]),
            Arc::clone(&opts.cancel),
            tls.clone(),
        );
        handles.push(std::thread::spawn(move || -> Result<()> {
            let from = start + done;
            let mut stream = connect_with(&parsed, tls.as_ref())?;
            send_request(&mut stream, "GET", &parsed, Some((from, end)))?;
            let mut reader = BufReader::with_capacity(64 * 1024, stream);
            let head = read_head(&mut reader)?;
            if head.status != 206 {
                return Err(EngineError::Http {
                    status: head.status,
                    message: "range request refused".into(),
                });
            }
            let mut file = OpenOptions::new().write(true).open(&dest)?;
            file.seek(SeekFrom::Start(from))?;
            let mut remaining = end - from + 1;
            let mut buf = vec![0u8; 64 * 1024];
            while remaining > 0 {
                if cancel.load(Ordering::Relaxed) {
                    return Err(EngineError::Cancelled);
                }
                let want = remaining.min(buf.len() as u64) as usize;
                let n = reader.read(&mut buf[..want])?;
                if n == 0 {
                    return Err(EngineError::Protocol("connection closed early".into()));
                }
                file.write_all(&buf[..n])?;
                remaining -= n as u64;
                seg_done.fetch_add(n as u64, Ordering::Relaxed);
                downloaded.fetch_add(n as u64, Ordering::Relaxed);
            }
            file.flush()?;
            Ok(())
        }));
    }
    let segments_used = state.segments.len();
    let mut meter = SpeedMeter::new();
    // Poll progress while workers run; persist resume state periodically.
    let mut first_err: Option<EngineError> = None;
    loop {
        let running = handles.iter().any(|h| !h.is_finished());
        let now = downloaded.load(Ordering::Relaxed);
        on_progress(now, Some(total), meter.sample(now));
        for (i, s) in state.segments.iter_mut().enumerate() {
            s.2 = seg_done[i].load(Ordering::Relaxed);
        }
        let _ = state.save(&state_path);
        if !running {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for h in handles {
        match h.join() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
            Err(_) => {
                if first_err.is_none() {
                    first_err = Some(EngineError::Protocol("worker thread panicked".into()));
                }
            }
        }
    }
    for (i, s) in state.segments.iter_mut().enumerate() {
        s.2 = seg_done[i].load(Ordering::Relaxed);
    }
    let final_downloaded = downloaded.load(Ordering::Relaxed);
    on_progress(final_downloaded, Some(total), meter.current());
    if let Some(e) = first_err {
        let _ = state.save(&state_path);
        return Err(e);
    }
    if final_downloaded < total {
        let _ = state.save(&state_path);
        return Err(EngineError::Protocol(format!(
            "incomplete: {final_downloaded}/{total} bytes"
        )));
    }
    let _ = std::fs::remove_file(&state_path);
    Ok(DownloadOutcome {
        total: Some(total),
        downloaded: final_downloaded,
        segments_used,
        resumable: true,
    })
}

fn download_single<F>(
    url: &str,
    dest: &Path,
    total: Option<u64>,
    opts: &DownloadOptions,
    tls: Option<&Arc<ClientConfig>>,
    on_progress: &mut F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64),
{
    let parsed = parse_url(url)?;
    let mut stream = connect_with(&parsed, tls)?;
    send_request(&mut stream, "GET", &parsed, None)?;
    let mut reader = BufReader::with_capacity(64 * 1024, stream);
    let head = read_head(&mut reader)?;
    if head.status >= 400 {
        return Err(EngineError::Http {
            status: head.status,
            message: "download failed".into(),
        });
    }
    let chunked = head
        .get("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);
    let mut file = File::create(dest)?;
    let mut downloaded = 0u64;
    let mut meter = SpeedMeter::new();
    if chunked {
        loop {
            if opts.cancel.load(Ordering::Relaxed) {
                return Err(EngineError::Cancelled);
            }
            let mut line = String::new();
            reader.read_line(&mut line)?;
            let size = u64::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16)
                .map_err(|_| EngineError::Protocol("bad chunk size".into()))?;
            if size == 0 {
                break;
            }
            let mut left = size;
            let mut buf = vec![0u8; 32 * 1024];
            while left > 0 {
                let want = left.min(buf.len() as u64) as usize;
                let n = reader.read(&mut buf[..want])?;
                if n == 0 {
                    return Err(EngineError::Protocol("connection closed in chunk".into()));
                }
                file.write_all(&buf[..n])?;
                left -= n as u64;
                downloaded += n as u64;
            }
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
            on_progress(downloaded, total, meter.sample(downloaded));
        }
    } else {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            if opts.cancel.load(Ordering::Relaxed) {
                return Err(EngineError::Cancelled);
            }
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            downloaded += n as u64;
            on_progress(downloaded, total, meter.sample(downloaded));
        }
    }
    file.flush()?;
    Ok(DownloadOutcome {
        total,
        downloaded,
        segments_used: 1,
        resumable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Answer one HTTP request (HEAD / GET / Range GET) on any stream —
    /// plain TCP for http tests, rustls-wrapped for https tests.
    fn handle_request<S: Read + Write>(stream: S, data: &[u8], range_support: bool) {
        let mut reader = BufReader::new(stream);
        let mut req_line = String::new();
        let _ = reader.read_line(&mut req_line);
        let mut range: Option<(u64, u64)> = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                let v = v.trim();
                if let Some((a, b)) = v.split_once('-') {
                    range = Some((a.parse().unwrap_or(0), b.parse().unwrap_or(0)));
                }
            }
        }
        let stream = reader.get_mut();
        let is_head = req_line.starts_with("HEAD");
        let total = data.len() as u64;
        if range_support {
            if let Some((a, b)) = range {
                let b = b.min(total - 1);
                let body = &data[a as usize..=b as usize];
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {a}-{b}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                if !is_head {
                    let _ = stream.write_all(body);
                }
                let _ = stream.flush();
                return;
            }
        }
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(head.as_bytes());
        if !is_head {
            let _ = stream.write_all(data);
        }
        let _ = stream.flush();
    }

    /// Local Range-capable HTTP server for tests (temp data only).
    fn serve(data: Arc<Vec<u8>>, range_support: bool) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let data = Arc::clone(&data);
                std::thread::spawn(move || handle_request(stream, &data, range_support));
            }
        });
        (format!("http://{addr}/file.bin"), handle)
    }

    /// Local HTTPS server (rcgen self-signed cert for "localhost") plus a
    /// client config trusting exactly that cert — proves segmented Range
    /// over real TLS without touching the network or real roots.
    #[allow(deprecated)] // ring provider, see build_tls_config
    fn serve_https(data: Arc<Vec<u8>>) -> (String, Arc<ClientConfig>) {
        let params = rcgen::CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key).unwrap();
        let cert_der = cert.der().clone();
        let key_der = rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut server_config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert_der.clone()], key_der)
            .unwrap();
        server_config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let server_config = Arc::new(server_config);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let data = Arc::clone(&data);
                let server_config = Arc::clone(&server_config);
                std::thread::spawn(move || {
                    if let Ok(conn) = rustls::ServerConnection::new(server_config) {
                        handle_request(StreamOwned::new(conn, stream), &data, true);
                    }
                });
            }
        });

        let mut roots = RootCertStore::empty();
        roots.add(cert_der).unwrap();
        (
            format!("https://localhost:{port}/file.bin"),
            build_tls_config(roots),
        )
    }

    fn temp_dest(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jdm-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("file.bin")
    }

    #[test]
    fn parse_urls() {
        let u = parse_url("http://example.com:8080/a/b.zip?x=1").unwrap();
        assert_eq!(
            (u.host.as_str(), u.port, u.path.as_str()),
            ("example.com", 8080, "/a/b.zip?x=1")
        );
        assert!(parse_url("ftp://h/f").is_err());
        assert!(parse_url("notaurl").is_err());
    }

    #[test]
    fn segment_plan_covers_exactly() {
        for (total, conn) in [
            (1000u64, 8u32),
            (10_000_000, 8),
            (5, 32),
            (1, 8),
            (3_000_000, 32),
        ] {
            let segs = plan_segments(total, conn);
            assert_eq!(segs.first().unwrap().0, 0);
            assert_eq!(segs.last().unwrap().1, total - 1);
            let sum: u64 = segs.iter().map(|(a, b)| b - a + 1).sum();
            assert_eq!(sum, total);
            assert!(segs.len() <= 32);
        }
        assert!(plan_segments(0, 8).is_empty());
    }

    #[test]
    fn probe_and_segmented_download() {
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let (url, _srv) = serve(Arc::new(data.clone()), true);
        let p = probe(&url).unwrap();
        assert_eq!(p.content_length, Some(data.len() as u64));
        assert!(p.resumable, "206 probe must mark resumable");

        let dest = temp_dest("segmented");
        let _ = std::fs::remove_file(&dest);
        let opts = DownloadOptions {
            connections: 8,
            ..Default::default()
        };
        let mut last = 0u64;
        let out = download(&url, &dest, &opts, |d, _, _| last = d).unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert!(
            out.segments_used > 1,
            "expected parallel segments, got {}",
            out.segments_used
        );
        assert_eq!(last, data.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert!(
            !state_path_for(&dest).exists(),
            "state file removed on completion"
        );
    }

    #[test]
    fn single_stream_when_no_range() {
        let data: Vec<u8> = (0..500_000u32).map(|i| (i % 241) as u8).collect();
        let (url, _srv) = serve(Arc::new(data.clone()), false);
        let p = probe(&url).unwrap();
        assert!(!p.resumable);
        let dest = temp_dest("single");
        let _ = std::fs::remove_file(&dest);
        let out = download(&url, &dest, &DownloadOptions::default(), |_, _, _| {}).unwrap();
        assert_eq!(out.segments_used, 1);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
    }

    #[test]
    fn resume_state_roundtrip_and_resume_download() {
        let data: Vec<u8> = (0..2_000_000u32).map(|i| (i % 239) as u8).collect();
        let (url, _srv) = serve(Arc::new(data.clone()), true);
        let dest = temp_dest("resume");
        // Simulate a partial download: first segment fully written.
        let segs = plan_segments(data.len() as u64, 4);
        {
            let f = File::create(&dest).unwrap();
            f.set_len(data.len() as u64).unwrap();
            let mut f = OpenOptions::new().write(true).open(&dest).unwrap();
            f.seek(SeekFrom::Start(segs[0].0)).unwrap();
            f.write_all(&data[segs[0].0 as usize..=segs[0].1 as usize])
                .unwrap();
        }
        let state = ResumeState {
            url: url.clone(),
            total: data.len() as u64,
            segments: segs
                .iter()
                .enumerate()
                .map(|(i, (a, b))| (*a, *b, if i == 0 { b - a + 1 } else { 0 }))
                .collect(),
        };
        state.save(&state_path_for(&dest)).unwrap();
        let loaded = ResumeState::load(&state_path_for(&dest)).unwrap();
        assert_eq!(loaded, state);
        assert!(!loaded.is_complete());

        let opts = DownloadOptions {
            connections: 4,
            ..Default::default()
        };
        let out = download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
    }

    #[test]
    fn https_url_parsing() {
        let u = parse_url("https://example.com/a/b.zip?x=1").unwrap();
        assert_eq!(
            (u.scheme.as_str(), u.host.as_str(), u.port, u.path.as_str()),
            ("https", "example.com", 443, "/a/b.zip?x=1")
        );
        let u = parse_url("HTTPS://example.com:8443/f").unwrap();
        assert_eq!((u.scheme.as_str(), u.port), ("https", 8443));
        let u = parse_url("https://[::1]/f.bin").unwrap();
        assert_eq!((u.host.as_str(), u.port), ("::1", 443));
        // Redirect resolution keeps https (and can upgrade http -> https).
        let base = parse_url("https://h:8443/dir/file.bin").unwrap();
        assert_eq!(
            resolve_redirect(&base, "/new.bin"),
            "https://h:8443/new.bin"
        );
        assert_eq!(
            resolve_redirect(&base, "https://cdn.example.com/f"),
            "https://cdn.example.com/f"
        );
    }

    #[test]
    fn tls_config_uses_webpki_roots_and_http11_alpn() {
        assert!(
            webpki_roots::TLS_SERVER_ROOTS.len() > 100,
            "Mozilla root list must be populated"
        );
        let config = tls_client_config();
        assert_eq!(config.alpn_protocols, vec![b"http/1.1".to_vec()]);
        assert!(
            Arc::ptr_eq(&config, &tls_client_config()),
            "config is built once and shared"
        );
        assert!(server_name("example.com").is_ok());
        assert!(server_name("127.0.0.1").is_ok(), "IP literal SNI");
        assert!(server_name("::1").is_ok(), "IPv6 literal SNI");
        let err = server_name("bad host").unwrap_err();
        assert!(matches!(err, EngineError::Tls(_)), "{err}");
        assert!(format!("{}", EngineError::Tls("x".into())).contains("TLS"));
    }

    #[test]
    fn https_to_plain_http_server_is_tls_error() {
        // Server answers the ClientHello with plain HTTP: handshake must
        // fail as a Tls error, never fall back to plain http.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                let _ = stream.flush();
            }
        });
        let err = probe(&format!("https://{addr}/file.bin")).unwrap_err();
        assert!(matches!(err, EngineError::Tls(_)), "{err}");
    }

    #[test]
    fn https_untrusted_cert_is_tls_error() {
        // Real TLS server, but production roots do not trust its
        // self-signed cert: verification failure, no silent acceptance.
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let (url, _test_config) = serve_https(Arc::new(data));
        let err = probe(&url).unwrap_err();
        assert!(matches!(err, EngineError::Tls(_)), "{err}");
    }

    #[test]
    fn https_connection_refused_is_io_error() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let err = probe(&format!("https://{addr}/file.bin")).unwrap_err();
        assert!(matches!(err, EngineError::Io(_)), "{err}");
    }

    #[test]
    fn https_probe_and_segmented_download() {
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let (url, config) = serve_https(Arc::new(data.clone()));
        let p = probe_with(&url, Some(&config)).unwrap();
        assert_eq!(p.content_length, Some(data.len() as u64));
        assert!(p.resumable, "206 over TLS must mark resumable");
        assert_eq!(p.final_url, url);

        let dest = temp_dest("https-segmented");
        let _ = std::fs::remove_file(&dest);
        let opts = DownloadOptions {
            connections: 8,
            ..Default::default()
        };
        let mut last = 0u64;
        let out = download_with(&url, &dest, &opts, Some(config), |d, _, _| last = d).unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert!(
            out.segments_used > 1,
            "expected parallel TLS segments, got {}",
            out.segments_used
        );
        assert_eq!(last, data.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert!(
            !state_path_for(&dest).exists(),
            "state file removed on completion"
        );
    }
}

#[cfg(test)]
mod tests2 {
    use super::*;
    use std::net::TcpListener;

    fn one_shot_server(response: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let resp = response.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                    }
                    let _ = stream.write_all(&resp);
                });
            }
        });
        format!("http://{addr}/file.bin")
    }

    #[test]
    fn chunked_single_download() {
        // HEAD probe gets no length -> single stream; GET is chunked.
        // Server replies same to HEAD and GET; body after HEAD is ignored by probe close.
        let body = b"hello jdm chunked world";
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n",
            body.len()
        )
        .into_bytes();
        resp.extend_from_slice(body);
        resp.extend_from_slice(b"\r\n0\r\n\r\n");
        let url = one_shot_server(resp);
        let dest = std::env::temp_dir()
            .join(format!("jdm-chunked-{}", std::process::id()))
            .join("f.bin");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let out = download(&url, &dest, &DownloadOptions::default(), |_, _, _| {}).unwrap();
        assert_eq!(out.downloaded, body.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), body);
    }

    #[test]
    fn http_404_is_error() {
        let url = one_shot_server(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        );
        let err = probe(&url).unwrap_err();
        assert!(
            matches!(err, EngineError::Http { status: 404, .. }),
            "{err}"
        );
        assert!(format!("{err}").contains("404"));
    }

    #[test]
    fn disposition_and_redirect_helpers() {
        assert_eq!(
            file_name_from_disposition("attachment; filename=\"a b.zip\"").as_deref(),
            Some("a b.zip")
        );
        assert_eq!(
            file_name_from_disposition("attachment; filename*=UTF-8''c.zip").as_deref(),
            Some("c.zip")
        );
        assert_eq!(file_name_from_disposition("attachment"), None);
        let base = parse_url("http://h:8080/dir/file.bin").unwrap();
        assert_eq!(resolve_redirect(&base, "http://x/y"), "http://x/y");
        assert_eq!(resolve_redirect(&base, "/new.bin"), "http://h:8080/new.bin");
        assert_eq!(
            resolve_redirect(&base, "//cdn.example.com/f"),
            "http://cdn.example.com/f"
        );
    }

    #[test]
    fn speed_meter_and_state_corrupt() {
        let mut m = SpeedMeter::default();
        assert_eq!(m.current(), 0.0);
        let _ = m.sample(1000);
        let p = std::env::temp_dir().join(format!("jdm-corrupt-{}.jdmstate", std::process::id()));
        std::fs::write(&p, "garbage\n").unwrap();
        assert!(ResumeState::load(&p).is_none());
        assert!(ResumeState::load(Path::new("/nonexistent/x.jdmstate")).is_none());
        let complete = ResumeState {
            url: "http://h/f".into(),
            total: 10,
            segments: vec![(0, 9, 10)],
        };
        assert!(complete.is_complete());
        assert_eq!(complete.downloaded(), 10);
    }

    #[test]
    fn error_display_and_ipv6_url() {
        assert!(format!("{}", EngineError::Cancelled).contains("cancelled"));
        assert!(format!("{}", EngineError::InvalidUrl("x".into())).contains("invalid"));
        assert!(format!("{}", EngineError::Protocol("p".into())).contains("protocol"));
        let u = parse_url("http://[::1]:9000/f.bin").unwrap();
        assert_eq!((u.host.as_str(), u.port), ("::1", 9000));
        assert!(parse_url("http://:80/f").is_err());
    }
}
