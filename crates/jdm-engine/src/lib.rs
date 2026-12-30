//! JDM download engine (Phase 3: HTTP/2, HLS/DASH, proxy, auth, limits).
//!
//! Own clean-room code, low dependency:
//! - Probe: GET `Range: bytes=0-0` (signed video CDNs often 403 HEAD).
//!   Range support is the main split condition (study-33..41 evidence).
//! - Segmented parallel download: each worker thread owns a connection
//!   and a file handle, seeks to its segment offset and writes directly
//!   (sparse/direct offset write — no end-of-download assembly).
//! - `http://` plain and `https://` via rustls (TLS 1.3, 1.2 fallback,
//!   ring provider, Mozilla roots from webpki-roots, SNI + certificate
//!   verification always on). ALPN offers `h2` then `http/1.1`; when the
//!   server picks `h2` our own minimal HTTP/2 client speaks it (see
//!   `http2` module for its honest limits: one request per connection,
//!   no multiplexing/push), otherwise plain HTTP/1.1. Plain `http://`
//!   stays 1.1 unless `http2_prior_knowledge` (h2c) is explicitly set.
//! - HLS (m3u8) and DASH (MPD) segment downloads: see `media` module.
//! - Proxy: HTTP proxy (absolute-form for http, CONNECT tunnel for
//!   https) and SOCKS5 (domain or IP target, optional user/pass).
//!   With `use_system_proxy`, the proxy is resolved per target URL
//!   from the environment (`HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`,
//!   `NO_PROXY` bypass) and, on Windows, the WinINET registry
//!   settings — see `sysproxy` module. An explicit `proxy` wins.
//! - Auth: URL userinfo or options username/password; Basic sent
//!   pre-emptively, Digest (MD5 / MD5-sess, qop=auth) answered on a 401
//!   challenge. Credentials are only sent to their origin.
//! - Speed limit: shared token-bucket [`RateLimiter`] applied to
//!   single-stream, segmented, HLS and DASH downloads alike.
//! - Resume state file `<file>.jdmstate` (own simple text format).
//! - Speed calculation with exponential smoothing.
//!
//! Honest limits: HTTP/3 is a later phase. Certificate errors are hard
//! failures, never a silent downgrade. Digest algorithms other than MD5
//! (e.g. SHA-256) and `qop=auth-int` are not supported — a 401 from such
//! a server is reported as-is.

mod http2;
mod media;
mod sysproxy;

pub use media::{
    download_dash, download_dash_ex, download_hls, download_hls_ex, parse_dash, parse_hls,
    DashManifest, DashSegment, DashSegmentBase, HlsKey, HlsPlaylist, HlsSegment, HlsVariant,
};
pub use sysproxy::system_proxy_for;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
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
    pub path: String, // path + query, fragment stripped
    /// URL userinfo (`http://user:pass@host/…`), percent-decoded.
    pub username: Option<String>,
    pub password: Option<String>,
}

impl ParsedUrl {
    /// `host:port` (bracketed for IPv6) — Host header / :authority.
    pub fn authority(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
    /// Authority without the scheme's default port (URL form).
    pub fn authority_omit_default(&self) -> String {
        let default_port = if self.scheme == "https" { 443 } else { 80 };
        if self.port == default_port {
            if self.host.contains(':') {
                format!("[{}]", self.host)
            } else {
                self.host.clone()
            }
        } else {
            self.authority()
        }
    }
    fn origin(&self) -> (String, String, u16) {
        (
            self.scheme.clone(),
            self.host.to_ascii_lowercase(),
            self.port,
        )
    }
}

/// Percent-decode (`%XX`); invalid sequences stay literal. `+` is kept
/// as-is (userinfo/path are not form-encoded).
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && (bytes[i + 1] as char).is_ascii_hexdigit()
            && (bytes[i + 2] as char).is_ascii_hexdigit()
        {
            let v = u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'%');
            out.push(v);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Split `user:pass@host:port` authority into (userinfo, host, port).
fn parse_authority(
    authority: &str,
    default_port: u16,
    whole: &str,
) -> Result<(Option<String>, Option<String>, String, u16)> {
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };
    let (username, password) = match userinfo {
        Some(u) => match u.split_once(':') {
            Some((name, pass)) => (Some(percent_decode(name)), Some(percent_decode(pass))),
            None => (Some(percent_decode(u)), None),
        },
        None => (None, None),
    };
    let (host, port) = if let Some(stripped) = hostport.strip_prefix('[') {
        let (h, tail) = stripped
            .split_once(']')
            .ok_or_else(|| EngineError::InvalidUrl(whole.to_string()))?;
        let port = tail
            .strip_prefix(':')
            .map(|p| p.parse::<u16>())
            .transpose()
            .map_err(|_| EngineError::InvalidUrl(whole.to_string()))?;
        (h.to_string(), port)
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
        (
            h.to_string(),
            Some(
                p.parse::<u16>()
                    .map_err(|_| EngineError::InvalidUrl(whole.to_string()))?,
            ),
        )
    } else {
        (hostport.to_string(), None)
    };
    if host.is_empty() {
        return Err(EngineError::InvalidUrl(whole.to_string()));
    }
    Ok((username, password, host, port.unwrap_or(default_port)))
}

pub fn parse_url(url: &str) -> Result<ParsedUrl> {
    // SEC-01: CR/LF (and other control characters) in a URL would end
    // up in the HTTP/1.1 request line or headers — reject them before
    // anything is parsed (request-line/header injection).
    if url.chars().any(|c| c.is_control()) {
        return Err(EngineError::InvalidUrl(url.to_string()));
    }
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| EngineError::InvalidUrl(url.to_string()))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(EngineError::UnsupportedScheme(scheme));
    }
    let rest = rest.split('#').next().unwrap_or(rest);
    let (authority, path) = match rest.find(['/', '?']) {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], rest[i..].to_string()),
        Some(i) => (&rest[..i], format!("/{}", &rest[i..])),
        None => (rest, "/".to_string()),
    };
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (username, password, host, port) = parse_authority(authority, default_port, url)?;
    Ok(ParsedUrl {
        scheme,
        host,
        port,
        path,
        username,
        password,
    })
}

/// Resolve `rel` against `base` (redirect Location, HLS/DASH segment
/// URIs): absolute, scheme-relative `//host`, root-relative `/path`,
/// query-only `?q`, and relative paths with `.`/`..` normalization.
pub(crate) fn resolve_url(base: &ParsedUrl, rel: &str) -> String {
    let rel = rel.trim().split('#').next().unwrap_or("");
    if rel.contains("://") {
        return rel.to_string();
    }
    if let Some(rest) = rel.strip_prefix("//") {
        return format!("{}://{}", base.scheme, rest);
    }
    let origin = format!("{}://{}", base.scheme, base.authority_omit_default());
    if rel.is_empty() {
        return format!("{origin}{}", base.path);
    }
    if let Some(q) = rel.strip_prefix('?') {
        let path = base.path.split('?').next().unwrap_or("/");
        return format!("{origin}{path}?{q}");
    }
    let (rel_path, query) = match rel.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rel, None),
    };
    let joined = if rel_path.starts_with('/') {
        rel_path.to_string()
    } else {
        let base_path = base.path.split('?').next().unwrap_or("/");
        let dir = base_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        format!("{dir}/{rel_path}")
    };
    // Dot-segment normalization.
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let mut out = format!("{origin}/{}", parts.join("/"));
    if joined.ends_with('/') && !out.ends_with('/') {
        out.push('/');
    }
    if let Some(q) = query {
        out.push('?');
        out.push_str(q);
    }
    out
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
    /// True when the probe response arrived over HTTP/2.
    pub http2: bool,
    /// SEC-02: ETag or Last-Modified of the current remote file. When
    /// a later probe sees a different value, the remote file changed —
    /// a saved resume state for the old bytes must not be reused.
    pub validator: Option<String>,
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
/// TCP for `https://` (possibly through a proxy tunnel either way).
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

/// Build a client config trusting `roots`. ALPN offers `h2` first, then
/// `http/1.1`: a server that picks h2 gets our HTTP/2 client, any other
/// server falls back to HTTP/1.1 on the same connection.
// ring has no post-quantum key exchange yet (rustls deprecates its
// provider for that reason); ring is still our choice — small, no
// aws-lc-rs C/nasm build on Windows. Revisit for PQ later.
#[allow(deprecated)]
fn build_tls_config(roots: RootCertStore) -> Arc<ClientConfig> {
    build_tls_config_alpn(roots, true)
}

#[allow(deprecated)]
fn build_tls_config_alpn(roots: RootCertStore, offer_h2: bool) -> Arc<ClientConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring provider supports TLS 1.2/1.3")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = if offer_h2 {
        vec![b"h2".to_vec(), b"http/1.1".to_vec()]
    } else {
        vec![b"http/1.1".to_vec()]
    };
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

/// Same roots, ALPN `http/1.1` only — for `prefer_http2 = false`.
fn tls_client_config_http11() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            };
            build_tls_config_alpn(roots, false)
        })
        .clone()
}

/// SNI / certificate name for `host` (DNS name or IP literal).
fn server_name(host: &str) -> Result<ServerName<'static>> {
    ServerName::try_from(host.to_string())
        .map_err(|_| EngineError::Tls(format!("invalid TLS server name: {host}")))
}

// ------------------------------------------------------------ options

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyKind {
    /// HTTP proxy: absolute-form for http targets, CONNECT for https.
    Http,
    /// SOCKS5 (RFC 1928) with optional username/password (RFC 1929).
    Socks5,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ProxyConfig {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}
impl std::fmt::Debug for ProxyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the proxy password.
        f.debug_struct("ProxyConfig")
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish()
    }
}
impl ProxyConfig {
    /// Parse `http://[user:pass@]host[:port]` or
    /// `socks5://[user:pass@]host[:port]` (default ports 8080 / 1080).
    pub fn parse(url: &str) -> Result<ProxyConfig> {
        let (scheme, rest) = url
            .split_once("://")
            .ok_or_else(|| EngineError::InvalidUrl(url.to_string()))?;
        let (kind, default_port) = match scheme.to_ascii_lowercase().as_str() {
            "http" => (ProxyKind::Http, 8080),
            "socks5" | "socks5h" => (ProxyKind::Socks5, 1080),
            other => return Err(EngineError::UnsupportedScheme(other.to_string())),
        };
        let authority = rest.split('/').next().unwrap_or(rest);
        let (username, password, host, port) = parse_authority(authority, default_port, url)?;
        Ok(ProxyConfig {
            kind,
            host,
            port,
            username,
            password,
        })
    }
}

/// Shared token-bucket speed limiter. One instance can be shared by
/// every segment worker and even across downloads (`Arc`), so the cap
/// is global, not per-connection. Rate 0 / `None` means unlimited.
/// Bytes are charged after each read and the caller sleeps off any
/// debt, which paces the aggregate throughput to the configured rate
/// (initial burst = one second of rate).
pub struct RateLimiter {
    state: Mutex<LimiterState>,
}
struct LimiterState {
    rate_bps: u64,
    tokens: f64,
    last: Instant,
}
impl std::fmt::Debug for RateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RateLimiter({} B/s)", self.rate_bps())
    }
}
impl RateLimiter {
    pub fn new(rate_bps: u64) -> Arc<RateLimiter> {
        Arc::new(RateLimiter {
            state: Mutex::new(LimiterState {
                rate_bps,
                tokens: rate_bps as f64,
                last: Instant::now(),
            }),
        })
    }
    pub fn rate_bps(&self) -> u64 {
        self.state.lock().map(|s| s.rate_bps).unwrap_or(0)
    }
    /// Change the cap live (0 = unlimited).
    pub fn set_rate_bps(&self, rate_bps: u64) {
        if let Ok(mut s) = self.state.lock() {
            s.rate_bps = rate_bps;
            s.tokens = s.tokens.min(rate_bps as f64);
            s.last = Instant::now();
        }
    }
    /// Charge `n` downloaded bytes; sleep (checking `cancel`) until the
    /// bucket can pay. No-op when unlimited.
    pub(crate) fn acquire(&self, n: u64, cancel: &AtomicBool) -> Result<()> {
        let wait = {
            let mut s = self
                .state
                .lock()
                .map_err(|_| EngineError::Protocol("limiter poisoned".into()))?;
            if s.rate_bps == 0 {
                return Ok(());
            }
            let now = Instant::now();
            let elapsed = now.duration_since(s.last).as_secs_f64();
            s.last = now;
            s.tokens = (s.tokens + elapsed * s.rate_bps as f64).min(s.rate_bps as f64);
            s.tokens -= n as f64;
            if s.tokens >= 0.0 {
                return Ok(());
            }
            Duration::from_secs_f64(-s.tokens / s.rate_bps as f64)
        };
        let deadline = Instant::now() + wait;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(EngineError::Cancelled);
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(());
            }
            std::thread::sleep((deadline - now).min(Duration::from_millis(25)));
        }
    }
}

pub struct DownloadOptions {
    pub connections: u32,
    pub cancel: Arc<AtomicBool>,
    /// HTTP or SOCKS5 proxy for every connection (probe included).
    /// Takes precedence over `use_system_proxy`.
    pub proxy: Option<ProxyConfig>,
    /// Resolve the proxy per target URL from the system settings
    /// (environment variables, plus WinINET registry on Windows;
    /// see [`system_proxy_for`]). Default false: direct connection
    /// unless `proxy` is set — existing callers are unaffected.
    pub use_system_proxy: bool,
    /// Origin credentials; override URL userinfo when set.
    pub username: Option<String>,
    pub password: Option<String>,
    /// Referer header for every request of this download (browser
    /// capture). Values containing control characters are ignored —
    /// they can never come from our own extension.
    pub referer: Option<String>,
    /// SEC-12: per-request User-Agent override (Options ▸ Connection).
    /// Falls back to the JDM default when unset.
    pub user_agent: Option<String>,
    /// Browser-captured request headers (cookie/origin/referer/user-agent).
    /// Values are allow-listed and bound to the first download origin in
    /// `Ctx`, so cookies never leak to an unrelated redirect/segment host.
    pub extra_headers: Vec<(String, String)>,
    /// Global speed cap in bytes/sec (`None` or `Some(0)` = unlimited).
    /// Ignored when `limiter` is set.
    pub speed_limit_bps: Option<u64>,
    /// Shared limiter instance (share one `Arc` across downloads for a
    /// truly global cap; takes precedence over `speed_limit_bps`).
    pub limiter: Option<Arc<RateLimiter>>,
    /// Offer `h2` in ALPN for https (default true; server may still
    /// pick `http/1.1`, which we then speak).
    pub prefer_http2: bool,
    /// Speak HTTP/2 with prior knowledge (h2c) on plain `http://`
    /// instead of HTTP/1.1. Default false — most plain servers are 1.1.
    pub http2_prior_knowledge: bool,
    /// HLS/DASH variant cap: pick the best variant at or below this
    /// bandwidth (bits/sec); `None` = highest available.
    pub max_bandwidth_bps: Option<u64>,
}
impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            connections: jdm_core::DEFAULT_CONNECTIONS,
            cancel: Arc::new(AtomicBool::new(false)),
            proxy: None,
            use_system_proxy: false,
            username: None,
            password: None,
            referer: None,
            user_agent: None,
            extra_headers: Vec::new(),
            speed_limit_bps: None,
            limiter: None,
            prefer_http2: true,
            http2_prior_knowledge: false,
            max_bandwidth_bps: None,
        }
    }
}

/// Per-download client context derived from options: proxy, credentials
/// bound to their origin, shared limiter, TLS override for tests.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub proxy: Option<ProxyConfig>,
    pub use_system_proxy: bool,
    pub username: Option<String>,
    pub password: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub extra_headers: Vec<(String, String)>,
    header_origin: Option<(String, String, u16)>,
    /// SEC-02 defense in depth: If-Range for segmented resumes.
    pub(crate) if_range: Option<String>,
    auth_origin: Option<(String, String, u16)>,
    pub limiter: Option<Arc<RateLimiter>>,
    pub cancel: Arc<AtomicBool>,
    pub prefer_http2: bool,
    pub http2_prior_knowledge: bool,
    pub max_bandwidth_bps: Option<u64>,
    tls: Option<Arc<ClientConfig>>,
}

impl Ctx {
    pub(crate) fn from_options(opts: &DownloadOptions, tls: Option<Arc<ClientConfig>>) -> Ctx {
        let limiter = opts.limiter.clone().or_else(|| {
            opts.speed_limit_bps
                .filter(|r| *r > 0)
                .map(RateLimiter::new)
        });
        Ctx {
            proxy: opts.proxy.clone(),
            use_system_proxy: opts.use_system_proxy,
            username: opts.username.clone(),
            password: opts.password.clone(),
            referer: opts.referer.clone(),
            user_agent: opts.user_agent.clone(),
            extra_headers: opts.extra_headers.clone(),
            header_origin: None,
            if_range: None,
            auth_origin: None,
            limiter,
            cancel: Arc::clone(&opts.cancel),
            prefer_http2: opts.prefer_http2,
            http2_prior_knowledge: opts.http2_prior_knowledge,
            max_bandwidth_bps: opts.max_bandwidth_bps,
            tls,
        }
    }

    /// Bind credentials to the first URL they belong to: options
    /// credentials belong to the download's first origin, URL userinfo
    /// is adopted when options carry none. Later requests to a
    /// different origin (redirect / CDN segment host) send no
    /// Authorization — credentials never leak cross-origin.
    pub(crate) fn bind_credentials(&mut self, url: &ParsedUrl) {
        if self.header_origin.is_none() && !self.extra_headers.is_empty() {
            self.header_origin = Some(url.origin());
        }
        if self.username.is_none() {
            if let Some(u) = &url.username {
                self.username = Some(u.clone());
                self.password = url.password.clone();
                self.auth_origin = Some(url.origin());
                return;
            }
        }
        if self.username.is_some() && self.auth_origin.is_none() {
            self.auth_origin = Some(url.origin());
        }
    }

    fn credentials_for(&self, url: &ParsedUrl) -> Option<(&str, &str)> {
        let user = self.username.as_deref()?;
        if let Some(origin) = &self.auth_origin {
            if *origin != url.origin() {
                return None;
            }
        }
        Some((user, self.password.as_deref().unwrap_or("")))
    }

    /// Proxy for one target URL: the explicit proxy when set, else
    /// the per-URL system resolution when enabled (scheme and
    /// bypass lists differ per redirect/segment host, so this is
    /// resolved per connection, not once per download).
    pub(crate) fn proxy_for(&self, url: &ParsedUrl) -> Option<ProxyConfig> {
        if let Some(proxy) = &self.proxy {
            return Some(proxy.clone());
        }
        if self.use_system_proxy {
            return sysproxy::system_proxy_for_parsed(url);
        }
        None
    }

    pub(crate) fn throttle(&self, n: u64) -> Result<()> {
        match &self.limiter {
            Some(l) => l.acquire(n, &self.cancel),
            None => Ok(()),
        }
    }
}

// ------------------------------------------------------------ auth

pub(crate) fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0] as u32,
            *chunk.get(1).unwrap_or(&0) as u32,
            *chunk.get(2).unwrap_or(&0) as u32,
        ];
        let n = (b[0] << 16) | (b[1] << 8) | b[2];
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn basic_auth_header(user: &str, pass: &str) -> String {
    format!(
        "Basic {}",
        base64_encode(format!("{user}:{pass}").as_bytes())
    )
}

/// Own MD5 (RFC 1321) — only for Digest auth, no new dependency.
pub(crate) fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            *word = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(tmp.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = String::with_capacity(32);
    for word in [a0, b0, c0, d0] {
        for byte in word.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

#[derive(Debug, Default)]
struct DigestChallenge {
    realm: String,
    nonce: String,
    qop: Option<String>,
    algorithm: Option<String>,
    opaque: Option<String>,
}

/// Parse `Digest realm="…", nonce="…", qop="auth", …` (quoted commas
/// respected). Returns None for non-Digest challenges.
fn parse_digest_challenge(value: &str) -> Option<DigestChallenge> {
    let rest = value.trim().strip_prefix("Digest ")?;
    let mut ch = DigestChallenge::default();
    let mut chars = rest.chars().peekable();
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
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        val.push(n);
                    }
                } else if c == '"' {
                    break;
                } else {
                    val.push(c);
                }
            }
        } else {
            while matches!(chars.peek(), Some(c) if *c != ',') {
                val.push(chars.next().unwrap());
            }
            val = val.trim().to_string();
        }
        match key.trim().to_ascii_lowercase().as_str() {
            "realm" => ch.realm = val,
            "nonce" => ch.nonce = val,
            "qop" => ch.qop = Some(val),
            "algorithm" => ch.algorithm = Some(val),
            "opaque" => ch.opaque = Some(val),
            _ => {}
        }
        if chars.peek().is_none() {
            break;
        }
    }
    if ch.nonce.is_empty() {
        None
    } else {
        Some(ch)
    }
}

fn digest_response(
    user: &str,
    pass: &str,
    method: &str,
    uri: &str,
    ch: &DigestChallenge,
    cnonce: &str,
    nc: &str,
) -> Option<String> {
    let algorithm = ch.algorithm.as_deref().unwrap_or("MD5");
    let ha1 = if algorithm.eq_ignore_ascii_case("MD5") {
        md5_hex(format!("{user}:{}:{pass}", ch.realm).as_bytes())
    } else if algorithm.eq_ignore_ascii_case("MD5-sess") {
        let inner = md5_hex(format!("{user}:{}:{pass}", ch.realm).as_bytes());
        md5_hex(format!("{inner}:{}:{cnonce}", ch.nonce).as_bytes())
    } else {
        return None; // SHA-256 etc.: honestly unsupported
    };
    let ha2 = md5_hex(format!("{method}:{uri}").as_bytes());
    let qop_auth = match &ch.qop {
        None => false,
        Some(q) if q.split(',').any(|p| p.trim() == "auth") => true,
        Some(_) => return None, // auth-int only: unsupported (no body)
    };
    let response = if qop_auth {
        md5_hex(format!("{ha1}:{}:{nc}:{cnonce}:auth:{ha2}", ch.nonce).as_bytes())
    } else {
        md5_hex(format!("{ha1}:{}:{ha2}", ch.nonce).as_bytes())
    };
    let mut header = format!(
        "Digest username=\"{user}\", realm=\"{}\", nonce=\"{}\", uri=\"{uri}\", response=\"{response}\"",
        ch.realm, ch.nonce
    );
    if qop_auth {
        header.push_str(&format!(", qop=auth, nc={nc}, cnonce=\"{cnonce}\""));
    }
    if let Some(opaque) = &ch.opaque {
        header.push_str(&format!(", opaque=\"{opaque}\""));
    }
    if ch.algorithm.is_some() {
        header.push_str(&format!(", algorithm={algorithm}"));
    }
    Some(header)
}

fn make_cnonce() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let seed = format!(
        "{}-{}-{}",
        std::process::id(),
        n,
        Instant::now().elapsed().as_nanos()
    );
    md5_hex(seed.as_bytes())[..16].to_string()
}

// ------------------------------------------------------------ transport

fn tcp_connect(host: &str, port: u16) -> Result<TcpStream> {
    let stream = TcpStream::connect((host, port))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// Read an HTTP response head byte-by-byte (no over-read past the head,
/// which matters before a CONNECT tunnel / TLS starts on the socket).
fn read_head_unbuffered(stream: &mut TcpStream) -> Result<ResponseHead> {
    let mut raw = Vec::new();
    let mut byte = [0u8; 1];
    while !raw.ends_with(b"\r\n\r\n") && !raw.ends_with(b"\n\n") {
        let n = stream.read(&mut byte)?;
        if n == 0 {
            return Err(EngineError::Protocol(
                "connection closed before response head".into(),
            ));
        }
        raw.push(byte[0]);
        if raw.len() > 64 * 1024 {
            return Err(EngineError::Protocol("response head too large".into()));
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let mut lines = text.lines();
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| EngineError::Protocol(format!("bad status line: {status_line}")))?;
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        })
        .collect();
    Ok(ResponseHead { status, headers })
}

fn proxy_auth_value(proxy: &ProxyConfig) -> Option<String> {
    proxy
        .username
        .as_ref()
        .map(|u| basic_auth_header(u, proxy.password.as_deref().unwrap_or("")))
}

/// Open a TCP stream to the target, through the proxy when configured
/// (explicit, or system-resolved for this URL). For an HTTP proxy +
/// plain http target there is no tunnel: the returned stream goes to
/// the proxy and the request must use absolute-form — signalled by
/// returning that proxy as the second value (also needed for its
/// `Proxy-Authorization` header).
fn connect_tcp(ctx: &Ctx, url: &ParsedUrl) -> Result<(TcpStream, Option<ProxyConfig>)> {
    match ctx.proxy_for(url) {
        None => Ok((tcp_connect(&url.host, url.port)?, None)),
        Some(proxy) => match proxy.kind {
            ProxyKind::Http => {
                let mut stream = tcp_connect(&proxy.host, proxy.port)?;
                if url.scheme == "http" {
                    return Ok((stream, Some(proxy)));
                }
                // CONNECT tunnel, then TLS inside it.
                let authority = url.authority();
                let mut req = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
                if let Some(auth) = proxy_auth_value(&proxy) {
                    req.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
                }
                req.push_str("\r\n");
                stream.write_all(req.as_bytes())?;
                stream.flush()?;
                let head = read_head_unbuffered(&mut stream)?;
                if !(200..300).contains(&head.status) {
                    return Err(EngineError::Http {
                        status: head.status,
                        message: "proxy CONNECT refused".into(),
                    });
                }
                Ok((stream, None))
            }
            ProxyKind::Socks5 => {
                let mut stream = tcp_connect(&proxy.host, proxy.port)?;
                socks5_connect(&mut stream, &proxy, url)?;
                Ok((stream, None))
            }
        },
    }
}

/// SOCKS5 greeting + optional user/pass + CONNECT (RFC 1928/1929).
/// Hostnames are sent as domain names (proxy resolves DNS).
fn socks5_connect(stream: &mut TcpStream, proxy: &ProxyConfig, url: &ParsedUrl) -> Result<()> {
    let has_auth = proxy.username.is_some();
    let greeting: &[u8] = if has_auth {
        &[0x05, 0x02, 0x00, 0x02]
    } else {
        &[0x05, 0x01, 0x00]
    };
    stream.write_all(greeting)?;
    let mut reply = [0u8; 2];
    stream.read_exact(&mut reply)?;
    if reply[0] != 0x05 {
        return Err(EngineError::Protocol("socks5: bad version in reply".into()));
    }
    match reply[1] {
        0x00 => {}
        0x02 => {
            let user = proxy.username.as_deref().unwrap_or("");
            let pass = proxy.password.as_deref().unwrap_or("");
            if user.len() > 255 || pass.len() > 255 {
                return Err(EngineError::Protocol("socks5: credentials too long".into()));
            }
            let mut auth = vec![0x01, user.len() as u8];
            auth.extend_from_slice(user.as_bytes());
            auth.push(pass.len() as u8);
            auth.extend_from_slice(pass.as_bytes());
            stream.write_all(&auth)?;
            let mut auth_reply = [0u8; 2];
            stream.read_exact(&mut auth_reply)?;
            if auth_reply[1] != 0x00 {
                return Err(EngineError::Http {
                    status: 407,
                    message: "socks5 authentication failed".into(),
                });
            }
        }
        0xff => {
            return Err(EngineError::Protocol(
                "socks5: no acceptable authentication method".into(),
            ))
        }
        other => {
            return Err(EngineError::Protocol(format!(
                "socks5: unexpected auth method {other}"
            )))
        }
    }
    let mut req = vec![0x05, 0x01, 0x00];
    match url.host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            req.push(0x01);
            req.extend_from_slice(&ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            req.push(0x04);
            req.extend_from_slice(&ip.octets());
        }
        Err(_) => {
            if url.host.len() > 255 {
                return Err(EngineError::Protocol("socks5: host name too long".into()));
            }
            req.push(0x03);
            req.push(url.host.len() as u8);
            req.extend_from_slice(url.host.as_bytes());
        }
    }
    req.extend_from_slice(&url.port.to_be_bytes());
    stream.write_all(&req)?;
    stream.flush()?;
    let mut head = [0u8; 4];
    stream.read_exact(&mut head)?;
    if head[0] != 0x05 {
        return Err(EngineError::Protocol("socks5: bad reply version".into()));
    }
    if head[1] != 0x00 {
        return Err(EngineError::Protocol(format!(
            "socks5: connect failed (reply code {})",
            head[1]
        )));
    }
    // Skip bound address + port.
    let addr_len = match head[3] {
        0x01 => 4,
        0x04 => 16,
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len)?;
            len[0] as usize
        }
        other => {
            return Err(EngineError::Protocol(format!(
                "socks5: bad address type {other}"
            )))
        }
    };
    let mut skip = vec![0u8; addr_len + 2];
    stream.read_exact(&mut skip)?;
    Ok(())
}

/// Wrap a connected TCP stream in TLS when the scheme is https.
/// Returns the connection and whether ALPN negotiated `h2`.
fn maybe_tls(ctx: &Ctx, url: &ParsedUrl, stream: TcpStream) -> Result<(Conn, bool)> {
    if url.scheme != "https" {
        return Ok((Conn::Plain(stream), false));
    }
    let config = match &ctx.tls {
        Some(c) => Arc::clone(c),
        None if ctx.prefer_http2 => tls_client_config(),
        None => tls_client_config_http11(),
    };
    let mut conn = ClientConnection::new(config, server_name(&url.host)?)
        .map_err(|e| EngineError::Tls(e.to_string()))?;
    // Handshake eagerly so certificate/protocol failures surface here as
    // Tls errors, not later as confusing mid-download I/O errors.
    let mut stream = stream;
    while conn.is_handshaking() {
        conn.complete_io(&mut stream)
            .map_err(|e| EngineError::Tls(e.to_string()))?;
    }
    let h2 = conn.alpn_protocol() == Some(b"h2".as_slice());
    Ok((Conn::Tls(Box::new(StreamOwned::new(conn, stream))), h2))
}

// ------------------------------------------------------------ request

/// Response body reader: HTTP/1.1 (chunked decoded transparently,
/// content-length bounded) or HTTP/2 DATA frames.
pub(crate) enum Body {
    Http11 {
        reader: BufReader<Conn>,
        chunked: bool,
        remaining: Option<u64>,
        chunk_left: u64,
        done: bool,
    },
    Http2(Box<http2::H2Body<Conn>>),
}

impl Read for Body {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Body::Http2(body) => body.read(buf),
            Body::Http11 {
                reader,
                chunked,
                remaining,
                chunk_left,
                done,
            } => {
                if *done || buf.is_empty() {
                    return Ok(0);
                }
                if *chunked {
                    {
                        if *chunk_left == 0 {
                            let mut line = String::new();
                            if reader.read_line(&mut line)? == 0 {
                                *done = true;
                                return Ok(0);
                            }
                            let size = u64::from_str_radix(
                                line.trim().split(';').next().unwrap_or("0"),
                                16,
                            )
                            .map_err(|_| {
                                io::Error::new(io::ErrorKind::InvalidData, "bad chunk size")
                            })?;
                            if size == 0 {
                                // Trailer part ends with a blank line;
                                // we close anyway, no need to drain.
                                *done = true;
                                return Ok(0);
                            }
                            *chunk_left = size;
                        }
                        let want = (*chunk_left).min(buf.len() as u64) as usize;
                        let n = reader.read(&mut buf[..want])?;
                        if n == 0 {
                            *done = true;
                            return Err(io::Error::new(
                                io::ErrorKind::UnexpectedEof,
                                "connection closed in chunk",
                            ));
                        }
                        *chunk_left -= n as u64;
                        if *chunk_left == 0 {
                            let mut crlf = [0u8; 2];
                            let _ = reader.read_exact(&mut crlf);
                        }
                        return Ok(n);
                    }
                }
                let want = match remaining {
                    Some(0) => {
                        *done = true;
                        return Ok(0);
                    }
                    Some(r) => (*r).min(buf.len() as u64) as usize,
                    None => buf.len(),
                };
                let n = reader.read(&mut buf[..want])?;
                if let Some(r) = remaining {
                    *r -= n as u64;
                }
                if n == 0 {
                    *done = true;
                }
                Ok(n)
            }
        }
    }
}

pub(crate) struct Response {
    pub head: ResponseHead,
    pub body: Body,
    pub http2: bool,
}

/// One request attempt (no redirect/digest handling).
fn request_once(
    ctx: &Ctx,
    method: &str,
    url: &ParsedUrl,
    range: Option<(u64, Option<u64>)>,
    authorization: Option<&str>,
) -> Result<Response> {
    let (stream, plain_http_proxy) = connect_tcp(ctx, url)?;
    let via_http_proxy_plain = plain_http_proxy.is_some();
    let (mut conn, alpn_h2) = maybe_tls(ctx, url, stream)?;
    let use_h2 =
        alpn_h2 || (url.scheme == "http" && ctx.http2_prior_knowledge && !via_http_proxy_plain);
    let mut extra: Vec<(String, String)> = vec![
        (
            "user-agent".into(),
            ctx.user_agent
                .clone()
                .unwrap_or_else(|| "JDM/0.2 (Jubayer Download Manager)".into()),
        ),
        ("accept".into(), "*/*".into()),
    ];
    if let Some(referer) = &ctx.referer {
        if !referer.chars().any(|c| c.is_control()) && referer.len() <= 8192 {
            extra.push(("referer".into(), referer.clone()));
        }
    }
    if ctx
        .header_origin
        .as_ref()
        .is_none_or(|o| *o == url.origin())
    {
        for (name, value) in &ctx.extra_headers {
            let name = name.to_ascii_lowercase();
            if !matches!(
                name.as_str(),
                "cookie" | "origin" | "referer" | "user-agent"
            ) || value.is_empty()
                || value.len() > 8192
                || value.chars().any(|c| c.is_control())
                || extra.iter().any(|(n, _)| n == &name)
            {
                continue;
            }
            extra.push((name, value.clone()));
        }
    }
    if !ctx.extra_headers.is_empty() {
        // Captured browser download: present like the browser fetch
        // that produced the signed URL (video CDNs 403 bare clients).
        for (n, v) in [
            ("accept-language", "en-US,en;q=0.9"),
            ("sec-fetch-dest", "empty"),
            ("sec-fetch-mode", "cors"),
            ("sec-fetch-site", "cross-site"),
        ] {
            extra.push((n.into(), v.into()));
        }
    }
    if let Some((a, b)) = range {
        // Closed range `bytes=a-b`, or open-ended `bytes=a-` (to EOF)
        // when the end is unknown (DASH SegmentBase media tail).
        let value = match b {
            Some(b) => format!("bytes={a}-{b}"),
            None => format!("bytes={a}-"),
        };
        extra.push(("range".into(), value));
        // SEC-02: pin this range to the validated remote file; a
        // changed server answers 200 and the worker refuses it.
        if let Some(v) = &ctx.if_range {
            extra.push(("if-range".into(), v.clone()));
        }
    }
    if let Some(auth) = authorization {
        extra.push(("authorization".into(), auth.to_string()));
    }
    if use_h2 {
        let (status, headers, body) = http2::request(
            conn,
            method,
            &url.scheme,
            &url.authority(),
            &url.path,
            &extra,
        )?;
        return Ok(Response {
            head: ResponseHead { status, headers },
            body: Body::Http2(Box::new(body)),
            http2: true,
        });
    }
    // HTTP/1.1. Absolute-form when speaking to an HTTP proxy for a
    // plain-http target; origin-form otherwise.
    let target = if via_http_proxy_plain {
        format!(
            "{}://{}{}",
            url.scheme,
            url.authority_omit_default(),
            url.path
        )
    } else {
        url.path.clone()
    };
    let mut req = format!(
        "{method} {target} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        url.authority()
    );
    for (name, value) in &extra {
        // Header names from our own list are lowercase; capitalize the
        // first letter for conventional 1.1 presentation.
        let mut chars = name.chars();
        let pretty = match chars.next() {
            Some(c) => c.to_ascii_uppercase().to_string() + chars.as_str(),
            None => name.clone(),
        };
        req.push_str(&format!("{pretty}: {value}\r\n"));
    }
    if let Some(proxy) = &plain_http_proxy {
        if let Some(auth) = proxy_auth_value(proxy) {
            req.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
        }
    }
    req.push_str("\r\n");
    conn.write_all(req.as_bytes())?;
    conn.flush()?;
    let mut reader = BufReader::with_capacity(64 * 1024, conn);
    let head = read_head(&mut reader)?;
    let no_body = method == "HEAD" || head.status == 204 || head.status == 304;
    let chunked = !no_body
        && head
            .get("transfer-encoding")
            .map(|v| v.to_ascii_lowercase().contains("chunked"))
            .unwrap_or(false);
    let remaining = if no_body {
        Some(0)
    } else if chunked {
        None
    } else {
        head.get("content-length").and_then(|v| v.parse().ok())
    };
    Ok(Response {
        head,
        body: Body::Http11 {
            reader,
            chunked,
            remaining,
            chunk_left: 0,
            done: false,
        },
        http2: false,
    })
}

/// Request with auth: Basic pre-emptively when credentials exist; on a
/// 401 Digest challenge, retry once with the computed response. A 401
/// that cannot be answered (wrong password, unsupported algorithm) is
/// returned as the response for the caller to report.
pub(crate) fn request(
    ctx: &Ctx,
    method: &str,
    url: &ParsedUrl,
    range: Option<(u64, Option<u64>)>,
) -> Result<Response> {
    let creds = ctx.credentials_for(url);
    let basic = creds.map(|(u, p)| basic_auth_header(u, p));
    let resp = request_once(ctx, method, url, range, basic.as_deref())?;
    if resp.head.status != 401 {
        return Ok(resp);
    }
    let Some((user, pass)) = creds else {
        return Ok(resp);
    };
    let challenge = resp
        .head
        .get("www-authenticate")
        .and_then(parse_digest_challenge);
    let Some(challenge) = challenge else {
        return Ok(resp);
    };
    let Some(header) = digest_response(
        user,
        pass,
        method,
        &url.path,
        &challenge,
        &make_cnonce(),
        "00000001",
    ) else {
        return Ok(resp);
    };
    drop(resp);
    request_once(ctx, method, url, range, Some(&header))
}

/// Request following up to 5 redirects (Range and method preserved;
/// credentials only travel to their origin — see `Ctx`).
pub(crate) fn request_follow(
    ctx: &Ctx,
    method: &str,
    url: &str,
    range: Option<(u64, Option<u64>)>,
) -> Result<(Response, String)> {
    let mut current = url.to_string();
    for _ in 0..=5 {
        let parsed = parse_url(&current)?;
        let resp = request(ctx, method, &parsed, range)?;
        if (300..400).contains(&resp.head.status) {
            if let Some(loc) = resp.head.get("location") {
                current = resolve_url(&parsed, loc);
                continue;
            }
        }
        return Ok((resp, current));
    }
    Err(EngineError::Protocol("too many redirects".into()))
}

fn read_head<R: BufRead>(reader: &mut R) -> Result<ResponseHead> {
    // SEC-03: cap the whole head at 64 KiB like the CONNECT reader so a
    // malicious server cannot exhaust memory with an endless header
    // block.
    const MAX_HEAD_BYTES: usize = 64 * 1024;
    let mut total = 0usize;
    let mut line = String::new();
    reader.read_line(&mut line)?;
    total += line.len();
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
        total += n;
        if total > MAX_HEAD_BYTES {
            return Err(EngineError::Protocol("response head exceeds 64 KiB".into()));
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

/// Probe a URL with default options: follow up to 5 redirects with a
/// 1-byte Range GET (206 = resumable; never HEAD — signed video CDNs
/// answer HEAD with 403).
pub fn probe(url: &str) -> Result<ProbeResult> {
    probe_with_options(url, &DownloadOptions::default())
}

/// Probe with proxy/auth/HTTP-2 options applied.
pub fn probe_with_options(url: &str, opts: &DownloadOptions) -> Result<ProbeResult> {
    let mut ctx = Ctx::from_options(opts, None);
    ctx.bind_credentials(&parse_url(url)?);
    probe_ctx(url, &ctx)
}

#[cfg(test)]
fn probe_with(url: &str, tls: Option<&Arc<ClientConfig>>) -> Result<ProbeResult> {
    let mut ctx = Ctx::from_options(&DownloadOptions::default(), tls.cloned());
    ctx.bind_credentials(&parse_url(url)?);
    probe_ctx(url, &ctx)
}

fn probe_ctx(url: &str, ctx: &Ctx) -> Result<ProbeResult> {
    // Signed CDN URLs (YouTube/googlevideo in particular) commonly
    // reject HEAD with 403 while accepting the exact GET the browser
    // would make. Probe that way first, preserving the full signed
    // query in `url.path`; one byte also proves Range/resume support.
    let (resp, final_url) = request_follow(ctx, "GET", url, Some((0, Some(0))))?;
    let head = resp.head;
    let http2 = resp.http2;
    if head.status == 416 {
        // Range start past EOF: total is in `Content-Range: bytes */N`.
        let total = head
            .get("content-range")
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok());
        if let Some(total) = total {
            return Ok(ProbeResult {
                status: 200,
                content_length: Some(total),
                accept_ranges: true,
                resumable: total > 0,
                content_type: head.get("content-type").map(|s| s.to_string()),
                file_name: head
                    .get("content-disposition")
                    .and_then(file_name_from_disposition),
                final_url,
                http2,
                validator: None,
            });
        }
    }
    if head.status >= 400 {
        // Some servers reject Range itself; retry one plain GET (head
        // only is read, connection closes) before declaring failure.
        if matches!(head.status, 400 | 403 | 405 | 416 | 501) {
            let parsed = parse_url(&final_url)?;
            if let Ok(resp2) = request(ctx, "GET", &parsed, None) {
                if resp2.head.status < 400 {
                    let h = resp2.head;
                    let range_total = (h.status == 206)
                        .then(|| {
                            h.get("content-range")
                                .and_then(|v| v.rsplit('/').next())
                                .and_then(|v| v.parse::<u64>().ok())
                        })
                        .flatten();
                    return Ok(ProbeResult {
                        status: h.status,
                        content_length: range_total
                            .or_else(|| h.get("content-length").and_then(|v| v.parse().ok())),
                        accept_ranges: h.status == 206
                            || h.get("accept-ranges")
                                .is_some_and(|v| v.eq_ignore_ascii_case("bytes")),
                        resumable: h.status == 206,
                        content_type: h.get("content-type").map(|s| s.to_string()),
                        file_name: h
                            .get("content-disposition")
                            .and_then(file_name_from_disposition),
                        final_url,
                        http2: resp2.http2,
                        validator: None,
                    });
                }
            }
        }
        return Err(EngineError::Http {
            status: head.status,
            message: "probe failed".into(),
        });
    }
    let mut content_length = None;
    let mut resumable = false;
    if head.status == 206 {
        resumable = true;
        content_length = head
            .get("content-range")
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok());
    }
    if content_length.is_none() && head.status == 200 {
        content_length = head.get("content-length").and_then(|v| v.parse().ok());
    }
    // 206 with `/*` total: keep resumable, size unknown (single-stream
    // fallback in download_with_seg handles it); do not invent a size.
    let validator = head
        .get("etag")
        .or_else(|| head.get("last-modified"))
        .map(|v| v.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|v| !v.is_empty());
    Ok(ProbeResult {
        status: head.status,
        content_length,
        accept_ranges: resumable
            || head
                .get("accept-ranges")
                .is_some_and(|v| v.eq_ignore_ascii_case("bytes")),
        resumable,
        content_type: head.get("content-type").map(|s| s.to_string()),
        file_name: head
            .get("content-disposition")
            .and_then(file_name_from_disposition),
        final_url,
        http2,
        validator,
    })
}

#[cfg(test)]
fn resolve_redirect(base: &ParsedUrl, location: &str) -> String {
    resolve_url(base, location)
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
    /// SEC-02: validator (ETag/Last-Modified) of the remote file the
    /// segments belong to. `None` for state files written by older
    /// versions — those resume only when the probe cannot disprove
    /// the match (see `download_segmented`).
    pub validator: Option<String>,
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
        if let Some(v) = &self.validator {
            s.push_str(&format!("validator={v}\n"));
        }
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
        let mut validator = None;
        let _ = &validator;
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("validator=") {
                validator = Some(v.to_string());
            }
        }
        if url.is_empty() || total == 0 || segments.is_empty() {
            return None;
        }
        Some(ResumeState {
            url,
            total,
            segments,
            validator,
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

#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub total: Option<u64>,
    pub downloaded: u64,
    pub segments_used: usize,
    pub resumable: bool,
    /// True when any part of the transfer used HTTP/2.
    pub http2: bool,
}

/// Live progress incl. per-segment (start,end,done) for the UI grid.
#[derive(Debug, Clone, Default)]
pub struct ProgressInfo {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: f64,
    pub segments: Vec<(u64, u64, u64)>,
}
/// Download with full progress info (segment grid).
pub fn download_ex<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(ProgressInfo),
{
    download_with_seg(url, dest, opts, None, |d, t, sp, seg| {
        on_progress(ProgressInfo {
            downloaded: d,
            total: t,
            speed: sp,
            segments: seg,
        })
    })
}
/// Download `url` to `dest`. Progress callback: (downloaded, total, B/s).
pub fn download<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64),
{
    download_with_seg(url, dest, opts, None, |d, t, sp, _| on_progress(d, t, sp))
}

#[cfg(test)]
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
    download_with_seg(url, dest, opts, tls, |d, t, sp, _| on_progress(d, t, sp))
}
fn download_with_seg<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    tls: Option<Arc<ClientConfig>>,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64, Vec<(u64, u64, u64)>),
{
    let mut ctx = Ctx::from_options(opts, tls);
    ctx.bind_credentials(&parse_url(url)?);
    let probe = probe_ctx(url, &ctx)?;
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    match (probe.content_length, probe.resumable) {
        (Some(total), true) if total > 0 => download_segmented(
            &probe.final_url,
            dest,
            total,
            opts.connections,
            &ctx,
            &mut on_progress,
            probe.validator.as_deref(),
        ),
        _ => download_single(
            &probe.final_url,
            dest,
            probe.content_length,
            &ctx,
            &mut on_progress,
        ),
    }
}

fn download_segmented<F>(
    url: &str,
    dest: &Path,
    total: u64,
    connections: u32,
    ctx: &Ctx,
    on_progress: &mut F,
    probe_validator: Option<&str>,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64, Vec<(u64, u64, u64)>),
{
    let state_path = state_path_for(dest);
    // SEC-11/CORE-02: a corrupt or hand-edited state file must not be
    // trusted — every segment must be inside the file, no gaps/overlaps
    // in the plan, and `end - start` can then never underflow. Bad
    // tables fall back to a fresh plan (the download restarts).
    fn segments_valid(total: u64, segments: &[(u64, u64, u64)]) -> bool {
        let mut prev_end: Option<u64> = None;
        for (a, b, done) in segments {
            if *a > *b || *b >= total || *done > *b - *a + 1 {
                return false;
            }
            if let Some(prev) = prev_end {
                if *a != prev + 1 {
                    return false;
                }
            }
            prev_end = Some(*b);
        }
        segments
            .iter()
            .map(|s| s.0)
            .min()
            .is_some_and(|first| first == 0)
            && prev_end.is_some_and(|last| last == total - 1)
    }
    let mut state = ResumeState::load(&state_path)
        .filter(|s| s.url == url && s.total == total && dest.exists())
        .filter(|s| segments_valid(s.total, &s.segments))
        // SEC-02: the probe knows the remote file's validator. A saved
        // state carrying a DIFFERENT validator means the remote file
        // changed since those bytes were downloaded — resume must not
        // stitch old and new bytes together: discard the state and
        // restart from zero instead.
        .map(|mut s| {
            match (s.validator.clone(), probe_validator) {
                // Same validator: bytes belong together, keep resuming.
                (Some(old), Some(pv)) if old == pv => {}
                // Stored validator differs: the remote file changed —
                // restart from zero instead of corrupting the file.
                (Some(_), Some(pv)) => {
                    s = ResumeState {
                        url: url.to_string(),
                        total,
                        segments: plan_segments(total, connections)
                            .into_iter()
                            .map(|(a, b)| (a, b, 0))
                            .collect(),
                        validator: Some(pv.to_string()),
                    };
                }
                // State file predates validators: adopt the current one
                // and keep resuming (nothing better is knowable).
                (None, Some(pv)) => {
                    s.validator = Some(pv.to_string());
                }
                _ => {}
            }
            s
        })
        .unwrap_or_else(|| ResumeState {
            url: url.to_string(),
            total,
            segments: plan_segments(total, connections)
                .into_iter()
                .map(|(a, b)| (a, b, 0))
                .collect(),
            validator: probe_validator.map(|v| v.to_string()),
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
    // SEC-02 (defense in depth): segment ranges carry If-Range so a
    // file swapped mid-download cannot be stitched into the old bytes.
    let mut ctx = ctx.clone();
    ctx.if_range = state.validator.clone();
    let downloaded = Arc::new(AtomicU64::new(state.downloaded()));
    let seg_done: Vec<Arc<AtomicU64>> = state
        .segments
        .iter()
        .map(|s| Arc::new(AtomicU64::new(s.2)))
        .collect();
    let http2_used = Arc::new(AtomicBool::new(false));

    let mut handles = Vec::new();
    for (idx, (start, end, done)) in state.segments.iter().copied().enumerate() {
        if done > end - start {
            continue;
        }
        let (url, dest, downloaded, seg_done, ctx, http2_used) = (
            url.to_string(),
            dest.to_path_buf(),
            Arc::clone(&downloaded),
            Arc::clone(&seg_done[idx]),
            ctx.clone(),
            Arc::clone(&http2_used),
        );
        handles.push(std::thread::spawn(move || -> Result<()> {
            let from = start + done;
            let (mut resp, _) = request_follow(&ctx, "GET", &url, Some((from, Some(end))))?;
            if resp.http2 {
                http2_used.store(true, Ordering::Relaxed);
            }
            if resp.head.status != 206 {
                return Err(EngineError::Http {
                    status: resp.head.status,
                    message: "range request refused".into(),
                });
            }
            let mut file = OpenOptions::new().write(true).open(&dest)?;
            file.seek(SeekFrom::Start(from))?;
            let mut remaining = end - from + 1;
            let mut buf = vec![0u8; 64 * 1024];
            while remaining > 0 {
                if ctx.cancel.load(Ordering::Relaxed) {
                    return Err(EngineError::Cancelled);
                }
                let want = remaining.min(buf.len() as u64) as usize;
                let n = resp.body.read(&mut buf[..want])?;
                if n == 0 {
                    return Err(EngineError::Protocol("connection closed early".into()));
                }
                ctx.throttle(n as u64)?;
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
    // BUG-PERF-02: the state file used to be rewritten every 100 ms
    // (10 writes/sec on a synced folder). Progress still ticks at
    // 100 ms; the on-disk state is written at most once per second and
    // once more on the final iteration.
    let mut last_state_write = std::time::Instant::now() - Duration::from_secs(1);
    loop {
        let running = handles.iter().any(|h| !h.is_finished());
        let now = downloaded.load(Ordering::Relaxed);
        on_progress(now, Some(total), meter.sample(now), state.segments.clone());
        for (i, s) in state.segments.iter_mut().enumerate() {
            s.2 = seg_done[i].load(Ordering::Relaxed);
        }
        if !running || last_state_write.elapsed() >= Duration::from_secs(1) {
            let _ = state.save(&state_path);
            last_state_write = std::time::Instant::now();
        }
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
    on_progress(
        final_downloaded,
        Some(total),
        meter.current(),
        state.segments.clone(),
    );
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
        http2: http2_used.load(Ordering::Relaxed),
    })
}

fn download_single<F>(
    url: &str,
    dest: &Path,
    total: Option<u64>,
    ctx: &Ctx,
    on_progress: &mut F,
) -> Result<DownloadOutcome>
where
    F: FnMut(u64, Option<u64>, f64, Vec<(u64, u64, u64)>),
{
    let (mut resp, _) = request_follow(ctx, "GET", url, None)?;
    if resp.head.status >= 400 {
        return Err(EngineError::Http {
            status: resp.head.status,
            message: "download failed".into(),
        });
    }
    let http2 = resp.http2;
    let mut file = File::create(dest)?;
    let mut downloaded = 0u64;
    let mut meter = SpeedMeter::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(EngineError::Cancelled);
        }
        let n = resp.body.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ctx.throttle(n as u64)?;
        file.write_all(&buf[..n])?;
        downloaded += n as u64;
        on_progress(
            downloaded,
            total,
            meter.sample(downloaded),
            vec![(
                0,
                total
                    .map(|t| t.saturating_sub(1))
                    .unwrap_or(downloaded.saturating_sub(1)),
                downloaded,
            )],
        );
    }
    file.flush()?;
    if let Some(total) = total {
        if downloaded < total {
            return Err(EngineError::Protocol(format!(
                "incomplete: {downloaded}/{total} bytes"
            )));
        }
    }
    Ok(DownloadOutcome {
        total,
        downloaded,
        segments_used: 1,
        resumable: false,
        http2,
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
    pub(crate) fn serve(
        data: Arc<Vec<u8>>,
        range_support: bool,
    ) -> (String, std::thread::JoinHandle<()>) {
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
    pub(crate) fn serve_https(data: Arc<Vec<u8>>) -> (String, Arc<ClientConfig>) {
        serve_https_alpn(data, vec![b"http/1.1".to_vec()], false)
    }

    pub(crate) fn serve_https_h2(data: Arc<Vec<u8>>) -> (String, Arc<ClientConfig>) {
        serve_https_alpn(data, vec![b"h2".to_vec(), b"http/1.1".to_vec()], true)
    }

    #[allow(deprecated)] // ring provider, see build_tls_config
    fn serve_https_alpn(
        data: Arc<Vec<u8>>,
        alpn: Vec<Vec<u8>>,
        h2: bool,
    ) -> (String, Arc<ClientConfig>) {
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
        server_config.alpn_protocols = alpn;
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
                        let stream = StreamOwned::new(conn, stream);
                        if h2 {
                            crate::tests3::handle_h2(stream, &data, true);
                        } else {
                            handle_request(stream, &data, true);
                        }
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

    pub(crate) fn temp_dest(name: &str) -> PathBuf {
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

    fn read_head(stream: &std::net::TcpStream) -> (String, Vec<(String, String)>) {
        let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        let _ = reader.read_line(&mut line);
        let mut headers = Vec::new();
        loop {
            let mut l = String::new();
            if reader.read_line(&mut l).unwrap_or(0) == 0 || l == "\r\n" {
                break;
            }
            if let Some((k, v)) = l.split_once(':') {
                headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
            }
        }
        (line.trim().to_string(), headers)
    }

    #[test]
    fn referer_header_sent_and_control_chars_dropped() {
        // Plain HTTP server that answers every request and records the
        // request heads (the engine may open several connections).
        let run = |referer: Option<&str>| -> Vec<(String, Vec<(String, String)>)> {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let heads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let record = std::sync::Arc::clone(&heads);
            // Accept loop runs for the whole test; the thread is left
            // blocked in accept when the test ends (listener dropped).
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let record = std::sync::Arc::clone(&record);
                    std::thread::spawn(move || {
                        let head = read_head(&stream);
                        use std::io::Write;
                        let body = b"hello";
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let mut s = stream;
                        let _ = s.write_all(resp.as_bytes());
                        let _ = s.write_all(body);
                        if let Ok(mut all) = record.lock() {
                            all.push(head);
                        }
                    });
                }
            });
            let url = format!("http://{addr}/file.bin");
            let dest = temp_dest(if referer.is_some() {
                "referer-clean"
            } else {
                "referer-evil"
            });
            let _ = std::fs::remove_file(&dest);
            let opts = DownloadOptions {
                referer: referer.map(|s| s.to_string()),
                ..Default::default()
            };
            download(&url, &dest, &opts, |_, _, _| {}).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(150));
            let seen = heads.lock().unwrap().clone();
            seen
        };

        // A referer containing CR/LF must be dropped (header injection).
        let heads = run(Some("https://page.example/watch\r\nX-Evil: 1"));
        assert!(!heads.is_empty(), "server saw no request");
        for (line, headers) in &heads {
            let referer = headers.iter().find(|(k, _)| k == "referer");
            assert!(
                referer.is_none(),
                "CR/LF referer must be dropped, got {referer:?} on {line}"
            );
        }

        // A clean referer is forwarded on every request.
        let heads = run(Some("https://page.example/watch"));
        assert!(!heads.is_empty(), "server saw no request");
        for (line, headers) in &heads {
            assert_eq!(
                headers
                    .iter()
                    .find(|(k, _)| k == "referer")
                    .map(|(_, v)| v.clone()),
                Some("https://page.example/watch".to_string()),
                "on {line}"
            );
        }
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
            validator: None,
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
    fn tls_config_uses_webpki_roots_and_h2_alpn() {
        assert!(
            webpki_roots::TLS_SERVER_ROOTS.len() > 100,
            "Mozilla root list must be populated"
        );
        let config = tls_client_config();
        assert_eq!(
            config.alpn_protocols,
            vec![b"h2".to_vec(), b"http/1.1".to_vec()],
            "ALPN offers h2 first, http/1.1 fallback"
        );
        assert_eq!(
            tls_client_config_http11().alpn_protocols,
            vec![b"http/1.1".to_vec()]
        );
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
            validator: None,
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

#[cfg(test)]
pub(crate) mod tests3 {
    use super::tests::{serve, serve_https, serve_https_h2, temp_dest};
    use super::*;
    use crate::http2::{
        encode_frame, encode_headers, read_frame, HpackDecoder, FLAG_ACK, FLAG_END_HEADERS,
        FLAG_END_STREAM, FRAME_DATA, FRAME_GOAWAY, FRAME_HEADERS, FRAME_PING, FRAME_SETTINGS,
        FRAME_WINDOW_UPDATE,
    };
    use std::collections::{HashMap, HashSet};
    use std::net::TcpListener;

    // ------------------------------------------------------ h2 server

    /// Minimal HTTP/2 server for tests: reads client preface/settings/
    /// headers, answers HEAD/GET/Range, enforces flow-control windows
    /// (only sends what the client's windows allow, reading
    /// WINDOW_UPDATE frames when exhausted).
    pub(crate) fn handle_h2<S: Read + Write>(mut stream: S, data: &[u8], range_support: bool) {
        let mut preface = [0u8; 24];
        if stream.read_exact(&mut preface).is_err() {
            return;
        }
        assert_eq!(&preface, b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n");
        let mut decoder = HpackDecoder::new();
        let mut stream_window: i64 = 65535;
        let mut conn_window: i64 = 65535;
        let headers = loop {
            let Ok(Some(frame)) = read_frame(&mut stream) else {
                return;
            };
            match frame.ty {
                FRAME_SETTINGS if frame.flags & FLAG_ACK == 0 => {
                    for pair in frame.payload.as_chunks::<6>().0 {
                        let id = u16::from_be_bytes([pair[0], pair[1]]);
                        let value = u32::from_be_bytes([pair[2], pair[3], pair[4], pair[5]]) as i64;
                        if id == 4 {
                            stream_window = value;
                        }
                    }
                    let mut out = Vec::new();
                    encode_frame(&mut out, FRAME_SETTINGS, FLAG_ACK, 0, &[]);
                    encode_frame(&mut out, FRAME_SETTINGS, 0, 0, &[]);
                    if stream.write_all(&out).is_err() {
                        return;
                    }
                }
                FRAME_WINDOW_UPDATE if frame.stream_id == 0 => {
                    conn_window +=
                        u32::from_be_bytes(frame.payload[..4].try_into().unwrap()) as i64;
                }
                FRAME_PING if frame.flags & FLAG_ACK == 0 => {
                    let mut out = Vec::new();
                    encode_frame(&mut out, FRAME_PING, FLAG_ACK, 0, &frame.payload);
                    let _ = stream.write_all(&out);
                }
                FRAME_HEADERS => {
                    break decoder.decode(&frame.payload).unwrap_or_default();
                }
                FRAME_GOAWAY => return,
                _ => {}
            }
        };
        let get = |name: &str| {
            headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
        };
        let method = get(":method").unwrap_or_default();
        let total = data.len() as u64;
        let range = get("range").and_then(|v| {
            let v = v.strip_prefix("bytes=")?;
            let (a, b) = v.split_once('-')?;
            Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))
        });
        let (status, body): (u16, &[u8]) = if range_support {
            match range {
                Some((a, b)) => (206, &data[a as usize..=(b.min(total - 1)) as usize]),
                None => (200, data),
            }
        } else {
            (200, data)
        };
        let mut resp_headers = vec![(":status".to_string(), status.to_string())];
        if range_support || method == "GET" && range.is_none() {
            resp_headers.push(("content-length".into(), body.len().to_string()));
        }
        if status == 206 {
            let (a, b) = range.unwrap();
            resp_headers.push((
                "content-range".into(),
                format!("bytes {a}-{}/{total}", b.min(total - 1)),
            ));
            resp_headers.push(("accept-ranges".into(), "bytes".into()));
        }
        let block = encode_headers(&resp_headers);
        let mut out = Vec::new();
        let flags = FLAG_END_HEADERS
            | if method == "HEAD" || body.is_empty() {
                FLAG_END_STREAM
            } else {
                0
            };
        encode_frame(&mut out, FRAME_HEADERS, flags, 1, &block);
        if stream.write_all(&out).is_err() || method == "HEAD" {
            let _ = stream.flush();
            drain_h2(&mut stream);
            return;
        }
        // DATA with flow-control enforcement.
        let mut sent = 0usize;
        while sent < body.len() {
            let window = stream_window.min(conn_window);
            if window <= 0 {
                // Wait for WINDOW_UPDATE credit.
                match read_frame(&mut stream) {
                    Ok(Some(frame)) if frame.ty == FRAME_WINDOW_UPDATE => {
                        let inc = u32::from_be_bytes(frame.payload[..4].try_into().unwrap()) as i64;
                        if frame.stream_id == 0 {
                            conn_window += inc;
                        } else {
                            stream_window += inc;
                        }
                    }
                    Ok(Some(frame)) if frame.ty == FRAME_PING && frame.flags & FLAG_ACK == 0 => {
                        let mut out = Vec::new();
                        encode_frame(&mut out, FRAME_PING, FLAG_ACK, 0, &frame.payload);
                        let _ = stream.write_all(&out);
                    }
                    // SETTINGS ACK etc.: consume and keep waiting.
                    Ok(Some(_)) => {}
                    _ => return,
                }
                continue;
            }
            let n = (body.len() - sent).min(16 * 1024).min(window as usize);
            let last = sent + n == body.len();
            let mut out = Vec::new();
            encode_frame(
                &mut out,
                FRAME_DATA,
                if last { FLAG_END_STREAM } else { 0 },
                1,
                &body[sent..sent + n],
            );
            if stream.write_all(&out).is_err() {
                return;
            }
            let _ = stream.flush();
            sent += n;
            stream_window -= n as i64;
            conn_window -= n as i64;
        }
        drain_h2(&mut stream);
    }

    /// Read client frames until it closes. Closing a socket with unread
    /// WINDOW_UPDATEs would RST and discard data the client has not
    /// read yet — real servers consume these frames, so do we.
    fn drain_h2<S: Read + Write>(stream: &mut S) {
        loop {
            match read_frame(stream) {
                Ok(Some(frame)) if frame.ty == FRAME_PING && frame.flags & FLAG_ACK == 0 => {
                    let mut out = Vec::new();
                    encode_frame(&mut out, FRAME_PING, FLAG_ACK, 0, &frame.payload);
                    let _ = stream.write_all(&out);
                    let _ = stream.flush();
                }
                Ok(Some(_)) => {}
                _ => return,
            }
        }
    }

    fn serve_h2c(data: Arc<Vec<u8>>, range_support: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let data = Arc::clone(&data);
                std::thread::spawn(move || handle_h2(stream, &data, range_support));
            }
        });
        format!("http://{addr}/file.bin")
    }

    #[test]
    fn h2c_prior_knowledge_probe_and_segmented() {
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let url = serve_h2c(Arc::new(data.clone()), true);
        let opts = DownloadOptions {
            connections: 4,
            http2_prior_knowledge: true,
            ..Default::default()
        };
        let p = probe_with_options(&url, &opts).unwrap();
        assert!(p.http2, "probe must report HTTP/2");
        assert!(p.resumable);
        assert_eq!(p.content_length, Some(data.len() as u64));
        let dest = temp_dest("h2c-segmented");
        let out = download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        assert!(out.http2);
        assert!(out.segments_used > 1);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
    }

    #[test]
    fn h2c_single_stream_flow_control() {
        // 2.5MB single stream > 1MiB initial window: only completes if
        // the client sends WINDOW_UPDATE credit as it consumes.
        let data: Vec<u8> = (0..2_500_000u32).map(|i| (i % 241) as u8).collect();
        let url = serve_h2c(Arc::new(data.clone()), false);
        let opts = DownloadOptions {
            http2_prior_knowledge: true,
            ..Default::default()
        };
        let dest = temp_dest("h2c-single");
        let out = download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        assert!(out.http2);
        assert_eq!(out.segments_used, 1);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
    }

    #[test]
    fn https_alpn_h2_and_http11_fallback() {
        let data: Vec<u8> = (0..1_500_000u32).map(|i| (i % 239) as u8).collect();
        // Server offers h2 first: ALPN picks h2, segmented Range over h2.
        let (url, config) = serve_https_h2(Arc::new(data.clone()));
        let opts = DownloadOptions {
            connections: 4,
            ..Default::default()
        };
        let dest = temp_dest("https-h2");
        let out = download_with(&url, &dest, &opts, Some(config), |_, _, _| {}).unwrap();
        assert!(out.http2, "ALPN h2 must be used");
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        // Server offers only http/1.1: same client falls back cleanly.
        let (url, config) = serve_https(Arc::new(data.clone()));
        let dest = temp_dest("https-fallback");
        let out = download_with(&url, &dest, &opts, Some(config), |_, _, _| {}).unwrap();
        assert!(!out.http2, "http/1.1 fallback");
        assert_eq!(std::fs::read(&dest).unwrap(), data);
    }

    // ------------------------------------------------------ proxy

    fn read_request_head(stream: &TcpStream) -> (String, Vec<(String, String)>) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        let _ = reader.read_line(&mut line);
        let mut headers = Vec::new();
        loop {
            let mut l = String::new();
            if reader.read_line(&mut l).unwrap_or(0) == 0 || l == "\r\n" {
                break;
            }
            if let Some((k, v)) = l.split_once(':') {
                headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
            }
        }
        (line.trim().to_string(), headers)
    }

    fn pipe_both_ways(a: TcpStream, b: TcpStream) {
        let (mut a_read, mut b_write) = (a.try_clone().unwrap(), b.try_clone().unwrap());
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut a_read, &mut b_write);
            let _ = b_write.shutdown(std::net::Shutdown::Write);
        });
        let (mut b_read, mut a_write) = (b, a);
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut b_read, &mut a_write);
            let _ = a_write.shutdown(std::net::Shutdown::Write);
        });
    }

    #[test]
    fn http_proxy_absolute_form_and_auth() {
        let data: Vec<u8> = (0..600_000u32).map(|i| (i % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(Vec::<String>::new()));
        let captured2 = Arc::clone(&captured);
        let data2 = Arc::new(data.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let captured = Arc::clone(&captured2);
                let data = Arc::clone(&data2);
                std::thread::spawn(move || {
                    let (line, headers) = read_request_head(&stream);
                    captured.lock().unwrap().push(format!(
                        "{line} | proxy-auth={:?}",
                        headers
                            .iter()
                            .find(|(k, _)| k == "proxy-authorization")
                            .map(|(_, v)| v.clone())
                    ));
                    // Serve like the origin (Range-aware).
                    let is_head = line.starts_with("HEAD");
                    let range = headers
                        .iter()
                        .find(|(k, _)| k == "range")
                        .and_then(|(_, v)| v.strip_prefix("bytes=").map(|s| s.to_string()))
                        .and_then(|v| {
                            let (a, b) = v.split_once('-')?;
                            let a = a.parse::<u64>().ok()?;
                            // Open-ended bytes=N- runs to EOF.
                            let b = if b.is_empty() {
                                u64::MAX
                            } else {
                                b.parse::<u64>().ok()?
                            };
                            Some((a, b))
                        });
                    let total = data.len() as u64;
                    let (status, body) = match range {
                        Some((a, b)) => (
                            "206 Partial Content",
                            &data[a as usize..=(b.min(total - 1)) as usize],
                        ),
                        None => ("200 OK", &data[..]),
                    };
                    let cr = match range {
                        Some((a, b)) => {
                            format!("Content-Range: bytes {a}-{}/{total}\r\n", b.min(total - 1))
                        }
                        None => String::new(),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{cr}Accept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    if !is_head {
                        let _ = stream.write_all(body);
                    }
                });
            }
        });
        let opts = DownloadOptions {
            connections: 4,
            proxy: Some(ProxyConfig::parse(&format!("http://puser:ppass@{proxy_addr}")).unwrap()),
            ..Default::default()
        };
        let dest = temp_dest("proxy-http");
        // example.invalid never resolves: only the proxy can serve this.
        let out = download(
            "http://example.invalid/file.bin",
            &dest,
            &opts,
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        let captured = captured.lock().unwrap();
        assert!(
            captured
                .iter()
                .any(|l| l.starts_with("GET http://example.invalid/file.bin HTTP/1.1")),
            "absolute-form expected, got {captured:?}"
        );
        assert!(
            captured.iter().all(|l| l.contains(&format!(
                "proxy-auth=Some(\"{}\")",
                basic_auth_header("puser", "ppass")
            ))),
            "proxy auth on every request: {captured:?}"
        );
    }

    #[test]
    fn http_proxy_connect_tunnel_https() {
        let data: Vec<u8> = (0..800_000u32).map(|i| (i % 241) as u8).collect();
        let (url, config) = serve_https(Arc::new(data.clone()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(Vec::<String>::new()));
        let captured2 = Arc::clone(&captured);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let captured = Arc::clone(&captured2);
                std::thread::spawn(move || {
                    // Read CONNECT head byte-by-byte (no over-read).
                    let mut raw = Vec::new();
                    let mut byte = [0u8; 1];
                    while !raw.ends_with(b"\r\n\r\n") {
                        if stream.read(&mut byte).unwrap_or(0) == 0 {
                            return;
                        }
                        raw.push(byte[0]);
                    }
                    let text = String::from_utf8_lossy(&raw).to_string();
                    let line = text.lines().next().unwrap_or("").to_string();
                    captured.lock().unwrap().push(line.clone());
                    let authority = line.split_whitespace().nth(1).unwrap_or("");
                    let Ok(target) = TcpStream::connect(authority) else {
                        let _ = stream
                            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n");
                        return;
                    };
                    let _ = stream.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n");
                    pipe_both_ways(stream, target);
                });
            }
        });
        let opts = DownloadOptions {
            connections: 4,
            proxy: Some(ProxyConfig::parse(&format!("http://{proxy_addr}")).unwrap()),
            ..Default::default()
        };
        let dest = temp_dest("proxy-connect");
        let out = download_with(&url, &dest, &opts, Some(config), |_, _, _| {}).unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        let captured = captured.lock().unwrap();
        assert!(
            captured.iter().all(|l| l.starts_with("CONNECT localhost:")),
            "CONNECT tunnels expected: {captured:?}"
        );
        assert!(captured.len() > 1, "probe + segments each tunnel");
    }

    #[test]
    fn socks5_connect_with_auth() {
        let data: Vec<u8> = (0..600_000u32).map(|i| (i % 239) as u8).collect();
        let (origin_url, _srv) = serve(Arc::new(data.clone()), true);
        let origin_port = parse_url(&origin_url).unwrap().port;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(Vec::<String>::new()));
        let captured2 = Arc::clone(&captured);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let captured = Arc::clone(&captured2);
                std::thread::spawn(move || {
                    let mut greet = [0u8; 4];
                    if stream.read_exact(&mut greet).is_err() {
                        return;
                    }
                    assert_eq!(greet[0], 0x05);
                    let _ = stream.write_all(&[0x05, 0x02]); // user/pass
                    let mut auth_head = [0u8; 2];
                    if stream.read_exact(&mut auth_head).is_err() {
                        return;
                    }
                    let mut user = vec![0u8; auth_head[1] as usize];
                    let _ = stream.read_exact(&mut user);
                    let mut plen = [0u8; 1];
                    let _ = stream.read_exact(&mut plen);
                    let mut pass = vec![0u8; plen[0] as usize];
                    let _ = stream.read_exact(&mut pass);
                    captured.lock().unwrap().push(format!(
                        "auth {}:{}",
                        String::from_utf8_lossy(&user),
                        String::from_utf8_lossy(&pass)
                    ));
                    let ok = user == b"suser" && pass == b"spass";
                    let _ = stream.write_all(&[0x01, if ok { 0 } else { 1 }]);
                    if !ok {
                        return;
                    }
                    let mut req = [0u8; 4];
                    if stream.read_exact(&mut req).is_err() {
                        return;
                    }
                    assert_eq!((req[0], req[1]), (0x05, 0x01));
                    let host = match req[3] {
                        0x03 => {
                            let mut len = [0u8; 1];
                            let _ = stream.read_exact(&mut len);
                            let mut name = vec![0u8; len[0] as usize];
                            let _ = stream.read_exact(&mut name);
                            String::from_utf8_lossy(&name).into_owned()
                        }
                        0x01 => {
                            let mut ip = [0u8; 4];
                            let _ = stream.read_exact(&mut ip);
                            format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
                        }
                        _ => return,
                    };
                    let mut port = [0u8; 2];
                    let _ = stream.read_exact(&mut port);
                    let port = u16::from_be_bytes(port);
                    captured
                        .lock()
                        .unwrap()
                        .push(format!("connect {host}:{port}"));
                    let Ok(target) = TcpStream::connect((host.as_str(), port)) else {
                        let _ = stream.write_all(&[0x05, 0x05, 0x00, 0x01, 127, 0, 0, 1, 0, 0]);
                        return;
                    };
                    let _ = stream.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0]);
                    pipe_both_ways(stream, target);
                });
            }
        });
        let opts = DownloadOptions {
            connections: 4,
            proxy: Some(ProxyConfig::parse(&format!("socks5://suser:spass@{proxy_addr}")).unwrap()),
            ..Default::default()
        };
        let dest = temp_dest("proxy-socks5");
        let url = format!("http://localhost:{origin_port}/file.bin");
        let out = download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert!(out.segments_used > 1);
        let captured = captured.lock().unwrap();
        assert!(captured.iter().any(|l| l == "auth suser:spass"));
        assert!(
            captured
                .iter()
                .any(|l| l == &format!("connect localhost:{origin_port}")),
            "domain-name target expected: {captured:?}"
        );
        // Proxy URL parsing defaults + redacted Debug.
        let p = ProxyConfig::parse("socks5://host").unwrap();
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 1080));
        let p = ProxyConfig::parse("http://u:secret@host").unwrap();
        assert_eq!(p.port, 8080);
        assert!(!format!("{p:?}").contains("secret"));
    }

    // ------------------------------------------------------ auth

    fn serve_auth(data: Arc<Vec<u8>>, mode: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let data = Arc::clone(&data);
                std::thread::spawn(move || {
                    let (line, headers) = read_request_head(&stream);
                    let auth = headers
                        .iter()
                        .find(|(k, _)| k == "authorization")
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default();
                    let method = line.split_whitespace().next().unwrap_or("");
                    let authorized = match mode {
                        "basic" => auth == basic_auth_header("alice", "wonder"),
                        "digest" => {
                            // Verify Digest response independently.
                            let field = |name: &str| -> String {
                                auth.split(',')
                                    .filter_map(|p| p.trim().split_once('='))
                                    .find(|(k, _)| k.trim() == name)
                                    .map(|(_, v)| v.trim().trim_matches('"').to_string())
                                    .unwrap_or_default()
                            };
                            let ha1 = md5_hex(b"alice:testrealm:wonder");
                            let ha2 = md5_hex(format!("{method}:/file.bin").as_bytes());
                            let expected = md5_hex(
                                format!(
                                    "{ha1}:abc123nonce:{}:{}:auth:{ha2}",
                                    field("nc"),
                                    field("cnonce")
                                )
                                .as_bytes(),
                            );
                            auth.starts_with("Digest ") && field("response") == expected
                        }
                        _ => false,
                    };
                    if !authorized {
                        let challenge = if mode == "basic" {
                            "Basic realm=\"testrealm\""
                        } else {
                            "Digest realm=\"testrealm\", nonce=\"abc123nonce\", qop=\"auth\", algorithm=MD5"
                        };
                        let resp = format!(
                            "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: {challenge}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        return;
                    }
                    let is_head = method == "HEAD";
                    let range = headers
                        .iter()
                        .find(|(k, _)| k == "range")
                        .and_then(|(_, v)| v.strip_prefix("bytes=").map(|s| s.to_string()))
                        .and_then(|v| {
                            let (a, b) = v.split_once('-')?;
                            let a = a.parse::<u64>().ok()?;
                            // Open-ended bytes=N- runs to EOF.
                            let b = if b.is_empty() {
                                u64::MAX
                            } else {
                                b.parse::<u64>().ok()?
                            };
                            Some((a, b))
                        });
                    let total = data.len() as u64;
                    let (status, body) = match range {
                        Some((a, b)) => (
                            "206 Partial Content",
                            &data[a as usize..=(b.min(total - 1)) as usize],
                        ),
                        None => ("200 OK", &data[..]),
                    };
                    let cr = match range {
                        Some((a, b)) => {
                            format!("Content-Range: bytes {a}-{}/{total}\r\n", b.min(total - 1))
                        }
                        None => String::new(),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{cr}Accept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    if !is_head {
                        let _ = stream.write_all(body);
                    }
                });
            }
        });
        format!("http://{addr}/file.bin")
    }

    #[test]
    fn basic_auth_url_userinfo_and_options() {
        let data: Vec<u8> = (0..600_000u32).map(|i| (i % 251) as u8).collect();
        let url = serve_auth(Arc::new(data.clone()), "basic");
        // No credentials -> 401 surfaces.
        let err = probe(&url).unwrap_err();
        assert!(
            matches!(err, EngineError::Http { status: 401, .. }),
            "{err}"
        );
        // URL userinfo.
        let authed = url.replacen("http://", "http://alice:wonder@", 1);
        let dest = temp_dest("auth-basic-url");
        let out = download(&authed, &dest, &DownloadOptions::default(), |_, _, _| {}).unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        // Options credentials.
        let opts = DownloadOptions {
            username: Some("alice".into()),
            password: Some("wonder".into()),
            ..Default::default()
        };
        let dest = temp_dest("auth-basic-opts");
        download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        // Userinfo parsing (percent-decoded).
        let u = parse_url("http://alice%40x:p%40ss@host:81/f").unwrap();
        assert_eq!(u.username.as_deref(), Some("alice@x"));
        assert_eq!(u.password.as_deref(), Some("p@ss"));
        assert_eq!((u.host.as_str(), u.port), ("host", 81));
    }

    #[test]
    fn digest_auth_challenge_and_wrong_password() {
        let data: Vec<u8> = (0..600_000u32).map(|i| (i % 241) as u8).collect();
        let url = serve_auth(Arc::new(data.clone()), "digest");
        let opts = DownloadOptions {
            username: Some("alice".into()),
            password: Some("wonder".into()),
            ..Default::default()
        };
        let dest = temp_dest("auth-digest");
        let out = download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert!(out.segments_used > 1, "digest per segment worker");
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        // Wrong password: 401 after the digest retry, not a loop.
        let bad = DownloadOptions {
            username: Some("alice".into()),
            password: Some("wrong".into()),
            ..Default::default()
        };
        let err = probe_with_options(&url, &bad).unwrap_err();
        assert!(
            matches!(err, EngineError::Http { status: 401, .. }),
            "{err}"
        );
    }

    #[test]
    fn md5_base64_and_rfc2617_digest_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
        assert_eq!(base64_encode(b"alice:wonder"), "YWxpY2U6d29uZGVy");
        assert_eq!(base64_encode(b"a"), "YQ==");
        assert_eq!(base64_encode(b"ab"), "YWI=");
        // RFC 2617 §3.5 worked example.
        let ch = parse_digest_challenge(
            "Digest realm=\"testrealm@host.com\", qop=\"auth,auth-int\", \
             nonce=\"dcd98b7102dd2f0e8b11d0f600bfb0c093\", \
             opaque=\"5ccc069c403ebaf9f0171e9517f40e41\"",
        )
        .unwrap();
        let header = digest_response(
            "Mufasa",
            "Circle Of Life",
            "GET",
            "/dir/index.html",
            &ch,
            "0a4f113b",
            "00000001",
        )
        .unwrap();
        assert!(
            header.contains("response=\"6629fae49393a05397450978507c4ef1\""),
            "{header}"
        );
    }

    // ------------------------------------------------------ limiter

    #[test]
    fn speed_limit_segmented_and_single() {
        // Segmented: 1MiB at 512KiB/s, burst 512KiB -> ~1s of debt.
        let data: Vec<u8> = (0..1_000_000u32).map(|i| (i % 251) as u8).collect();
        let (url, _srv) = serve(Arc::new(data.clone()), true);
        let opts = DownloadOptions {
            connections: 4,
            speed_limit_bps: Some(512 * 1024),
            ..Default::default()
        };
        let dest = temp_dest("limit-segmented");
        let start = Instant::now();
        download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        let elapsed = start.elapsed();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert!(
            elapsed >= Duration::from_millis(800),
            "limiter must pace segmented download, took {elapsed:?}"
        );
        assert!(elapsed < Duration::from_secs(6), "too slow: {elapsed:?}");

        // Single-stream: 256KiB at 128KiB/s -> ~1s.
        let data: Vec<u8> = (0..256 * 1024u32).map(|i| (i % 241) as u8).collect();
        let (url, _srv) = serve(Arc::new(data.clone()), false);
        let limiter = RateLimiter::new(128 * 1024);
        let opts = DownloadOptions {
            limiter: Some(Arc::clone(&limiter)),
            ..Default::default()
        };
        let dest = temp_dest("limit-single");
        let start = Instant::now();
        download(&url, &dest, &opts, |_, _, _| {}).unwrap();
        let elapsed = start.elapsed();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert!(
            elapsed >= Duration::from_millis(800),
            "limiter must pace single download, took {elapsed:?}"
        );
        // Live rate change + unlimited.
        limiter.set_rate_bps(0);
        assert_eq!(limiter.rate_bps(), 0);
        let cancel = AtomicBool::new(false);
        limiter.acquire(10_000_000, &cancel).unwrap();
    }

    // ------------------------------------------------------ HLS/DASH

    /// Path-routed local server with Range support and fail-once paths.
    fn serve_map(files: HashMap<String, Vec<u8>>, fail_once: HashSet<String>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let files = Arc::new(files);
        let fail_once = Arc::new(Mutex::new(fail_once));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let files = Arc::clone(&files);
                let fail_once = Arc::clone(&fail_once);
                std::thread::spawn(move || {
                    let (line, headers) = read_request_head(&stream);
                    let path = line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("/")
                        .split('?')
                        .next()
                        .unwrap_or("/")
                        .to_string();
                    if fail_once.lock().unwrap().remove(&path) {
                        let _ = stream.write_all(
                            b"HTTP/1.1 500 Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    }
                    let Some(data) = files.get(&path) else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    };
                    let is_head = line.starts_with("HEAD");
                    let range = headers
                        .iter()
                        .find(|(k, _)| k == "range")
                        .and_then(|(_, v)| v.strip_prefix("bytes=").map(|s| s.to_string()))
                        .and_then(|v| {
                            let (a, b) = v.split_once('-')?;
                            let a = a.parse::<u64>().ok()?;
                            // Open-ended bytes=N- runs to EOF.
                            let b = if b.is_empty() {
                                u64::MAX
                            } else {
                                b.parse::<u64>().ok()?
                            };
                            Some((a, b))
                        });
                    let total = data.len() as u64;
                    let (status, body) = match range {
                        Some((a, b)) => (
                            "206 Partial Content",
                            &data[a as usize..=(b.min(total - 1)) as usize],
                        ),
                        None => ("200 OK", &data[..]),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    if !is_head {
                        let _ = stream.write_all(body);
                    }
                });
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn hls_download_master_variant_init_segments() {
        let init = vec![0xAAu8; 1000];
        let seg1: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
        let seg2: Vec<u8> = (0..150_000u32).map(|i| (i % 241) as u8).collect();
        let mut files = HashMap::new();
        files.insert(
            "/master.m3u8".to_string(),
            b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=400000\nlow/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2000000\nhi/index.m3u8\n".to_vec(),
        );
        files.insert(
            "/hi/index.m3u8".to_string(),
            b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:6,\nseg1.m4s\n#EXTINF:6,\nseg2.m4s\n#EXT-X-ENDLIST\n".to_vec(),
        );
        files.insert("/hi/init.mp4".to_string(), init.clone());
        files.insert("/hi/seg1.m4s".to_string(), seg1.clone());
        files.insert("/hi/seg2.m4s".to_string(), seg2.clone());
        // seg2 fails once with 500: retry must recover byte-exact.
        let base = serve_map(files, HashSet::from(["/hi/seg2.m4s".to_string()]));
        let dest = temp_dest("hls-download");
        let opts = DownloadOptions {
            // ~301KB at 200KB/s: burst 200KB, ~0.5s debt — proves the
            // limiter is wired into HLS too.
            speed_limit_bps: Some(200_000),
            ..Default::default()
        };
        let start = Instant::now();
        let out = download_hls(&format!("{base}/master.m3u8"), &dest, &opts, |_, _, _| {}).unwrap();
        let elapsed = start.elapsed();
        let mut expected = init.clone();
        expected.extend_from_slice(&seg1);
        expected.extend_from_slice(&seg2);
        assert_eq!(out.downloaded, expected.len() as u64);
        assert_eq!(out.segments_used, 2);
        assert_eq!(std::fs::read(&dest).unwrap(), expected);
        assert!(
            elapsed >= Duration::from_millis(350),
            "HLS limiter pacing expected, took {elapsed:?}"
        );
    }

    #[test]
    fn hls_sample_aes_is_honest_error_and_cancel_works() {
        let mut files = HashMap::new();
        files.insert(
            "/enc.m3u8".to_string(),
            b"#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"key.bin\"\n#EXTINF:6,\nseg.ts\n#EXT-X-ENDLIST\n".to_vec(),
        );
        files.insert(
            "/plain.m3u8".to_string(),
            b"#EXTM3U\n#EXTINF:6,\nseg.ts\n#EXT-X-ENDLIST\n".to_vec(),
        );
        files.insert("/seg.ts".to_string(), vec![7u8; 1000]);
        let base = serve_map(files, HashSet::new());
        let dest = temp_dest("hls-encrypted");
        let _ = std::fs::remove_file(&dest);
        let err = download_hls(
            &format!("{base}/enc.m3u8"),
            &dest,
            &DownloadOptions::default(),
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(format!("{err}").contains("SAMPLE-AES"), "{err}");
        assert!(
            !dest.exists(),
            "no garbage file for unsupported HLS encryption"
        );
        // Pre-cancelled download stops with Cancelled.
        let opts = DownloadOptions {
            cancel: Arc::new(AtomicBool::new(true)),
            ..Default::default()
        };
        let err =
            download_hls(&format!("{base}/plain.m3u8"), &dest, &opts, |_, _, _| {}).unwrap_err();
        assert!(matches!(err, EngineError::Cancelled), "{err}");
    }

    #[test]
    fn dash_download_template_segments() {
        let init = vec![0xBBu8; 500];
        let segs: Vec<Vec<u8>> = (0..3)
            .map(|s| (0..50_000u32).map(|i| ((i + s * 7) % 251) as u8).collect())
            .collect();
        let mut files = HashMap::new();
        files.insert(
            "/manifest.mpd".to_string(),
            br#"<?xml version="1.0"?><MPD mediaPresentationDuration="PT12S" type="static"><Period><AdaptationSet mimeType="video/mp4"><SegmentTemplate timescale="1" duration="4" startNumber="1" initialization="init.mp4" media="seg-$Number$.m4s"/><Representation id="v1" bandwidth="1000000"/></AdaptationSet></Period></MPD>"#.to_vec(),
        );
        files.insert("/init.mp4".to_string(), init.clone());
        for (i, seg) in segs.iter().enumerate() {
            files.insert(format!("/seg-{}.m4s", i + 1), seg.clone());
        }
        let base = serve_map(files, HashSet::new());
        let dest = temp_dest("dash-download");
        let out = download_dash(
            &format!("{base}/manifest.mpd"),
            &dest,
            &DownloadOptions::default(),
            |_, _, _| {},
        )
        .unwrap();
        let mut expected = init.clone();
        for seg in &segs {
            expected.extend_from_slice(seg);
        }
        assert_eq!(out.segments_used, 3);
        assert_eq!(std::fs::read(&dest).unwrap(), expected);
    }
    #[test]
    fn hls_aes128_download_decrypts_end_to_end() {
        use crate::media::aes128_cbc_encrypt_padded;
        // Sequence-IV segments (MEDIA-SEQUENCE 7,8) under key1, then
        // an explicit-IV segment under rotated key2, then a plain
        // segment after METHOD=NONE. Ciphertext built with the
        // test-only encryptor (itself pinned to FIPS-197/NIST
        // vectors in media tests).
        let key1: [u8; 16] = *b"0123456789abcdef";
        let key2: [u8; 16] = *b"fedcba9876543210";
        let plain1: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        let plain2: Vec<u8> = (0..50_001u32).map(|i| (i % 241) as u8).collect();
        let plain3: Vec<u8> = (0..33_333u32).map(|i| (i % 239) as u8).collect();
        let plain4 = vec![0x5au8; 4096];
        let seq_iv = |seq: u64| {
            let mut iv = [0u8; 16];
            iv[8..].copy_from_slice(&seq.to_be_bytes());
            iv
        };
        let explicit_iv: [u8; 16] = [0x2a; 16];
        let mut files = HashMap::new();
        files.insert(
            "/enc.m3u8".to_string(),
            b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:7\n\
              #EXT-X-KEY:METHOD=AES-128,URI=\"key1.bin\"\n\
              #EXTINF:6,\nseg1.ts\n#EXTINF:6,\nseg2.ts\n\
              #EXT-X-KEY:METHOD=AES-128,URI=\"key2.bin\",IV=0x2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a\n\
              #EXTINF:6,\nseg3.ts\n\
              #EXT-X-KEY:METHOD=NONE\n\
              #EXTINF:6,\nseg4.ts\n#EXT-X-ENDLIST\n"
                .to_vec(),
        );
        files.insert("/key1.bin".to_string(), key1.to_vec());
        // Trailing newline on the key file is tolerated.
        let mut key2_file = key2.to_vec();
        key2_file.push(b'\n');
        files.insert("/key2.bin".to_string(), key2_file);
        files.insert(
            "/seg1.ts".to_string(),
            aes128_cbc_encrypt_padded(&key1, &seq_iv(7), &plain1),
        );
        files.insert(
            "/seg2.ts".to_string(),
            aes128_cbc_encrypt_padded(&key1, &seq_iv(8), &plain2),
        );
        files.insert(
            "/seg3.ts".to_string(),
            aes128_cbc_encrypt_padded(&key2, &explicit_iv, &plain3),
        );
        files.insert("/seg4.ts".to_string(), plain4.clone());
        let base = serve_map(files, HashSet::new());
        let dest = temp_dest("hls-aes128");
        let out = download_hls(
            &format!("{base}/enc.m3u8"),
            &dest,
            &DownloadOptions::default(),
            |_, _, _| {},
        )
        .unwrap();
        let mut expected = plain1.clone();
        expected.extend_from_slice(&plain2);
        expected.extend_from_slice(&plain3);
        expected.extend_from_slice(&plain4);
        assert_eq!(out.segments_used, 4);
        assert_eq!(out.downloaded, expected.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), expected);

        // Wrong key bytes: honest error, not garbage output claimed
        // as success. (File may hold earlier segments; the download
        // as a whole fails.)
        let mut files = HashMap::new();
        files.insert(
            "/enc.m3u8".to_string(),
            b"#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n#EXTINF:6,\nseg.ts\n#EXT-X-ENDLIST\n"
                .to_vec(),
        );
        files.insert("/key.bin".to_string(), vec![0u8; 16]);
        files.insert(
            "/seg.ts".to_string(),
            aes128_cbc_encrypt_padded(&key1, &seq_iv(0), &plain4),
        );
        let base = serve_map(files, HashSet::new());
        let dest = temp_dest("hls-aes128-wrong-key");
        let err = download_hls(
            &format!("{base}/enc.m3u8"),
            &dest,
            &DownloadOptions::default(),
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(format!("{err}").contains("PKCS#7"), "{err}");
    }

    #[test]
    fn dash_segment_base_download_ranges_in_order() {
        // File layout: init[0..1000) sidx[1000..1068) seg1 seg2 seg3.
        let init = vec![0xAAu8; 1000];
        let segs: Vec<Vec<u8>> = [5000usize, 6000, 7000]
            .iter()
            .enumerate()
            .map(|(s, len)| (0..*len).map(|i| ((i + s * 13) % 251) as u8).collect())
            .collect();
        let sidx = crate::media::make_sidx_box(&[5000, 6000, 7000]);
        let index_start = init.len() as u64;
        let index_end = index_start + sidx.len() as u64 - 1;
        let mut movie = init.clone();
        movie.extend_from_slice(&sidx);
        for seg in &segs {
            movie.extend_from_slice(seg);
        }
        let mpd = format!(
            r#"<?xml version="1.0"?><MPD mediaPresentationDuration="PT12S" type="static"><Period><AdaptationSet mimeType="video/mp4"><Representation id="v1" bandwidth="1000000"><BaseURL>movie.mp4</BaseURL><SegmentBase indexRange="{index_start}-{index_end}" timescale="1000"><Initialization range="0-{}"/></SegmentBase></Representation></AdaptationSet></Period></MPD>"#,
            init.len() - 1
        );
        let mut files = HashMap::new();
        files.insert("/manifest.mpd".to_string(), mpd.into_bytes());
        files.insert("/movie.mp4".to_string(), movie);
        let base = serve_map(files, HashSet::new());
        let dest = temp_dest("dash-segment-base");
        let out = download_dash(
            &format!("{base}/manifest.mpd"),
            &dest,
            &DownloadOptions::default(),
            |_, _, _| {},
        )
        .unwrap();
        // Init + media segments appended in order; sidx not written.
        let mut expected = init.clone();
        for seg in &segs {
            expected.extend_from_slice(seg);
        }
        assert_eq!(out.segments_used, 3);
        assert_eq!(out.downloaded, expected.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), expected);
    }

    #[test]
    fn dash_segment_base_without_index_fetches_tail() {
        // No indexRange: init range + open-ended media tail.
        let init = vec![0xBBu8; 800];
        let media: Vec<u8> = (0..40_000u32).map(|i| (i % 251) as u8).collect();
        let mut movie = init.clone();
        movie.extend_from_slice(&media);
        let mut files = HashMap::new();
        files.insert(
            "/manifest.mpd".to_string(),
            br#"<?xml version="1.0"?><MPD type="static"><Period><AdaptationSet><Representation id="v1" bandwidth="100"><BaseURL>movie.mp4</BaseURL><SegmentBase><Initialization range="0-799"/></SegmentBase></Representation></AdaptationSet></Period></MPD>"#.to_vec(),
        );
        files.insert("/movie.mp4".to_string(), movie.clone());
        let base = serve_map(files, HashSet::new());
        let dest = temp_dest("dash-segment-base-tail");
        let out = download_dash(
            &format!("{base}/manifest.mpd"),
            &dest,
            &DownloadOptions::default(),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(out.downloaded, movie.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), movie);
    }

    #[test]
    fn system_proxy_env_wiring_end_to_end() {
        // A fake HTTP proxy that answers any absolute-form request
        // with fixed data and records the request line. The download
        // target host never resolves/connects directly — only the
        // proxy is contacted — proving env resolution is wired into
        // the connection path when use_system_proxy is set.
        let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen);
        let data_srv = data.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let seen = Arc::clone(&seen_srv);
                let data = data_srv.clone();
                std::thread::spawn(move || {
                    let (line, _headers) = read_request_head(&stream);
                    seen.lock().unwrap().push(line);
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&data);
                });
            }
        });

        // Save/restore the proxy env around the test. Only this test
        // enables use_system_proxy, so parallel tests (which never
        // resolve the system proxy) are unaffected.
        let names = [
            "http_proxy",
            "HTTP_PROXY",
            "https_proxy",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
            "no_proxy",
            "NO_PROXY",
        ];
        let saved: Vec<(&str, Option<String>)> =
            names.iter().map(|n| (*n, std::env::var(n).ok())).collect();
        for name in names {
            std::env::remove_var(name);
        }
        std::env::set_var("HTTP_PROXY", format!("http://{proxy_addr}"));
        std::env::set_var("http_proxy", format!("http://{proxy_addr}"));

        let dest = temp_dest("system-proxy");
        let opts = DownloadOptions {
            connections: 1,
            use_system_proxy: true,
            ..Default::default()
        };
        let result = download("http://example.com/file.bin", &dest, &opts, |_, _, _| {});

        // NO_PROXY bypass: with example.com bypassed the engine must
        // NOT contact the proxy (direct connect will fail in the
        // sandbox or hit the real network — either way the proxy
        // must see no second download; we only assert proxy traffic
        // is unchanged, using a probe that we expect to fail or
        // succeed without the proxy). Use an unroutable bypass host
        // to keep it deterministic and offline.
        std::env::set_var("NO_PROXY", "bypass.invalid");
        let dest2 = temp_dest("system-proxy-bypass");
        let bypass_result = download(
            "http://bypass.invalid/file.bin",
            &dest2,
            &opts,
            |_, _, _| {},
        );

        for (name, value) in saved {
            match value {
                Some(v) => std::env::set_var(name, v),
                None => std::env::remove_var(name),
            }
        }

        let out = result.unwrap();
        assert_eq!(out.downloaded, data.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        let lines = seen.lock().unwrap().clone();
        assert!(
            lines
                .iter()
                .any(|l| l.contains("http://example.com/file.bin")),
            "proxy must see absolute-form request, saw: {lines:?}"
        );
        assert!(bypass_result.is_err(), "bypass host must not resolve");
        assert!(
            !lines.iter().any(|l| l.contains("bypass.invalid")),
            "bypassed host must not reach the proxy, saw: {lines:?}"
        );
    }
}

#[cfg(test)]
mod tests_cov {
    use super::*;
    use std::collections::VecDeque;
    use std::net::TcpListener;

    #[test]
    fn url_parse_and_resolve_edges() {
        let u = parse_url("HTTP://User%40x:p%3Ass@Example.COM?x=1#frag").unwrap();
        assert_eq!(u.scheme, "http");
        assert_eq!(u.host, "Example.COM");
        assert_eq!(u.path, "/?x=1");
        assert_eq!(u.username.as_deref(), Some("User@x"));
        assert_eq!(u.password.as_deref(), Some("p:ss"));
        let u = parse_url("https://[2001:db8::1]/f").unwrap();
        assert_eq!(u.authority(), "[2001:db8::1]:443");
        assert_eq!(u.authority_omit_default(), "[2001:db8::1]");
        let u = parse_url("http://[::1]:8080").unwrap();
        assert_eq!(u.authority_omit_default(), "[::1]:8080");
        assert_eq!(parse_url("http://h").unwrap().path, "/");
        assert_eq!(parse_url("http://user@h/").unwrap().password, None);
        for bad in [
            "example.com/f",
            "ftp://h/f",
            "http:///f",
            "http://h:99999/f",
            "http://h:abc/f",
            "http://[::1/f",
            "http://[::1]:abc/f",
            "",
        ] {
            assert!(parse_url(bad).is_err(), "{bad:?}");
        }
        assert!(matches!(
            parse_url("ftp://h/f"),
            Err(EngineError::UnsupportedScheme(_))
        ));

        let base = parse_url("http://h:8080/a/b/file.zip?old=1").unwrap();
        assert_eq!(resolve_url(&base, "https://x/y"), "https://x/y");
        assert_eq!(resolve_url(&base, "//cdn/x"), "http://cdn/x");
        assert_eq!(resolve_url(&base, ""), "http://h:8080/a/b/file.zip?old=1");
        assert_eq!(
            resolve_url(&base, "?new=2"),
            "http://h:8080/a/b/file.zip?new=2"
        );
        assert_eq!(resolve_url(&base, "../c.zip"), "http://h:8080/a/c.zip");
        assert_eq!(
            resolve_url(&base, "./c.zip?q=1"),
            "http://h:8080/a/b/c.zip?q=1"
        );
        assert_eq!(resolve_url(&base, "/root/"), "http://h:8080/root/");
        assert_eq!(resolve_url(&base, "../../x"), "http://h:8080/x");
        assert_eq!(resolve_url(&base, "sub/"), "http://h:8080/a/b/sub/");
        assert_eq!(percent_decode("%zz%2"), "%zz%2");
        assert_eq!(percent_decode("a+b"), "a+b");
    }

    #[test]
    fn proxy_config_and_limiter_edges() {
        let p = ProxyConfig::parse("socks5h://u:p@proxy:1081").unwrap();
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 1081));
        assert_eq!(ProxyConfig::parse("http://proxy").unwrap().port, 8080);
        assert_eq!(ProxyConfig::parse("socks5://proxy").unwrap().port, 1080);
        assert!(ProxyConfig::parse("proxy:8080").is_err());
        assert!(ProxyConfig::parse("https://proxy:443").is_err());
        let dbg = format!(
            "{:?}",
            ProxyConfig::parse("http://u:secret@proxy:1").unwrap()
        );
        assert!(!dbg.contains("secret") && dbg.contains("***"), "{dbg}");
        assert!(proxy_auth_value(&ProxyConfig::parse("http://proxy:1").unwrap()).is_none());

        let limiter = RateLimiter::new(1000);
        assert_eq!(limiter.rate_bps(), 1000);
        assert!(format!("{limiter:?}").contains("1000"));
        let cancel = AtomicBool::new(false);
        limiter.acquire(500, &cancel).unwrap(); // within initial burst
        limiter.set_rate_bps(0); // unlimited
        assert_eq!(limiter.rate_bps(), 0);
        limiter.acquire(u64::MAX / 2, &cancel).unwrap();
        limiter.set_rate_bps(10);
        let cancelled = AtomicBool::new(true);
        assert!(matches!(
            limiter.acquire(10_000, &cancelled),
            Err(EngineError::Cancelled)
        ));
    }

    #[test]
    fn ctx_credentials_origin_binding() {
        let opts = DownloadOptions {
            username: Some("opt".into()),
            password: Some("pw".into()),
            ..DownloadOptions::default()
        };
        let mut ctx = Ctx::from_options(&opts, None);
        ctx.bind_credentials(&parse_url("http://urluser:urlpw@h:8080/f").unwrap());
        // Options credentials win over URL userinfo, bound to first origin.
        assert_eq!(
            ctx.credentials_for(&parse_url("http://h:8080/other").unwrap()),
            Some(("opt", "pw"))
        );
        assert_eq!(
            ctx.credentials_for(&parse_url("http://evil/f").unwrap()),
            None
        );
        assert_eq!(
            ctx.credentials_for(&parse_url("https://h:8080/f").unwrap()),
            None
        );
        // URL userinfo adopted when options carry none.
        let mut ctx = Ctx::from_options(&DownloadOptions::default(), None);
        ctx.bind_credentials(&parse_url("http://u@h/f").unwrap());
        assert_eq!(
            ctx.credentials_for(&parse_url("http://h/f").unwrap()),
            Some(("u", ""))
        );
        // No credentials at all.
        let ctx = Ctx::from_options(&DownloadOptions::default(), None);
        assert_eq!(ctx.credentials_for(&parse_url("http://h/f").unwrap()), None);
        // Explicit proxy wins in proxy_for.
        let opts = DownloadOptions {
            proxy: Some(ProxyConfig::parse("http://p:1").unwrap()),
            use_system_proxy: true,
            ..DownloadOptions::default()
        };
        let ctx = Ctx::from_options(&opts, None);
        assert_eq!(
            ctx.proxy_for(&parse_url("http://h/").unwrap())
                .unwrap()
                .host,
            "p"
        );
        assert!(ctx.throttle(123).is_ok());
    }

    #[test]
    fn digest_parse_and_response_edges() {
        assert!(parse_digest_challenge("Basic realm=\"x\"").is_none());
        assert!(parse_digest_challenge("Digest realm=\"x\"").is_none()); // no nonce
        let ch = parse_digest_challenge(
            "Digest realm=\"a, b\", nonce=abc123, qop=\"auth-int,auth\", \
             algorithm=MD5-sess, opaque=\"op\\\"q\", stale=true",
        )
        .unwrap();
        assert_eq!(ch.realm, "a, b");
        assert_eq!(ch.nonce, "abc123");
        assert_eq!(ch.opaque.as_deref(), Some("op\"q"));
        let header = digest_response("u", "p", "GET", "/f", &ch, "cn", "00000001").unwrap();
        assert!(header.contains("qop=auth"));
        assert!(header.contains("opaque=\"op\"q\""));
        assert!(header.contains("algorithm=MD5-sess"));

        let mk = |qop: Option<&str>, algorithm: Option<&str>| DigestChallenge {
            realm: "r".into(),
            nonce: "n".into(),
            qop: qop.map(|s| s.into()),
            algorithm: algorithm.map(|s| s.into()),
            opaque: None,
        };
        assert!(
            digest_response("u", "p", "GET", "/f", &mk(Some("auth-int"), None), "c", "1").is_none()
        );
        assert!(
            digest_response("u", "p", "GET", "/f", &mk(None, Some("SHA-256")), "c", "1").is_none()
        );
        let no_qop = digest_response("u", "p", "GET", "/f", &mk(None, None), "c", "1").unwrap();
        assert!(!no_qop.contains("qop=") && !no_qop.contains("algorithm="));
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(make_cnonce().len(), 16);
        assert_ne!(make_cnonce(), make_cnonce());
    }

    #[test]
    fn head_disposition_plan_state_edges() {
        let head = read_head(&mut io::Cursor::new(
            b"HTTP/1.1 200 OK\nX-A: 1\nno-colon-here\nContent-Length: 5\n\n".to_vec(),
        ))
        .unwrap();
        assert_eq!(head.status, 200);
        assert_eq!(head.get("x-a"), Some("1"));
        assert_eq!(head.get("missing"), None);
        assert!(read_head(&mut io::Cursor::new(b"garbage\r\n\r\n".to_vec())).is_err());
        assert!(read_head(&mut io::Cursor::new(Vec::new())).is_err());
        // EOF right after status line.
        let head = read_head(&mut io::Cursor::new(b"HTTP/1.1 204 No Content".to_vec())).unwrap();
        assert_eq!(head.status, 204);

        assert_eq!(
            file_name_from_disposition("attachment; filename*=UTF-8''My%20File.zip"),
            Some("My%20File.zip".into())
        );
        assert_eq!(
            file_name_from_disposition("attachment; filename*=UTF-8''"),
            None
        );
        assert_eq!(
            file_name_from_disposition("attachment; filename=\"\""),
            None
        );
        assert_eq!(file_name_from_disposition("inline"), None);
        assert_eq!(
            file_name_from_disposition("attachment; FILENAME=plain.zip"),
            Some("plain.zip".into())
        );

        assert!(plan_segments(0, 8).is_empty());
        assert_eq!(plan_segments(1, 8), vec![(0, 0)]);
        assert_eq!(plan_segments(100, 0).len(), 1);
        assert_eq!(plan_segments(100 * 1024 * 1024, 1000).len(), 32);
        let plan = plan_segments(10, 3);
        assert_eq!(plan, vec![(0, 9)]); // <256KiB per segment restraint

        let dir = std::env::temp_dir().join(format!("jdm-engine-cov-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.jdmstate");
        assert!(ResumeState::load(&path).is_none());
        std::fs::write(&path, "url=\ntotal=10\nseg=0,9,0\n").unwrap();
        assert!(ResumeState::load(&path).is_none());
        std::fs::write(&path, "url=u\ntotal=abc\nseg=0,9,0\n").unwrap();
        assert!(ResumeState::load(&path).is_none());
        std::fs::write(&path, "url=u\ntotal=10\nseg=bad\nseg=0,9\n").unwrap();
        assert!(ResumeState::load(&path).is_none());
        std::fs::write(&path, "junk\nurl=u\ntotal=10\nseg=0,9,10\n").unwrap();
        let state = ResumeState::load(&path).unwrap();
        assert!(state.is_complete() && state.downloaded() == 10);
        assert!(!ResumeState {
            url: "u".into(),
            total: 0,
            segments: vec![],
            validator: None,
        }
        .is_complete());
        // Save into a nonexistent directory errors honestly.
        assert!(state.save(&dir.join("no/such/dir/x.jdmstate")).is_err());
        assert_eq!(
            state_path_for(Path::new("/a/b.zip")),
            PathBuf::from("/a/b.zip.jdmstate")
        );

        let mut meter = SpeedMeter::default();
        assert_eq!(meter.current(), 0.0);
        assert_eq!(meter.sample(1000), 0.0); // too soon to sample
        assert!(server_name("bad_host!").is_err());
        assert!(server_name("127.0.0.1").is_ok());
        for (err, needle) in [
            (EngineError::InvalidUrl("x".into()), "invalid URL"),
            (
                EngineError::UnsupportedScheme("ftp".into()),
                "not supported",
            ),
            (
                EngineError::Http {
                    status: 404,
                    message: "gone".into(),
                },
                "HTTP 404",
            ),
            (EngineError::Tls("bad".into()), "TLS error"),
            (EngineError::Cancelled, "cancelled"),
            (EngineError::Protocol("bad".into()), "protocol error"),
        ] {
            assert!(err.to_string().contains(needle), "{err}");
        }
        let io_err: EngineError = io::Error::new(io::ErrorKind::BrokenPipe, "pipe").into();
        assert!(io_err.to_string().contains("I/O error"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- scripted local servers ----

    fn serve_handler<F>(handler: F) -> String
    where
        F: Fn(TcpStream) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(handler);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let handler = Arc::clone(&handler);
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    handler(stream);
                });
            }
        });
        format!("http://{addr}")
    }

    fn read_http_head(stream: &TcpStream) -> String {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            head.push_str(&line);
            if line == "\r\n" || line == "\n" {
                break;
            }
        }
        head
    }

    /// Serve raw responses in connection order; capture request heads.
    fn serve_script(responses: Vec<Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
        let queue = Arc::new(Mutex::new(VecDeque::from(responses)));
        let captured = Arc::new(Mutex::new(Vec::new()));
        let captured2 = Arc::clone(&captured);
        let base = serve_handler(move |mut stream| {
            let head = read_http_head(&stream);
            captured2.lock().unwrap().push(head);
            if let Some(resp) = queue.lock().unwrap().pop_front() {
                let _ = stream.write_all(&resp);
            }
        });
        (base, captured)
    }

    fn resp(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 {status} X\r\n").into_bytes();
        for (k, v) in headers {
            out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
        }
        out.extend_from_slice(b"Connection: close\r\n\r\n");
        out.extend_from_slice(body);
        out
    }
    fn cl(body: &[u8]) -> Vec<u8> {
        resp(200, &[("Content-Length", &body.len().to_string())], body)
    }
    fn dest(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("jdm-engine-cov-{}-{name}", std::process::id()))
    }

    #[test]
    fn redirect_and_auth_error_paths() {
        let opts = DownloadOptions::default();
        // Redirect loop: more than 5 redirects is a protocol error.
        let responses: Vec<Vec<u8>> = (0..8)
            .map(|_| resp(302, &[("Location", "/loop")], b""))
            .collect();
        let (base, _) = serve_script(responses);
        let err = probe_with_options(&format!("{base}/loop"), &opts).unwrap_err();
        assert!(err.to_string().contains("too many redirects"), "{err}");
        // Redirect to an unsupported scheme.
        let (base, _) = serve_script(vec![resp(302, &[("Location", "ftp://h/f")], b"")]);
        assert!(matches!(
            probe_with_options(&format!("{base}/f"), &opts),
            Err(EngineError::UnsupportedScheme(_))
        ));
        // 302 without Location is returned as-is.
        let (base, _) = serve_script(vec![
            resp(302, &[("Content-Length", "0")], b""),
            resp(302, &[("Content-Length", "0")], b""),
        ]);
        let probe = probe_with_options(&format!("{base}/f"), &opts).unwrap();
        assert_eq!(probe.status, 302);

        // Credentials never leak to a redirect target origin.
        let (base2, captured2) = serve_script(vec![resp(200, &[("Content-Length", "0")], b"")]);
        let location = format!("{base2}/file");
        let (base1, captured1) = serve_script(vec![resp(302, &[("Location", &location)], b"")]);
        let opts = DownloadOptions {
            username: Some("u".into()),
            password: Some("p".into()),
            ..DownloadOptions::default()
        };
        probe_with_options(&format!("{base1}/file"), &opts).unwrap();
        assert!(captured1.lock().unwrap()[0]
            .to_ascii_lowercase()
            .contains("authorization: basic"));
        assert!(!captured2.lock().unwrap()[0]
            .to_ascii_lowercase()
            .contains("authorization"));

        // 401 variants that cannot be answered surface as HTTP 401.
        for (name, challenge, with_creds) in [
            ("basic-nocreds", "Basic realm=\"x\"", false),
            (
                "digest-sha256",
                "Digest realm=\"r\", nonce=\"n\", algorithm=SHA-256",
                true,
            ),
            (
                "digest-auth-int",
                "Digest realm=\"r\", nonce=\"n\", qop=\"auth-int\"",
                true,
            ),
            ("digest-garbage", "Digest nonsense", true),
        ] {
            let (base, captured) = serve_script(vec![resp(
                401,
                &[("WWW-Authenticate", challenge), ("Content-Length", "0")],
                b"",
            )]);
            let opts = if with_creds {
                DownloadOptions {
                    username: Some("u".into()),
                    password: Some("p".into()),
                    ..DownloadOptions::default()
                }
            } else {
                DownloadOptions::default()
            };
            let err = probe_with_options(&format!("{base}/f"), &opts).unwrap_err();
            assert!(
                matches!(err, EngineError::Http { status: 401, .. }),
                "{name}: {err}"
            );
            assert_eq!(captured.lock().unwrap().len(), 1, "{name}");
        }
    }

    #[test]
    fn probe_fallback_paths() {
        let opts = DownloadOptions::default();
        // HEAD refused (405): size learned from 206 content-range.
        let (base, _) = serve_script(vec![
            resp(405, &[("Content-Length", "0")], b""),
            resp(
                206,
                &[
                    ("Content-Length", "1"),
                    ("Content-Range", "bytes 0-0/12345"),
                ],
                b"x",
            ),
        ]);
        let probe = probe_with_options(&format!("{base}/f"), &opts).unwrap();
        assert_eq!(probe.content_length, Some(12345));
        assert!(probe.resumable && probe.status == 206);
        // HEAD 501 + range ignored (200): size from GET content-length.
        let (base, _) = serve_script(vec![
            resp(501, &[("Content-Length", "0")], b""),
            resp(200, &[("Content-Length", "777")], b""),
        ]);
        let probe = probe_with_options(&format!("{base}/f"), &opts).unwrap();
        assert_eq!(probe.content_length, Some(777));
        assert!(!probe.resumable);
        // Unparseable content-range total: resumable, size unknown.
        let (base, _) = serve_script(vec![resp(
            206,
            &[("Content-Length", "1"), ("Content-Range", "bytes 0-0/*")],
            b"x",
        )]);
        let probe = probe_with_options(&format!("{base}/f"), &opts).unwrap();
        assert_eq!(probe.content_length, None);
        assert!(probe.accept_ranges);
        // Zero-length file: no range probe needed.
        let (base, captured) = serve_script(vec![resp(200, &[("Content-Length", "0")], b"")]);
        let probe = probe_with_options(&format!("{base}/f"), &opts).unwrap();
        assert_eq!(probe.content_length, Some(0));
        assert_eq!(captured.lock().unwrap().len(), 1);
        // Signed video CDN fixture: HEAD would 403, GET Range succeeds;
        // full signed query + browser headers must be preserved/sent.
        let (base, captured) = serve_script(vec![resp(
            206,
            &[("Content-Length", "1"), ("Content-Range", "bytes 0-0/999")],
            b"x",
        )]);
        let opts = DownloadOptions {
            referer: Some("https://www.youtube.com/watch?v=abc".into()),
            user_agent: Some("BrowserUA/1".into()),
            extra_headers: vec![
                ("cookie".into(), "SID=fixture".into()),
                ("origin".into(), "https://www.youtube.com".into()),
                ("x-evil".into(), "no".into()),
            ],
            ..DownloadOptions::default()
        };
        let probe = probe_with_options(
            &format!("{base}/videoplayback?expire=1&sig=a%2Fb&itag=18"),
            &opts,
        )
        .unwrap();
        assert_eq!(probe.content_length, Some(999));
        let req = captured.lock().unwrap()[0].clone();
        assert!(
            req.starts_with("GET /videoplayback?expire=1&sig=a%2Fb&itag=18 "),
            "{req}"
        );
        let low = req.to_ascii_lowercase();
        for h in [
            "range: bytes=0-0",
            "cookie: sid=fixture",
            "origin: https://www.youtube.com",
            "referer: https://www.youtube.com/watch?v=abc",
            "user-agent: browserua/1",
        ] {
            assert!(low.contains(h), "missing {h} in {req}");
        }
        assert!(!low.contains("x-evil"));
        // GET 404 is an error without a retry.
        let (base, captured) = serve_script(vec![resp(404, &[("Content-Length", "0")], b"")]);
        assert!(matches!(
            probe_with_options(&format!("{base}/f"), &opts),
            Err(EngineError::Http { status: 404, .. })
        ));
        assert_eq!(captured.lock().unwrap().len(), 1);
    }

    #[test]
    fn download_single_error_paths() {
        let opts = DownloadOptions::default();
        // Chunked body with extensions + trailer downloads fine.
        let (base, _) = serve_script(vec![
            resp(200, &[], b""), // range probe, no length
            resp(
                200,
                &[("Transfer-Encoding", "chunked")],
                b"3;ext=1\r\nabc\r\n0\r\nX-Trailer: 1\r\n\r\n",
            ),
        ]);
        let d = dest("chunked-ok");
        let out = download(&format!("{base}/f"), &d, &opts, |_, _, _| {}).unwrap();
        assert_eq!(out.downloaded, 3);
        assert_eq!(std::fs::read(&d).unwrap(), b"abc");
        // Bad chunk size and EOF inside a chunk are errors.
        for (name, body) in [
            ("chunk-bad", &b"zz\r\nabc\r\n"[..]),
            ("chunk-eof", &b"a\r\nabc"[..]),
            ("chunk-empty", &b""[..]),
        ] {
            let (base, _) = serve_script(vec![
                resp(200, &[], b""),
                resp(200, &[("Transfer-Encoding", "chunked")], body),
            ]);
            let result = download(&format!("{base}/f"), &dest(name), &opts, |_, _, _| {});
            if name == "chunk-empty" {
                assert_eq!(result.unwrap().downloaded, 0);
            } else {
                assert!(result.is_err(), "{name}");
            }
        }
        // Declared length longer than body: incomplete error.
        let (base, _) = serve_script(vec![
            resp(200, &[("Content-Length", "100")], b""),
            resp(200, &[("Content-Length", "100")], b"0123456789"),
        ]);
        let err = download(
            &format!("{base}/f"),
            &dest("incomplete"),
            &opts,
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(err.to_string().contains("incomplete: 10/100"), "{err}");
        // GET 500 after a good probe.
        let (base, _) = serve_script(vec![
            resp(200, &[("Content-Length", "10")], b""),
            resp(500, &[("Content-Length", "0")], b""),
        ]);
        assert!(matches!(
            download(&format!("{base}/f"), &dest("get500"), &opts, |_, _, _| {}),
            Err(EngineError::Http { status: 500, .. })
        ));
        // Cancelled before the body read.
        let (base, _) = serve_script(vec![
            resp(200, &[("Content-Length", "10")], b""),
            cl(b"0123456789"),
        ]);
        let opts = DownloadOptions {
            cancel: Arc::new(AtomicBool::new(true)),
            ..DownloadOptions::default()
        };
        assert!(matches!(
            download(
                &format!("{base}/f"),
                &dest("cancel-single"),
                &opts,
                |_, _, _| {}
            ),
            Err(EngineError::Cancelled)
        ));
        // 204 GET: no body, zero downloaded, success.
        let (base, _) = serve_script(vec![
            resp(200, &[], b""),
            resp(204, &[("Content-Length", "10")], b"0123456789"),
        ]);
        let out = download(
            &format!("{base}/f"),
            &dest("no-content"),
            &DownloadOptions::default(),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(out.downloaded, 0);
    }

    #[test]
    fn download_segmented_error_paths() {
        let range_probe = resp(
            206,
            &[("Content-Length", "1"), ("Content-Range", "bytes 0-0/1000")],
            b"x",
        );
        let opts = DownloadOptions {
            connections: 1,
            ..DownloadOptions::default()
        };
        // Worker range request refused with 200.
        let (base, _) = serve_script(vec![
            range_probe.clone(),
            resp(200, &[("Content-Length", "1000")], &[7u8; 1000]),
        ]);
        let d = dest("seg-refused");
        let err = download(&format!("{base}/f"), &d, &opts, |_, _, _| {}).unwrap_err();
        assert!(err.to_string().contains("range request refused"), "{err}");
        let _ = std::fs::remove_file(state_path_for(&d));
        // Worker connection closes early.
        let (base, _) = serve_script(vec![
            range_probe.clone(),
            resp(206, &[("Content-Length", "1000")], &[7u8; 10]),
        ]);
        let d = dest("seg-early");
        let err = download(&format!("{base}/f"), &d, &opts, |_, _, _| {}).unwrap_err();
        assert!(err.to_string().contains("closed early"), "{err}");
        // Resume state was persisted for the failed download.
        assert!(state_path_for(&d).exists());
        let _ = std::fs::remove_file(state_path_for(&d));
        // Cancelled segmented download.
        let (base, _) = serve_script(vec![
            range_probe,
            resp(206, &[("Content-Length", "1000")], &[7u8; 1000]),
        ]);
        let opts = DownloadOptions {
            connections: 1,
            cancel: Arc::new(AtomicBool::new(true)),
            ..DownloadOptions::default()
        };
        let d = dest("seg-cancel");
        assert!(matches!(
            download(&format!("{base}/f"), &d, &opts, |_, _, _| {}),
            Err(EngineError::Cancelled)
        ));
        let _ = std::fs::remove_file(state_path_for(&d));
    }

    #[test]
    fn proxy_connect_error_paths() {
        // CONNECT refused (407), with Proxy-Authorization sent.
        let (base, captured) = serve_script(vec![resp(407, &[("Content-Length", "0")], b"")]);
        let proxy =
            ProxyConfig::parse(&format!("http://u:p@{}", &base["http://".len()..])).unwrap();
        let opts = DownloadOptions {
            proxy: Some(proxy),
            ..DownloadOptions::default()
        };
        let err = probe_with_options("https://example.com:8443/f", &opts).unwrap_err();
        assert!(
            matches!(err, EngineError::Http { status: 407, .. }),
            "{err}"
        );
        let head = captured.lock().unwrap()[0].clone();
        assert!(head.starts_with("CONNECT example.com:8443"), "{head}");
        assert!(head
            .to_ascii_lowercase()
            .contains("proxy-authorization: basic"));

        // Garbage status line / immediate close / oversized head.
        for (name, raw) in [
            ("garbage", b"HELLO THERE\r\n\r\n".to_vec()),
            ("closed", Vec::new()),
            ("huge", vec![b'a'; 70 * 1024]),
        ] {
            let (base, _) = serve_script(vec![raw]);
            let proxy =
                ProxyConfig::parse(&format!("http://{}", &base["http://".len()..])).unwrap();
            let opts = DownloadOptions {
                proxy: Some(proxy),
                ..DownloadOptions::default()
            };
            let err = probe_with_options("https://example.com/f", &opts).unwrap_err();
            assert!(matches!(err, EngineError::Protocol(_)), "{name}: {err}");
        }

        // CONNECT succeeds but TLS server name is invalid.
        let (base, _) = serve_script(vec![resp(200, &[], b"")]);
        let proxy = ProxyConfig::parse(&format!("http://{}", &base["http://".len()..])).unwrap();
        let opts = DownloadOptions {
            proxy: Some(proxy),
            ..DownloadOptions::default()
        };
        let err = probe_with_options("https://bad_host!/f", &opts).unwrap_err();
        assert!(matches!(err, EngineError::Tls(_)), "{err}");
    }

    fn socks_read_greeting(stream: &mut TcpStream) {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).unwrap();
        let mut methods = vec![0u8; head[1] as usize];
        stream.read_exact(&mut methods).unwrap();
    }
    fn socks_read_connect(stream: &mut TcpStream) -> u8 {
        let mut head = [0u8; 4];
        stream.read_exact(&mut head).unwrap();
        let addr_len = match head[3] {
            1 => 4,
            4 => 16,
            3 => {
                let mut len = [0u8; 1];
                stream.read_exact(&mut len).unwrap();
                len[0] as usize
            }
            _ => 0,
        };
        let mut rest = vec![0u8; addr_len + 2];
        stream.read_exact(&mut rest).unwrap();
        head[3]
    }
    fn socks_opts(base: &str, userinfo: &str) -> DownloadOptions {
        DownloadOptions {
            proxy: Some(
                ProxyConfig::parse(&format!("socks5://{userinfo}{}", &base["http://".len()..]))
                    .unwrap(),
            ),
            ..DownloadOptions::default()
        }
    }

    #[test]
    fn socks5_error_paths() {
        // Bad version, no acceptable method, unexpected method.
        for reply in [[4u8, 0], [5, 0xff], [5, 0x01]] {
            let base = serve_handler(move |mut stream| {
                socks_read_greeting(&mut stream);
                let _ = stream.write_all(&reply);
            });
            let err =
                probe_with_options("http://example.com/f", &socks_opts(&base, "")).unwrap_err();
            assert!(matches!(err, EngineError::Protocol(_)), "{reply:?}: {err}");
        }
        // Auth failure -> HTTP 407.
        let base = serve_handler(|mut stream| {
            socks_read_greeting(&mut stream);
            let _ = stream.write_all(&[5, 2]);
            let mut auth_head = [0u8; 2];
            if stream.read_exact(&mut auth_head).is_ok() {
                let mut rest = vec![0u8; auth_head[1] as usize + 1];
                let _ = stream.read_exact(&mut rest);
                let plen = *rest.last().unwrap() as usize;
                let mut pass = vec![0u8; plen];
                let _ = stream.read_exact(&mut pass);
            }
            let _ = stream.write_all(&[1, 1]);
        });
        let err =
            probe_with_options("http://example.com/f", &socks_opts(&base, "u:p@")).unwrap_err();
        assert!(
            matches!(err, EngineError::Http { status: 407, .. }),
            "{err}"
        );
        // Credentials longer than 255 bytes refused client-side.
        let base = serve_handler(|mut stream| {
            socks_read_greeting(&mut stream);
            let _ = stream.write_all(&[5, 2]);
            std::thread::sleep(Duration::from_millis(200));
        });
        let long_user = "u".repeat(256);
        let err = probe_with_options(
            "http://example.com/f",
            &socks_opts(&base, &format!("{long_user}:p@")),
        )
        .unwrap_err();
        assert!(err.to_string().contains("credentials too long"), "{err}");
        // Host name longer than 255 bytes refused client-side.
        let base = serve_handler(|mut stream| {
            socks_read_greeting(&mut stream);
            let _ = stream.write_all(&[5, 0]);
            std::thread::sleep(Duration::from_millis(200));
        });
        let long_host = format!("{}.com", "a".repeat(256));
        let err = probe_with_options(&format!("http://{long_host}/f"), &socks_opts(&base, ""))
            .unwrap_err();
        assert!(err.to_string().contains("host name too long"), "{err}");
        // Connect reply code != 0; bad bound address type; bad reply version.
        for (name, reply) in [
            ("refused", vec![5u8, 5, 0, 1, 127, 0, 0, 1, 0, 80]),
            ("bad-atyp", vec![5u8, 0, 0, 9]),
            ("bad-version", vec![4u8, 0, 0, 1, 127, 0, 0, 1, 0, 80]),
        ] {
            let base = serve_handler(move |mut stream| {
                socks_read_greeting(&mut stream);
                let _ = stream.write_all(&[5, 0]);
                socks_read_connect(&mut stream);
                let _ = stream.write_all(&reply);
            });
            let err =
                probe_with_options("http://example.com/f", &socks_opts(&base, "")).unwrap_err();
            assert!(matches!(err, EngineError::Protocol(_)), "{name}: {err}");
        }
    }

    #[test]
    fn socks5_success_bound_address_forms() {
        // Domain-form bound address, then a plain HTTP HEAD response.
        let base = serve_handler(|mut stream| {
            socks_read_greeting(&mut stream);
            let _ = stream.write_all(&[5, 0]);
            assert_eq!(socks_read_connect(&mut stream), 3); // domain target
            let _ = stream.write_all(&[5, 0, 0, 3, 3, b'a', b'b', b'c', 0, 80]);
            let _ = read_http_head(&stream);
            let _ = stream.write_all(&resp(200, &[("Content-Length", "0")], b""));
        });
        let probe = probe_with_options("http://example.com/f", &socks_opts(&base, "")).unwrap();
        assert_eq!(probe.status, 200);
        // IPv6 target + IPv6 bound address.
        let base = serve_handler(|mut stream| {
            socks_read_greeting(&mut stream);
            let _ = stream.write_all(&[5, 0]);
            assert_eq!(socks_read_connect(&mut stream), 4);
            let mut reply = vec![5u8, 0, 0, 4];
            reply.extend_from_slice(&[0u8; 16]);
            reply.extend_from_slice(&[0, 80]);
            let _ = stream.write_all(&reply);
            let _ = read_http_head(&stream);
            let _ = stream.write_all(&resp(200, &[("Content-Length", "0")], b""));
        });
        let probe = probe_with_options("http://[::1]:9/f", &socks_opts(&base, "")).unwrap();
        assert_eq!(probe.status, 200);
        // IPv4 target.
        let base = serve_handler(|mut stream| {
            socks_read_greeting(&mut stream);
            let _ = stream.write_all(&[5, 0]);
            assert_eq!(socks_read_connect(&mut stream), 1);
            let _ = stream.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 80]);
            let _ = read_http_head(&stream);
            let _ = stream.write_all(&resp(200, &[("Content-Length", "0")], b""));
        });
        let probe = probe_with_options("http://127.0.0.1:9/f", &socks_opts(&base, "")).unwrap();
        assert_eq!(probe.status, 200);
    }
}
