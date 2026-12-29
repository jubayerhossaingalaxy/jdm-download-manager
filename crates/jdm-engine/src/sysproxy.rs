//! System proxy resolution (Phase 4), clean-room, dependency-free.
//!
//! Resolution order for a target URL:
//! 1. Environment: `HTTP_PROXY`/`HTTPS_PROXY` (per scheme), then
//!    `ALL_PROXY`; names are matched case-insensitively (lowercase
//!    spelling wins when both are set, following the curl convention
//!    for `http_proxy`). `NO_PROXY` bypasses.
//! 2. PAC (proxy auto-config): `PAC_URL`/`pac_url` from the
//!    environment, or the WinINET `AutoConfigURL` registry value.
//!    The script is fetched (`http://`/`file://`, cached 5 minutes;
//!    `https://` PAC URLs are an honest limit — no TLS client is
//!    spun up for this) and evaluated by the dependency-free
//!    `FindProxyForURL` subset interpreter below (no JS engine).
//!    A PAC result wins over the manual registry proxy; a fetch or
//!    evaluation failure falls back to it. An explicit PAC `DIRECT`
//!    is honoured and does not fall back.
//! 3. On Windows only, when the above yield nothing: the per-user
//!    WinINET settings under
//!    `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet
//!    Settings` (`ProxyEnable`, `ProxyServer`, `ProxyOverride`),
//!    read with minimal advapi32 FFI — no `windows` crate dependency
//!    in the engine. `NO_PROXY` and `ProxyOverride` both bypass
//!    (`ProxyOverride` applies to the manual proxy only; a PAC
//!    script decides for itself, while an explicit `NO_PROXY`
//!    still wins over everything).
//!
//! `localhost`, `127.0.0.1` and `::1` always bypass (curl/browser
//! behaviour).
//!
//! The pure core ([`resolve_system_proxy`]) takes an injected env
//! lookup and registry snapshot so it is fully unit-testable.

use crate::{parse_url, ParsedUrl, ProxyConfig, ProxyKind};
use std::net::IpAddr;

/// Resolve the system proxy for `url` from the live environment (and,
/// on Windows, the registry). `None` = connect directly. An
/// unparseable URL or proxy value also yields `None`.
pub fn system_proxy_for(url: &str) -> Option<ProxyConfig> {
    let parsed = parse_url(url).ok()?;
    system_proxy_for_parsed(&parsed)
}

pub(crate) fn system_proxy_for_parsed(url: &ParsedUrl) -> Option<ProxyConfig> {
    let env = |name: &str| std::env::var(name).ok();
    #[cfg(windows)]
    let mut registry = windows_registry::read();
    #[cfg(not(windows))]
    let mut registry: Option<RegistryProxy> = None;
    // Live PAC fetch (the pure core below only evaluates script
    // text). Environment PAC_URL wins over the registry
    // AutoConfigURL; fetching is cached, size-capped and timed out.
    let pac_url = env_lookup(&env, "pac_url")
        .or_else(|| registry.as_ref().and_then(|r| r.auto_config_url.clone()));
    if let Some(pac_url) = pac_url {
        if let Some(script) = fetch_pac_cached(&pac_url) {
            let reg = registry.get_or_insert_with(RegistryProxy::default);
            reg.auto_config_url = Some(pac_url);
            reg.pac_script = Some(script);
        }
    }
    resolve_system_proxy(url, &env, registry.as_ref())
}

/// Snapshot of the WinINET per-user proxy settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RegistryProxy {
    /// Raw `ProxyServer` value: `host:port` or
    /// `http=host:port;https=host:port;socks=host:port`.
    pub server: String,
    /// Raw `ProxyOverride` bypass list (`;`-separated, may contain
    /// `<local>`).
    pub override_list: String,
    /// Raw `AutoConfigURL` value (PAC script URL), if configured.
    pub auto_config_url: Option<String>,
    /// Fetched PAC script text. The live layer fills this in from
    /// `auto_config_url` (or the `PAC_URL` env var); the pure core
    /// only evaluates it, never fetches.
    pub pac_script: Option<String>,
}

/// Pure resolution core. `env` looks up a variable by exact name;
/// case-insensitive matching is done here by trying both spellings.
pub(crate) fn resolve_system_proxy(
    url: &ParsedUrl,
    env: &dyn Fn(&str) -> Option<String>,
    registry: Option<&RegistryProxy>,
) -> Option<ProxyConfig> {
    resolve_system_proxy_ctx(url, env, registry, &PacContext::live())
}

/// [`resolve_system_proxy`] with an injected PAC context (clock /
/// DNS), so PAC behaviour is deterministic under test.
pub(crate) fn resolve_system_proxy_ctx(
    url: &ParsedUrl,
    env: &dyn Fn(&str) -> Option<String>,
    registry: Option<&RegistryProxy>,
    pac_ctx: &PacContext<'_>,
) -> Option<ProxyConfig> {
    let host = url.host.to_ascii_lowercase();
    if is_loopback(&host) {
        return None;
    }
    let no_proxy = env_lookup(env, "no_proxy");
    if let Some(list) = &no_proxy {
        if bypass_matches(list, ',', &host, url.port) {
            return None;
        }
    }
    // 1. Environment, per scheme then ALL_PROXY.
    let scheme_var = if url.scheme == "https" {
        "https_proxy"
    } else {
        "http_proxy"
    };
    if let Some(value) = env_lookup(env, scheme_var).or_else(|| env_lookup(env, "all_proxy")) {
        if let Some(proxy) = parse_proxy_value(&value) {
            return Some(proxy);
        }
        // Set but unusable: fall through to the registry rather than
        // silently going direct.
    }
    // 2. PAC script (registry AutoConfigURL / PAC_URL env, fetched
    //    by the live layer into `pac_script`). An explicit DIRECT
    //    is final; only a broken/unusable script falls through to
    //    the manual registry proxy.
    let registry = registry?;
    if let Some(script) = &registry.pac_script {
        match evaluate_pac(script, url, pac_ctx) {
            PacDecision::Direct => return None,
            PacDecision::Proxy(proxy) => return Some(proxy),
            PacDecision::Invalid => {}
        }
    }
    // 3. Windows registry manual settings.
    if bypass_matches(&registry.override_list, ';', &host, url.port) {
        return None;
    }
    parse_registry_server(&registry.server, &url.scheme)
}

/// Case-insensitive env lookup: lowercase spelling first (curl
/// convention), then uppercase. Empty/whitespace counts as unset.
fn env_lookup(env: &dyn Fn(&str) -> Option<String>, lower_name: &str) -> Option<String> {
    let upper = lower_name.to_ascii_uppercase();
    for name in [lower_name, upper.as_str()] {
        if let Some(value) = env(name) {
            let value = value.trim().to_string();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1" || host == "::1"
}

/// Does any entry of a bypass list match `host`/`port`?
///
/// Entry forms (comma-separated for `NO_PROXY`, semicolon-separated
/// for `ProxyOverride`):
/// - `*` matches everything.
/// - `<local>` matches dot-less host names (intranet; WinINET form).
/// - `example.com` and `.example.com` both match `example.com` and
///   any subdomain (`www.example.com`) — the proxy-from-env
///   convention. An optional `:port` suffix restricts the match to
///   that target port.
/// - IP literals match exactly only. CIDR entries are not supported
///   (honest limit) and simply never match.
pub(crate) fn bypass_matches(list: &str, separator: char, host: &str, port: u16) -> bool {
    let host = host.trim_end_matches('.');
    list.split(separator).any(|raw| {
        let entry = raw.trim().to_ascii_lowercase();
        if entry.is_empty() {
            return false;
        }
        if entry == "*" {
            return true;
        }
        if entry == "<local>" {
            return !host.contains('.') && host.parse::<IpAddr>().is_err();
        }
        // Split an optional :port (not for bare IPv6 literals).
        let (entry_host, entry_port) = split_entry_port(&entry);
        if let Some(p) = entry_port {
            if p != port {
                return false;
            }
        }
        // WinINET writes "*.local" where NO_PROXY writes ".local".
        let entry_host = entry_host
            .trim_start_matches("*.")
            .trim_start_matches('.')
            .trim_end_matches('.')
            .trim_start_matches('[')
            .trim_end_matches(']');
        if entry_host.is_empty() {
            return false;
        }
        if host.parse::<IpAddr>().is_ok() || entry_host.parse::<IpAddr>().is_ok() {
            return host == entry_host;
        }
        host == entry_host
            || host
                .strip_suffix(entry_host)
                .map(|prefix| prefix.ends_with('.'))
                .unwrap_or(false)
    })
}

fn split_entry_port(entry: &str) -> (&str, Option<u16>) {
    if let Some(rest) = entry.strip_prefix('[') {
        // [::1] or [::1]:8080
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail.strip_prefix(':').and_then(|p| p.parse().ok());
            return (host, port);
        }
        return (entry, None);
    }
    // Only split when there is exactly one colon (host:port); a bare
    // IPv6 literal has several and is kept whole.
    if entry.matches(':').count() == 1 {
        if let Some((host, p)) = entry.split_once(':') {
            if let Ok(port) = p.parse::<u16>() {
                return (host, Some(port));
            }
        }
    }
    (entry, None)
}

/// Parse an env proxy value: `http://[user:pass@]host[:port]`,
/// `socks5://…`, or bare `[user:pass@]host[:port]` (assumed HTTP).
fn parse_proxy_value(value: &str) -> Option<ProxyConfig> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.contains("://") {
        return ProxyConfig::parse(value).ok();
    }
    ProxyConfig::parse(&format!("http://{value}")).ok()
}

/// Parse the WinINET `ProxyServer` value for one scheme. Forms:
/// `host:port` (all schemes, HTTP proxy) or
/// `http=host:port;https=host:port;ftp=…;socks=host:port`. When
/// per-scheme entries exist but none covers `scheme`, WinINET goes
/// direct for that scheme — except a `socks=` entry, which we use as
/// the fallback (SOCKS carries any scheme).
fn parse_registry_server(server: &str, scheme: &str) -> Option<ProxyConfig> {
    let server = server.trim();
    if server.is_empty() {
        return None;
    }
    if !server.contains('=') {
        return parse_proxy_value(server);
    }
    let mut socks: Option<String> = None;
    for part in server.split(';') {
        let Some((proto, value)) = part.split_once('=') else {
            continue;
        };
        let proto = proto.trim().to_ascii_lowercase();
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        if proto == scheme {
            return parse_proxy_value(value);
        }
        if proto == "socks" {
            socks = Some(value.to_string());
        }
    }
    let value = socks?;
    if value.contains("://") {
        ProxyConfig::parse(&value).ok()
    } else {
        // Bare host:port from a socks= entry is a SOCKS5 proxy
        // (WinINET's "socks" means SOCKS4/5; our client speaks 5).
        let mut proxy = parse_proxy_value(&value)?;
        proxy.kind = ProxyKind::Socks5;
        if !value.rsplit('@').next().unwrap_or("").contains(':') {
            proxy.port = 1080;
        }
        Some(proxy)
    }
}

// ------------------------------------------------------------ PAC
//
// Dependency-free proxy auto-config support (clean-room, own code).
// This is a deliberately small JavaScript subset interpreter, not a
// JS engine: enough for real-world `FindProxyForURL(url, host)`
// scripts — `var`/`let`/`const`, assignment (`=`, `+=`, …),
// `if`/`else`, `while`/`for`, `return`, helper functions, ternary,
// logical/comparison/arithmetic operators, string concatenation,
// common string methods, and the standard PAC helper functions
// (`isPlainHostName`, `dnsDomainIs`, `localHostOrDomainIs`,
// `isInNet`, `shExpMatch`, `weekdayRange`, `timeRange`,
// `dateRange`, `dnsResolve`, `myIpAddress`, …). Regex literals,
// objects/classes, and template-literal interpolation are NOT
// supported; a script using them fails evaluation and resolution
// falls back to the manual registry proxy instead of guessing.
// Execution is bounded (script size, step count, call depth) so a
// hostile or broken PAC cannot hang a download.

use std::collections::HashMap;
use std::net::{Ipv4Addr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAC_MAX_SCRIPT: usize = 1024 * 1024;
const PAC_MAX_STEPS: usize = 200_000;
const PAC_MAX_DEPTH: usize = 32;

/// Outcome of evaluating a PAC script for one URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PacDecision {
    /// Script said `DIRECT` (final; no manual-proxy fallback).
    Direct,
    /// First usable entry of the returned proxy chain.
    Proxy(ProxyConfig),
    /// Script missing/broken/returned nothing usable; caller may
    /// fall back to the manual proxy settings.
    Invalid,
}

/// Broken-down wall-clock time for PAC date/time helpers.
/// `weekday`: 0 = Sunday. `month`: 1–12.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PacDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl PacDateTime {
    fn from_unix_utc(secs: i64) -> Self {
        let days = secs.div_euclid(86_400);
        let tod = secs.rem_euclid(86_400);
        // Civil-from-days algorithm (public-domain arithmetic):
        // days since 1970-01-01 -> (year, month, day).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (if month <= 2 { y + 1 } else { y }) as i32;
        // 1970-01-01 was a Thursday (weekday 4).
        let weekday = (days + 4).rem_euclid(7) as u32;
        PacDateTime {
            year,
            month,
            day,
            weekday,
            hour: (tod / 3600) as u32,
            minute: ((tod % 3600) / 60) as u32,
            second: (tod % 60) as u32,
        }
    }
}

/// Injected environment for PAC evaluation: clock, DNS, own IP.
/// Tests supply fixed values; [`PacContext::live`] uses the real
/// system (local time on Windows via `GetLocalTime`, UTC elsewhere
/// — an honest limit on non-Windows; DNS/my-IP are only touched if
/// the script actually calls those helpers).
pub(crate) struct PacContext<'a> {
    pub now: PacDateTime,
    pub gmt_now: PacDateTime,
    pub dns: &'a dyn Fn(&str) -> Option<Ipv4Addr>,
    pub my_ip: Option<Ipv4Addr>,
    /// When true and `my_ip` is `None`, `myIpAddress()` probes the
    /// OS routing table live (UDP connect, no packet sent).
    pub live_my_ip: bool,
}

fn live_dns_resolve(host: &str) -> Option<Ipv4Addr> {
    (host, 0u16)
        .to_socket_addrs()
        .ok()?
        .find_map(|addr| match addr.ip() {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        })
}

fn live_my_ip() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // UDP connect only picks a route/interface; nothing is sent.
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(v4) => Some(v4),
        IpAddr::V6(_) => None,
    }
}

impl PacContext<'static> {
    pub(crate) fn live() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let gmt_now = PacDateTime::from_unix_utc(secs);
        #[cfg(windows)]
        let now = windows_registry::local_now()
            .map(
                |(year, month, day, weekday, hour, minute, second)| PacDateTime {
                    year,
                    month,
                    day,
                    weekday,
                    hour,
                    minute,
                    second,
                },
            )
            .unwrap_or(gmt_now);
        #[cfg(not(windows))]
        let now = gmt_now;
        PacContext {
            now,
            gmt_now,
            dns: &live_dns_resolve,
            my_ip: None,
            live_my_ip: true,
        }
    }
}

/// Evaluate `script`'s `FindProxyForURL` (or `FindProxyForURLEx`)
/// for `url`. Never panics on bad input; anything unusable is
/// [`PacDecision::Invalid`].
pub(crate) fn evaluate_pac(script: &str, url: &ParsedUrl, ctx: &PacContext<'_>) -> PacDecision {
    if script.len() > PAC_MAX_SCRIPT || script.trim().is_empty() {
        return PacDecision::Invalid;
    }
    let Some(tokens) = pac_lex(script) else {
        return PacDecision::Invalid;
    };
    let mut parser = PacParser { tokens, pos: 0 };
    let Some(program) = parser.parse_program() else {
        return PacDecision::Invalid;
    };
    let mut interp = PacInterp {
        ctx,
        functions: HashMap::new(),
        steps: 0,
        depth: 0,
    };
    let mut globals: HashMap<String, PacValue> = HashMap::new();
    for stmt in &program {
        if let PacStmt::Function(name, params, body) = stmt {
            interp
                .functions
                .insert(name.clone(), (params.clone(), body.clone()));
        }
    }
    // Run top-level statements (global `var`s PACs rely on), then
    // call the entry point. A top-level failure is not fatal if the
    // entry point still works, mirroring browser leniency poorly —
    // no: a broken script is Invalid, we do not guess.
    let mut scopes = vec![std::mem::take(&mut globals)];
    for stmt in &program {
        if matches!(stmt, PacStmt::Function(..)) {
            continue;
        }
        match interp.exec(stmt, &mut scopes) {
            Some(PacFlow::Normal) | Some(PacFlow::Return(_)) => {}
            _ => return PacDecision::Invalid,
        }
    }
    let entry = if interp.functions.contains_key("FindProxyForURL") {
        "FindProxyForURL"
    } else if interp.functions.contains_key("FindProxyForURLEx") {
        "FindProxyForURLEx"
    } else {
        return PacDecision::Invalid;
    };
    let url_text = format!(
        "{}://{}{}",
        url.scheme,
        url.authority_omit_default(),
        url.path
    );
    let host = url.host.to_ascii_lowercase();
    let args = vec![PacValue::Str(url_text), PacValue::Str(host)];
    match interp.call_user(entry, args, &mut scopes) {
        Some(PacValue::Str(result)) => parse_pac_result(&result),
        _ => PacDecision::Invalid,
    }
}

/// Parse a PAC return string: `DIRECT`, `PROXY host:port`,
/// `SOCKS host:port`, `SOCKS4/SOCKS5 host:port`, `HTTP host:port`,
/// chains separated by `;` (first usable entry wins; `HTTPS`
/// proxy entries are skipped — TLS-to-proxy is unsupported).
/// `SOCKS4` maps to our SOCKS5 client (no SOCKS4 client exists).
pub(crate) fn parse_pac_result(result: &str) -> PacDecision {
    for entry in result.split(';') {
        let mut parts = entry.split_whitespace();
        let Some(keyword) = parts.next() else {
            continue;
        };
        match keyword.to_ascii_uppercase().as_str() {
            "DIRECT" => return PacDecision::Direct,
            "PROXY" | "HTTP" => {
                if let Some(proxy) = parts.next().and_then(parse_proxy_value) {
                    let mut proxy = proxy;
                    proxy.kind = ProxyKind::Http;
                    return PacDecision::Proxy(proxy);
                }
            }
            "SOCKS" | "SOCKS4" | "SOCKS5" => {
                if let Some(target) = parts.next() {
                    if let Some(mut proxy) = parse_proxy_value(target) {
                        proxy.kind = ProxyKind::Socks5;
                        if !target.rsplit('@').next().unwrap_or("").contains(':') {
                            proxy.port = 1080;
                        }
                        return PacDecision::Proxy(proxy);
                    }
                }
            }
            _ => continue,
        }
    }
    PacDecision::Invalid
}

// ------------------------------------------------- PAC fetch (live)

fn fetch_pac_cached(url: &str) -> Option<String> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some((at, script)) = map.get(url) {
            if at.elapsed() < Duration::from_secs(300) {
                return Some(script.clone());
            }
        }
    }
    let script = fetch_pac_script(url, 3)?;
    if let Ok(mut map) = cache.lock() {
        if map.len() >= 8 {
            map.clear();
        }
        map.insert(url.to_string(), (Instant::now(), script.clone()));
    }
    Some(script)
}

/// Fetch PAC script text from `http://` or `file://` (or a plain
/// local path). `https://` is not fetched (honest limit). Size
/// capped, timed out, at most `redirects` HTTP redirects.
fn fetch_pac_script(url: &str, redirects: u32) -> Option<String> {
    let url = url.trim();
    if let Some(rest) = url.strip_prefix("file://") {
        let mut path = percent_decode(rest.strip_prefix("localhost").unwrap_or(rest));
        // file:///C:/x -> /C:/x on Windows; drop the leading slash.
        if path.len() > 2 && path.starts_with('/') && path.as_bytes()[2] == b':' {
            path.remove(0);
        }
        let bytes = std::fs::read(&path).ok()?;
        if bytes.len() > PAC_MAX_SCRIPT {
            return None;
        }
        return Some(String::from_utf8_lossy(&bytes).into_owned());
    }
    if !url.contains("://") {
        // Plain local path some setups write into AutoConfigURL.
        let bytes = std::fs::read(url).ok()?;
        if bytes.len() > PAC_MAX_SCRIPT {
            return None;
        }
        return Some(String::from_utf8_lossy(&bytes).into_owned());
    }
    let parsed = parse_url(url).ok()?;
    if parsed.scheme != "http" {
        return None;
    }
    let addr = (parsed.host.as_str(), parsed.port)
        .to_socket_addrs()
        .ok()?
        .next()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .ok()?;
    use std::io::{Read, Write};
    let request = format!(
        "GET {} HTTP/1.0\r\nHost: {}\r\nAccept: application/x-ns-proxy-autoconfig, */*\r\nConnection: close\r\n\r\n",
        parsed.path,
        parsed.authority()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.len() > PAC_MAX_SCRIPT + 64 * 1024 {
            return None;
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, i + 4))
        .or_else(|| {
            raw.windows(2)
                .position(|w| w == b"\n\n")
                .map(|i| (i, i + 2))
        })?;
    let headers = String::from_utf8_lossy(&raw[..split.0]).into_owned();
    let body = &raw[split.1..];
    let status: u32 = headers
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    if (300..400).contains(&status) {
        if redirects == 0 {
            return None;
        }
        let location = headers.lines().skip(1).find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("location")
                .then(|| value.trim().to_string())
        })?;
        let next = if location.contains("://") {
            location
        } else {
            let path = location.strip_prefix('/')?;
            format!("http://{}/{path}", parsed.authority())
        };
        return fetch_pac_script(&next, redirects - 1);
    }
    if status != 200 {
        return None;
    }
    let chunked = headers.lines().skip(1).any(|line| {
        line.to_ascii_lowercase().starts_with("transfer-encoding:")
            && line.to_ascii_lowercase().contains("chunked")
    });
    let decoded;
    let body: &[u8] = if chunked {
        decoded = decode_chunked(body)?;
        &decoded
    } else {
        body
    };
    if body.len() > PAC_MAX_SCRIPT {
        return None;
    }
    Some(String::from_utf8_lossy(body).into_owned())
}

fn decode_chunked(body: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = body;
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size_text = std::str::from_utf8(&rest[..line_end]).ok()?;
        let size = usize::from_str_radix(size_text.trim().split(';').next()?.trim(), 16).ok()?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            return Some(out);
        }
        if rest.len() < size + 2 || out.len() + size > PAC_MAX_SCRIPT {
            return None;
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ------------------------------------------------------ PAC values

#[derive(Debug, Clone, PartialEq)]
enum PacValue {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Array(Vec<PacValue>),
}

impl PacValue {
    fn truthy(&self) -> bool {
        match self {
            PacValue::Undefined | PacValue::Null => false,
            PacValue::Bool(b) => *b,
            PacValue::Num(n) => *n != 0.0 && !n.is_nan(),
            PacValue::Str(s) => !s.is_empty(),
            PacValue::Array(_) => true,
        }
    }
    fn to_num(&self) -> f64 {
        match self {
            PacValue::Num(n) => *n,
            PacValue::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            PacValue::Null => 0.0,
            PacValue::Str(s) => s.trim().parse().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }
    fn to_str(&self) -> String {
        match self {
            PacValue::Undefined => "undefined".to_string(),
            PacValue::Null => "null".to_string(),
            PacValue::Bool(b) => b.to_string(),
            PacValue::Num(n) => {
                if n.is_nan() {
                    "NaN".to_string()
                } else if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            PacValue::Str(s) => s.clone(),
            PacValue::Array(items) => items
                .iter()
                .map(|v| v.to_str())
                .collect::<Vec<_>>()
                .join(","),
        }
    }
    fn loose_eq(&self, other: &PacValue) -> bool {
        match (self, other) {
            (PacValue::Null | PacValue::Undefined, PacValue::Null | PacValue::Undefined) => true,
            (PacValue::Str(a), PacValue::Str(b)) => a == b,
            (PacValue::Bool(a), PacValue::Bool(b)) => a == b,
            _ => {
                let (a, b) = (self.to_num(), other.to_num());
                !a.is_nan() && !b.is_nan() && a == b
            }
        }
    }
}

// ------------------------------------------------------- PAC lexer

#[derive(Debug, Clone, PartialEq)]
enum PacToken {
    Ident(String),
    Num(f64),
    Str(String),
    Punct(String),
    Eof,
}

fn pac_lex(src: &str) -> Option<Vec<PacToken>> {
    let chars: Vec<char> = src.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let mut closed = false;
            i += 2;
            while i + 1 < chars.len() {
                if chars[i] == '*' && chars[i + 1] == '/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return None;
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' || c == '$' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '$')
            {
                i += 1;
            }
            tokens.push(PacToken::Ident(chars[start..i].iter().collect()));
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            if c == '0' && matches!(chars.get(i + 1), Some('x' | 'X')) {
                let start = i + 2;
                let mut j = start;
                while j < chars.len() && chars[j].is_ascii_hexdigit() {
                    j += 1;
                }
                let text: String = chars[start..j].iter().collect();
                tokens.push(PacToken::Num(u64::from_str_radix(&text, 16).ok()? as f64));
                i = j;
                continue;
            }
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || chars[i] == 'e'
                    || chars[i] == 'E'
                    || ((chars[i] == '+' || chars[i] == '-') && matches!(chars[i - 1], 'e' | 'E')))
            {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            tokens.push(PacToken::Num(text.parse().ok()?));
            continue;
        }
        if c == '"' || c == '\'' || c == '`' {
            let quote = c;
            i += 1;
            let mut text = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == quote {
                    i += 1;
                    closed = true;
                    break;
                }
                if ch == '\\' && quote != '`' {
                    i += 1;
                    let esc = *chars.get(i)?;
                    match esc {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'r' => text.push('\r'),
                        '0' => text.push('\0'),
                        'x' => {
                            let hex: String = chars.get(i + 1..i + 3)?.iter().collect();
                            text.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                            i += 2;
                        }
                        'u' => {
                            let hex: String = chars.get(i + 1..i + 5)?.iter().collect();
                            text.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                            i += 4;
                        }
                        other => text.push(other),
                    }
                    i += 1;
                    continue;
                }
                if ch == '\n' && quote != '`' {
                    return None;
                }
                text.push(ch);
                i += 1;
            }
            if !closed {
                return None;
            }
            tokens.push(PacToken::Str(text));
            continue;
        }
        let rest: String = chars[i..usize::min(i + 3, chars.len())].iter().collect();
        let mut matched = None;
        for op in [
            "===", "!==", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "++",
            "--",
        ] {
            if rest.starts_with(op) {
                matched = Some(op);
                break;
            }
        }
        if let Some(op) = matched {
            tokens.push(PacToken::Punct(op.to_string()));
            i += op.len();
            continue;
        }
        if "(){}[];,.:?+-*/%<>=!".contains(c) {
            tokens.push(PacToken::Punct(c.to_string()));
            i += 1;
            continue;
        }
        return None;
    }
    tokens.push(PacToken::Eof);
    Some(tokens)
}

// ------------------------------------------------------ PAC parser

#[derive(Debug, Clone)]
enum PacExpr {
    Lit(PacValue),
    Ident(String),
    Array(Vec<PacExpr>),
    Unary(String, Box<PacExpr>),
    Binary(String, Box<PacExpr>, Box<PacExpr>),
    Ternary(Box<PacExpr>, Box<PacExpr>, Box<PacExpr>),
    Assign(String, String, Box<PacExpr>),
    Call(Box<PacExpr>, Vec<PacExpr>),
    Member(Box<PacExpr>, String),
    Index(Box<PacExpr>, Box<PacExpr>),
}

#[derive(Debug, Clone)]
enum PacStmt {
    Block(Vec<PacStmt>),
    Var(Vec<(String, Option<PacExpr>)>),
    If(PacExpr, Box<PacStmt>, Option<Box<PacStmt>>),
    While(PacExpr, Box<PacStmt>),
    For(
        Option<Box<PacStmt>>,
        Option<PacExpr>,
        Option<PacExpr>,
        Box<PacStmt>,
    ),
    Return(Option<PacExpr>),
    Break,
    Continue,
    Expr(PacExpr),
    Function(String, Vec<String>, Vec<PacStmt>),
    Empty,
}

struct PacParser {
    tokens: Vec<PacToken>,
    pos: usize,
}

impl PacParser {
    fn peek(&self) -> &PacToken {
        &self.tokens[usize::min(self.pos, self.tokens.len() - 1)]
    }
    fn next(&mut self) -> PacToken {
        let token = self.peek().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        token
    }
    fn eat_punct(&mut self, punct: &str) -> bool {
        if matches!(self.peek(), PacToken::Punct(p) if p == punct) {
            self.next();
            true
        } else {
            false
        }
    }
    fn expect_punct(&mut self, punct: &str) -> Option<()> {
        self.eat_punct(punct).then_some(())
    }
    fn eat_ident(&mut self, name: &str) -> bool {
        if matches!(self.peek(), PacToken::Ident(n) if n == name) {
            self.next();
            true
        } else {
            false
        }
    }
    fn take_ident(&mut self) -> Option<String> {
        match self.next() {
            PacToken::Ident(name) => Some(name),
            _ => None,
        }
    }
    fn skip_semis(&mut self) {
        while self.eat_punct(";") {}
    }

    fn parse_program(&mut self) -> Option<Vec<PacStmt>> {
        let mut stmts = Vec::new();
        loop {
            self.skip_semis();
            if matches!(self.peek(), PacToken::Eof) {
                return Some(stmts);
            }
            stmts.push(self.parse_stmt()?);
        }
    }

    fn parse_block(&mut self) -> Option<Vec<PacStmt>> {
        self.expect_punct("{")?;
        let mut stmts = Vec::new();
        loop {
            self.skip_semis();
            if self.eat_punct("}") {
                return Some(stmts);
            }
            if matches!(self.peek(), PacToken::Eof) {
                return None;
            }
            stmts.push(self.parse_stmt()?);
        }
    }

    fn parse_stmt(&mut self) -> Option<PacStmt> {
        if matches!(self.peek(), PacToken::Punct(p) if p == "{") {
            return Some(PacStmt::Block(self.parse_block()?));
        }
        if self.eat_ident("function") {
            let name = self.take_ident()?;
            self.expect_punct("(")?;
            let mut params = Vec::new();
            if !self.eat_punct(")") {
                loop {
                    params.push(self.take_ident()?);
                    if self.eat_punct(")") {
                        break;
                    }
                    self.expect_punct(",")?;
                }
            }
            let body = self.parse_block()?;
            return Some(PacStmt::Function(name, params, body));
        }
        if self.eat_ident("var") || self.eat_ident("let") || self.eat_ident("const") {
            let decls = self.parse_var_decls()?;
            self.skip_semis();
            return Some(PacStmt::Var(decls));
        }
        if self.eat_ident("if") {
            self.expect_punct("(")?;
            let cond = self.parse_expr()?;
            self.expect_punct(")")?;
            let then = Box::new(self.parse_stmt()?);
            let otherwise = if self.eat_ident("else") {
                Some(Box::new(self.parse_stmt()?))
            } else {
                None
            };
            return Some(PacStmt::If(cond, then, otherwise));
        }
        if self.eat_ident("while") {
            self.expect_punct("(")?;
            let cond = self.parse_expr()?;
            self.expect_punct(")")?;
            return Some(PacStmt::While(cond, Box::new(self.parse_stmt()?)));
        }
        if self.eat_ident("for") {
            self.expect_punct("(")?;
            let init = if self.eat_punct(";") {
                None
            } else if self.eat_ident("var") || self.eat_ident("let") || self.eat_ident("const") {
                let decls = self.parse_var_decls()?;
                self.expect_punct(";")?;
                Some(Box::new(PacStmt::Var(decls)))
            } else {
                let expr = self.parse_expr()?;
                self.expect_punct(";")?;
                Some(Box::new(PacStmt::Expr(expr)))
            };
            let cond = if matches!(self.peek(), PacToken::Punct(p) if p == ";") {
                None
            } else {
                Some(self.parse_expr()?)
            };
            self.expect_punct(";")?;
            let step = if matches!(self.peek(), PacToken::Punct(p) if p == ")") {
                None
            } else {
                Some(self.parse_expr()?)
            };
            self.expect_punct(")")?;
            return Some(PacStmt::For(init, cond, step, Box::new(self.parse_stmt()?)));
        }
        if self.eat_ident("return") {
            if self.eat_punct(";") || matches!(self.peek(), PacToken::Punct(p) if p == "}") {
                return Some(PacStmt::Return(None));
            }
            let expr = self.parse_expr()?;
            self.skip_semis();
            return Some(PacStmt::Return(Some(expr)));
        }
        if self.eat_ident("break") {
            self.skip_semis();
            return Some(PacStmt::Break);
        }
        if self.eat_ident("continue") {
            self.skip_semis();
            return Some(PacStmt::Continue);
        }
        if self.eat_punct(";") {
            return Some(PacStmt::Empty);
        }
        let expr = self.parse_expr()?;
        self.skip_semis();
        Some(PacStmt::Expr(expr))
    }

    fn parse_var_decls(&mut self) -> Option<Vec<(String, Option<PacExpr>)>> {
        let mut decls = Vec::new();
        loop {
            let name = self.take_ident()?;
            let init = if self.eat_punct("=") {
                Some(self.parse_assign_expr()?)
            } else {
                None
            };
            decls.push((name, init));
            if !self.eat_punct(",") {
                return Some(decls);
            }
        }
    }

    fn parse_expr(&mut self) -> Option<PacExpr> {
        // Comma operator: keep the last value.
        let mut expr = self.parse_assign_expr()?;
        while self.eat_punct(",") {
            let next = self.parse_assign_expr()?;
            expr = PacExpr::Binary(",".to_string(), Box::new(expr), Box::new(next));
        }
        Some(expr)
    }

    fn parse_assign_expr(&mut self) -> Option<PacExpr> {
        let expr = self.parse_ternary()?;
        for op in ["=", "+=", "-=", "*=", "/=", "%="] {
            if matches!(self.peek(), PacToken::Punct(p) if p == op) {
                let PacExpr::Ident(name) = expr else {
                    return None;
                };
                self.next();
                let value = self.parse_assign_expr()?;
                return Some(PacExpr::Assign(op.to_string(), name, Box::new(value)));
            }
        }
        Some(expr)
    }

    fn parse_ternary(&mut self) -> Option<PacExpr> {
        let cond = self.parse_binary(0)?;
        if self.eat_punct("?") {
            let then = self.parse_assign_expr()?;
            self.expect_punct(":")?;
            let otherwise = self.parse_assign_expr()?;
            return Some(PacExpr::Ternary(
                Box::new(cond),
                Box::new(then),
                Box::new(otherwise),
            ));
        }
        Some(cond)
    }

    fn parse_binary(&mut self, level: usize) -> Option<PacExpr> {
        const LEVELS: &[&[&str]] = &[
            &["||"],
            &["&&"],
            &["==", "!=", "===", "!=="],
            &["<", ">", "<=", ">="],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        if level >= LEVELS.len() {
            return self.parse_unary();
        }
        let mut left = self.parse_binary(level + 1)?;
        loop {
            let op = match self.peek() {
                PacToken::Punct(p) if LEVELS[level].contains(&p.as_str()) => p.clone(),
                _ => return Some(left),
            };
            self.next();
            let right = self.parse_binary(level + 1)?;
            left = PacExpr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn parse_unary(&mut self) -> Option<PacExpr> {
        for op in ["!", "-", "+", "++", "--"] {
            if matches!(self.peek(), PacToken::Punct(p) if p == op) {
                self.next();
                let inner = self.parse_unary()?;
                if op == "++" || op == "--" {
                    let PacExpr::Ident(name) = inner else {
                        return None;
                    };
                    let assign_op = if op == "++" { "+=" } else { "-=" };
                    return Some(PacExpr::Assign(
                        assign_op.to_string(),
                        name,
                        Box::new(PacExpr::Lit(PacValue::Num(1.0))),
                    ));
                }
                return Some(PacExpr::Unary(op.to_string(), Box::new(inner)));
            }
        }
        if self.eat_ident("typeof") {
            let inner = self.parse_unary()?;
            return Some(PacExpr::Unary("typeof".to_string(), Box::new(inner)));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Option<PacExpr> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat_punct(".") {
                let name = self.take_ident()?;
                expr = PacExpr::Member(Box::new(expr), name);
            } else if self.eat_punct("[") {
                let index = self.parse_expr()?;
                self.expect_punct("]")?;
                expr = PacExpr::Index(Box::new(expr), Box::new(index));
            } else if self.eat_punct("(") {
                let mut args = Vec::new();
                if !self.eat_punct(")") {
                    loop {
                        args.push(self.parse_assign_expr()?);
                        if self.eat_punct(")") {
                            break;
                        }
                        self.expect_punct(",")?;
                    }
                }
                expr = PacExpr::Call(Box::new(expr), args);
            } else if matches!(self.peek(), PacToken::Punct(p) if p == "++" || p == "--") {
                let op = match self.next() {
                    PacToken::Punct(p) => p,
                    _ => unreachable!(),
                };
                let PacExpr::Ident(name) = expr else {
                    return None;
                };
                expr = PacExpr::Assign(
                    if op == "++" { "+=" } else { "-=" }.to_string(),
                    name,
                    Box::new(PacExpr::Lit(PacValue::Num(1.0))),
                );
            } else {
                return Some(expr);
            }
        }
    }

    fn parse_primary(&mut self) -> Option<PacExpr> {
        match self.next() {
            PacToken::Num(n) => Some(PacExpr::Lit(PacValue::Num(n))),
            PacToken::Str(s) => Some(PacExpr::Lit(PacValue::Str(s))),
            PacToken::Ident(name) => Some(match name.as_str() {
                "true" => PacExpr::Lit(PacValue::Bool(true)),
                "false" => PacExpr::Lit(PacValue::Bool(false)),
                "null" => PacExpr::Lit(PacValue::Null),
                "undefined" => PacExpr::Lit(PacValue::Undefined),
                _ => PacExpr::Ident(name),
            }),
            PacToken::Punct(p) if p == "(" => {
                let expr = self.parse_expr()?;
                self.expect_punct(")")?;
                Some(expr)
            }
            PacToken::Punct(p) if p == "[" => {
                let mut items = Vec::new();
                if !self.eat_punct("]") {
                    loop {
                        items.push(self.parse_assign_expr()?);
                        if self.eat_punct("]") {
                            break;
                        }
                        self.expect_punct(",")?;
                    }
                }
                Some(PacExpr::Array(items))
            }
            _ => None,
        }
    }
}

// --------------------------------------------------- PAC interpreter

enum PacFlow {
    Normal,
    Return(PacValue),
    Break,
    Continue,
}

type PacScopes = Vec<HashMap<String, PacValue>>;

struct PacInterp<'a> {
    ctx: &'a PacContext<'a>,
    functions: HashMap<String, (Vec<String>, Vec<PacStmt>)>,
    steps: usize,
    depth: usize,
}

impl PacInterp<'_> {
    fn tick(&mut self) -> Option<()> {
        self.steps += 1;
        (self.steps <= PAC_MAX_STEPS).then_some(())
    }

    fn lookup(scopes: &PacScopes, name: &str) -> PacValue {
        // Undeclared names read as `undefined` (forgiving subset;
        // browsers throw, but a PAC must not break downloads).
        scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .unwrap_or(PacValue::Undefined)
    }

    fn assign(scopes: &mut PacScopes, name: &str, value: PacValue) {
        for scope in scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), value);
                return;
            }
        }
        if let Some(scope) = scopes.last_mut() {
            scope.insert(name.to_string(), value);
        }
    }

    fn exec(&mut self, stmt: &PacStmt, scopes: &mut PacScopes) -> Option<PacFlow> {
        self.tick()?;
        match stmt {
            PacStmt::Empty | PacStmt::Function(..) => Some(PacFlow::Normal),
            PacStmt::Block(stmts) => {
                for stmt in stmts {
                    match self.exec(stmt, scopes)? {
                        PacFlow::Normal => {}
                        flow => return Some(flow),
                    }
                }
                Some(PacFlow::Normal)
            }
            PacStmt::Var(decls) => {
                for (name, init) in decls {
                    let value = match init {
                        Some(expr) => self.eval(expr, scopes)?,
                        None => PacValue::Undefined,
                    };
                    if let Some(scope) = scopes.last_mut() {
                        scope.insert(name.clone(), value);
                    }
                }
                Some(PacFlow::Normal)
            }
            PacStmt::If(cond, then, otherwise) => {
                if self.eval(cond, scopes)?.truthy() {
                    self.exec(then, scopes)
                } else if let Some(otherwise) = otherwise {
                    self.exec(otherwise, scopes)
                } else {
                    Some(PacFlow::Normal)
                }
            }
            PacStmt::While(cond, body) => loop {
                self.tick()?;
                if !self.eval(cond, scopes)?.truthy() {
                    return Some(PacFlow::Normal);
                }
                match self.exec(body, scopes)? {
                    PacFlow::Normal | PacFlow::Continue => {}
                    PacFlow::Break => return Some(PacFlow::Normal),
                    flow => return Some(flow),
                }
            },
            PacStmt::For(init, cond, step, body) => {
                if let Some(init) = init {
                    match self.exec(init, scopes)? {
                        PacFlow::Normal => {}
                        flow => return Some(flow),
                    }
                }
                loop {
                    self.tick()?;
                    if let Some(cond) = cond {
                        if !self.eval(cond, scopes)?.truthy() {
                            return Some(PacFlow::Normal);
                        }
                    }
                    match self.exec(body, scopes)? {
                        PacFlow::Normal | PacFlow::Continue => {}
                        PacFlow::Break => return Some(PacFlow::Normal),
                        flow => return Some(flow),
                    }
                    if let Some(step) = step {
                        self.eval(step, scopes)?;
                    }
                }
            }
            PacStmt::Return(expr) => {
                let value = match expr {
                    Some(expr) => self.eval(expr, scopes)?,
                    None => PacValue::Undefined,
                };
                Some(PacFlow::Return(value))
            }
            PacStmt::Break => Some(PacFlow::Break),
            PacStmt::Continue => Some(PacFlow::Continue),
            PacStmt::Expr(expr) => {
                self.eval(expr, scopes)?;
                Some(PacFlow::Normal)
            }
        }
    }

    fn call_user(
        &mut self,
        name: &str,
        args: Vec<PacValue>,
        scopes: &mut PacScopes,
    ) -> Option<PacValue> {
        let (params, body) = self.functions.get(name)?.clone();
        if self.depth >= PAC_MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let mut local = HashMap::new();
        for (index, param) in params.iter().enumerate() {
            local.insert(
                param.clone(),
                args.get(index).cloned().unwrap_or(PacValue::Undefined),
            );
        }
        scopes.push(local);
        let mut result = Some(PacValue::Undefined);
        for stmt in &body {
            match self.exec(stmt, scopes) {
                Some(PacFlow::Normal) => {}
                Some(PacFlow::Return(value)) => {
                    result = Some(value);
                    break;
                }
                _ => {
                    result = None;
                    break;
                }
            }
        }
        scopes.pop();
        self.depth -= 1;
        result
    }

    fn eval(&mut self, expr: &PacExpr, scopes: &mut PacScopes) -> Option<PacValue> {
        self.tick()?;
        match expr {
            PacExpr::Lit(value) => Some(value.clone()),
            PacExpr::Ident(name) => Some(Self::lookup(scopes, name)),
            PacExpr::Array(items) => {
                let mut values = Vec::new();
                for item in items {
                    values.push(self.eval(item, scopes)?);
                }
                Some(PacValue::Array(values))
            }
            PacExpr::Unary(op, inner) => {
                let value = self.eval(inner, scopes)?;
                Some(match op.as_str() {
                    "!" => PacValue::Bool(!value.truthy()),
                    "-" => PacValue::Num(-value.to_num()),
                    "+" => PacValue::Num(value.to_num()),
                    "typeof" => PacValue::Str(
                        match value {
                            PacValue::Undefined => "undefined",
                            PacValue::Null | PacValue::Array(_) => "object",
                            PacValue::Bool(_) => "boolean",
                            PacValue::Num(_) => "number",
                            PacValue::Str(_) => "string",
                        }
                        .to_string(),
                    ),
                    _ => return None,
                })
            }
            PacExpr::Binary(op, left, right) => self.eval_binary(op, left, right, scopes),
            PacExpr::Ternary(cond, then, otherwise) => {
                if self.eval(cond, scopes)?.truthy() {
                    self.eval(then, scopes)
                } else {
                    self.eval(otherwise, scopes)
                }
            }
            PacExpr::Assign(op, name, value_expr) => {
                let value = self.eval(value_expr, scopes)?;
                let value = if op == "=" {
                    value
                } else {
                    let current = Self::lookup(scopes, name);
                    pac_arith(&op[..1], &current, &value)?
                };
                Self::assign(scopes, name, value.clone());
                Some(value)
            }
            PacExpr::Member(object, name) => {
                let object = self.eval(object, scopes)?;
                Some(match (&object, name.as_str()) {
                    (PacValue::Str(s), "length") => PacValue::Num(s.chars().count() as f64),
                    (PacValue::Array(items), "length") => PacValue::Num(items.len() as f64),
                    _ => PacValue::Undefined,
                })
            }
            PacExpr::Index(object, index) => {
                let object = self.eval(object, scopes)?;
                let index = self.eval(index, scopes)?;
                let i = index.to_num();
                if i < 0.0 || i.fract() != 0.0 {
                    return Some(PacValue::Undefined);
                }
                let i = i as usize;
                Some(match &object {
                    PacValue::Array(items) => items.get(i).cloned().unwrap_or(PacValue::Undefined),
                    PacValue::Str(s) => s
                        .chars()
                        .nth(i)
                        .map(|c| PacValue::Str(c.to_string()))
                        .unwrap_or(PacValue::Undefined),
                    _ => PacValue::Undefined,
                })
            }
            PacExpr::Call(callee, arg_exprs) => {
                let mut args = Vec::new();
                for arg in arg_exprs {
                    args.push(self.eval(arg, scopes)?);
                }
                match &**callee {
                    PacExpr::Ident(name) => {
                        if self.functions.contains_key(name) {
                            self.call_user(name, args, scopes)
                        } else {
                            self.call_builtin(name, &args)
                        }
                    }
                    PacExpr::Member(object, method) => {
                        let object = self.eval(object, scopes)?;
                        pac_method(&object, method, &args)
                    }
                    _ => None,
                }
            }
        }
    }

    fn eval_binary(
        &mut self,
        op: &str,
        left: &PacExpr,
        right: &PacExpr,
        scopes: &mut PacScopes,
    ) -> Option<PacValue> {
        match op {
            "," => {
                self.eval(left, scopes)?;
                return self.eval(right, scopes);
            }
            "&&" => {
                let left = self.eval(left, scopes)?;
                return if left.truthy() {
                    self.eval(right, scopes)
                } else {
                    Some(left)
                };
            }
            "||" => {
                let left = self.eval(left, scopes)?;
                return if left.truthy() {
                    Some(left)
                } else {
                    self.eval(right, scopes)
                };
            }
            _ => {}
        }
        let left = self.eval(left, scopes)?;
        let right = self.eval(right, scopes)?;
        Some(match op {
            "==" => PacValue::Bool(left.loose_eq(&right)),
            "!=" => PacValue::Bool(!left.loose_eq(&right)),
            "===" => PacValue::Bool(left == right),
            "!==" => PacValue::Bool(left != right),
            "<" | ">" | "<=" | ">=" => {
                let ord = match (&left, &right) {
                    (PacValue::Str(a), PacValue::Str(b)) => a.partial_cmp(b),
                    _ => left.to_num().partial_cmp(&right.to_num()),
                };
                PacValue::Bool(matches!(
                    (op, ord),
                    ("<", Some(std::cmp::Ordering::Less))
                        | (">", Some(std::cmp::Ordering::Greater))
                        | (
                            "<=",
                            Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
                        )
                        | (
                            ">=",
                            Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
                        )
                ))
            }
            "+" | "-" | "*" | "/" | "%" => pac_arith(op, &left, &right)?,
            _ => return None,
        })
    }

    fn call_builtin(&mut self, name: &str, args: &[PacValue]) -> Option<PacValue> {
        let text = |i: usize| args.get(i).map(|v| v.to_str()).unwrap_or_default();
        let ctx = self.ctx;
        Some(match name {
            "alert" => PacValue::Undefined,
            "isPlainHostName" => PacValue::Bool(!text(0).contains('.')),
            "dnsDomainIs" => {
                let (host, domain) = (text(0).to_ascii_lowercase(), text(1).to_ascii_lowercase());
                PacValue::Bool(if let Some(suffix) = domain.strip_prefix('.') {
                    host == suffix || host.ends_with(&domain)
                } else {
                    host == domain
                        || host
                            .strip_suffix(&domain)
                            .is_some_and(|prefix| prefix.ends_with('.'))
                })
            }
            "localHostOrDomainIs" => {
                let (host, hostdom) = (text(0).to_ascii_lowercase(), text(1).to_ascii_lowercase());
                PacValue::Bool(
                    host == hostdom
                        || (!host.contains('.')
                            && hostdom
                                .strip_prefix(&host)
                                .is_some_and(|rest| rest.starts_with('.'))),
                )
            }
            "dnsDomainLevels" => PacValue::Num(text(0).matches('.').count() as f64),
            "shExpMatch" => PacValue::Bool(sh_exp_match(&text(0), &text(1))),
            "isResolvable" => PacValue::Bool(resolve_host(ctx, &text(0)).is_some()),
            "isResolvableEx" => PacValue::Bool(false),
            "dnsResolve" => match resolve_host(ctx, &text(0)) {
                Some(ip) => PacValue::Str(ip.to_string()),
                None => PacValue::Null,
            },
            "dnsResolveEx" => PacValue::Str(String::new()),
            "myIpAddress" | "myIpAddressEx" => {
                let ip = ctx
                    .my_ip
                    .or_else(|| ctx.live_my_ip.then(live_my_ip).flatten());
                PacValue::Str(ip.map(|ip| ip.to_string()).unwrap_or_default())
            }
            "isInNet" | "isInNetEx" => PacValue::Bool(is_in_net(ctx, &text(0), &text(1), &text(2))),
            "convert_addr" => PacValue::Num(
                text(0)
                    .parse::<Ipv4Addr>()
                    .map(|ip| u32::from(ip) as f64)
                    .unwrap_or(0.0),
            ),
            "weekdayRange" => PacValue::Bool(weekday_range(ctx, args)),
            "timeRange" => PacValue::Bool(time_range(ctx, args)),
            "dateRange" => PacValue::Bool(date_range(ctx, args)),
            "sortIpAddressList" => PacValue::Str(text(0)),
            "getClientVersion" => PacValue::Str("1.0".to_string()),
            _ => return None,
        })
    }
}

fn pac_arith(op: &str, left: &PacValue, right: &PacValue) -> Option<PacValue> {
    if op == "+" && (matches!(left, PacValue::Str(_)) || matches!(right, PacValue::Str(_))) {
        return Some(PacValue::Str(format!(
            "{}{}",
            left.to_str(),
            right.to_str()
        )));
    }
    let (a, b) = (left.to_num(), right.to_num());
    Some(PacValue::Num(match op {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" => a / b,
        "%" => a % b,
        _ => return None,
    }))
}

/// Common string/array methods used by PAC scripts.
fn pac_method(object: &PacValue, method: &str, args: &[PacValue]) -> Option<PacValue> {
    let text = |i: usize| args.get(i).map(|v| v.to_str()).unwrap_or_default();
    let num = |i: usize| args.get(i).map(|v| v.to_num()).unwrap_or(f64::NAN);
    if method == "toString" {
        return Some(PacValue::Str(object.to_str()));
    }
    match object {
        PacValue::Str(s) => {
            let chars: Vec<char> = s.chars().collect();
            let slice = |from: f64, to: f64| -> String {
                let len = chars.len() as i64;
                let mut a = from as i64;
                let mut b = to as i64;
                if a < 0 {
                    a = (len + a).max(0);
                }
                if b < 0 {
                    b = (len + b).max(0);
                }
                let (a, b) = (a.min(len), b.min(len));
                if a >= b {
                    String::new()
                } else {
                    chars[a as usize..b as usize].iter().collect()
                }
            };
            Some(match method {
                "indexOf" => PacValue::Num(
                    s.find(&text(0))
                        .map(|byte| s[..byte].chars().count() as f64)
                        .unwrap_or(-1.0),
                ),
                "lastIndexOf" => PacValue::Num(
                    s.rfind(&text(0))
                        .map(|byte| s[..byte].chars().count() as f64)
                        .unwrap_or(-1.0),
                ),
                "includes" => PacValue::Bool(s.contains(&text(0))),
                "startsWith" => PacValue::Bool(s.starts_with(&text(0))),
                "endsWith" => PacValue::Bool(s.ends_with(&text(0))),
                "toLowerCase" => PacValue::Str(s.to_ascii_lowercase()),
                "toUpperCase" => PacValue::Str(s.to_ascii_uppercase()),
                "trim" => PacValue::Str(s.trim().to_string()),
                "charAt" => PacValue::Str(
                    chars
                        .get(num(0) as usize)
                        .map(|c| c.to_string())
                        .unwrap_or_default(),
                ),
                "charCodeAt" => PacValue::Num(
                    chars
                        .get(num(0) as usize)
                        .map(|c| *c as u32 as f64)
                        .unwrap_or(f64::NAN),
                ),
                "substring" => {
                    let (a, b) = (
                        num(0),
                        if args.len() > 1 {
                            num(1)
                        } else {
                            chars.len() as f64
                        },
                    );
                    // JS substring clamps negatives to 0 and swaps.
                    let (a, b) = (a.max(0.0), b.max(0.0));
                    PacValue::Str(slice(a.min(b), a.max(b)))
                }
                "slice" => PacValue::Str(slice(
                    num(0),
                    if args.len() > 1 {
                        num(1)
                    } else {
                        chars.len() as f64
                    },
                )),
                "substr" => {
                    let start = if num(0) < 0.0 {
                        (chars.len() as f64 + num(0)).max(0.0)
                    } else {
                        num(0)
                    };
                    let len = if args.len() > 1 {
                        num(1)
                    } else {
                        chars.len() as f64
                    };
                    PacValue::Str(slice(start, start + len.max(0.0)))
                }
                "split" => {
                    let sep = text(0);
                    let parts: Vec<PacValue> = if sep.is_empty() {
                        s.chars().map(|c| PacValue::Str(c.to_string())).collect()
                    } else {
                        s.split(&sep)
                            .map(|p| PacValue::Str(p.to_string()))
                            .collect()
                    };
                    PacValue::Array(parts)
                }
                "replace" => PacValue::Str(s.replacen(&text(0), &text(1), 1)),
                "concat" => PacValue::Str(format!("{s}{}", text(0))),
                _ => return None,
            })
        }
        PacValue::Array(items) => Some(match method {
            "join" => PacValue::Str(
                items
                    .iter()
                    .map(|v| v.to_str())
                    .collect::<Vec<_>>()
                    .join(&text(0)),
            ),
            "indexOf" => PacValue::Num(
                items
                    .iter()
                    .position(|v| Some(v) == args.first())
                    .map(|i| i as f64)
                    .unwrap_or(-1.0),
            ),
            _ => return None,
        }),
        _ => None,
    }
}

// -------------------------------------------------- PAC helpers

fn resolve_host(ctx: &PacContext<'_>, host: &str) -> Option<Ipv4Addr> {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Some(ip);
    }
    if host.is_empty() {
        return None;
    }
    (ctx.dns)(host)
}

fn is_in_net(ctx: &PacContext<'_>, host: &str, pattern: &str, mask: &str) -> bool {
    let (Some(ip), Ok(pattern), Ok(mask)) = (
        resolve_host(ctx, host),
        pattern.parse::<Ipv4Addr>(),
        mask.parse::<Ipv4Addr>(),
    ) else {
        return false;
    };
    (u32::from(ip) & u32::from(mask)) == (u32::from(pattern) & u32::from(mask))
}

/// Shell-expression match: `*` any run, `?` any single character,
/// whole string must match, case-sensitive (PAC spec).
fn sh_exp_match(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    if text.len() > 4096 || pattern.len() > 4096 {
        return false;
    }
    // Classic glob DP with two rows.
    let mut prev = vec![false; text.len() + 1];
    let mut cur = vec![false; text.len() + 1];
    prev[0] = true;
    for p in &pattern {
        cur[0] = *p == '*' && prev[0];
        for (j, t) in text.iter().enumerate() {
            cur[j + 1] = match p {
                '*' => prev[j + 1] || cur[j],
                '?' => prev[j],
                c => prev[j] && c == t,
            };
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[text.len()]
}

/// Split off a trailing `"GMT"` argument; returns (args, clock).
fn pac_clock<'a>(ctx: &'a PacContext<'_>, args: &'a [PacValue]) -> (&'a [PacValue], PacDateTime) {
    if let Some(PacValue::Str(last)) = args.last() {
        if last.eq_ignore_ascii_case("GMT") {
            return (&args[..args.len() - 1], ctx.gmt_now);
        }
    }
    (args, ctx.now)
}

fn weekday_range(ctx: &PacContext<'_>, args: &[PacValue]) -> bool {
    let (args, now) = pac_clock(ctx, args);
    let day = |value: Option<&PacValue>| -> Option<u32> {
        let name = value?.to_str().to_ascii_uppercase();
        ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"]
            .iter()
            .position(|d| name.starts_with(d))
            .map(|i| i as u32)
    };
    let (Some(first), second) = (day(args.first()), day(args.get(1))) else {
        return false;
    };
    match second {
        None => now.weekday == first,
        Some(last) if first <= last => (first..=last).contains(&now.weekday),
        Some(last) => now.weekday >= first || now.weekday <= last,
    }
}

fn time_range(ctx: &PacContext<'_>, args: &[PacValue]) -> bool {
    let (args, now) = pac_clock(ctx, args);
    let nums: Vec<f64> = args.iter().map(|v| v.to_num()).collect();
    if nums.iter().any(|n| n.is_nan()) {
        return false;
    }
    let now_secs = now.hour * 3600 + now.minute * 60 + now.second;
    let secs = |h: f64, m: f64, s: f64| -> Option<u32> {
        if !(0.0..=23.0).contains(&h) || !(0.0..=59.0).contains(&m) || !(0.0..=59.0).contains(&s) {
            return None;
        }
        Some(h as u32 * 3600 + m as u32 * 60 + s as u32)
    };
    let (start, end) = match nums.len() {
        1 => return now.hour == nums[0] as u32 && (0.0..=23.0).contains(&nums[0]),
        2 => (secs(nums[0], 0.0, 0.0), secs(nums[1], 0.0, 0.0)),
        4 => (secs(nums[0], nums[1], 0.0), secs(nums[2], nums[3], 0.0)),
        6 => (
            secs(nums[0], nums[1], nums[2]),
            secs(nums[3], nums[4], nums[5]),
        ),
        _ => return false,
    };
    let (Some(start), Some(end)) = (start, end) else {
        return false;
    };
    if start == end {
        return true; // e.g. timeRange(0, 0) = all day
    }
    if start < end {
        now_secs >= start && now_secs < end
    } else {
        now_secs >= start || now_secs < end // wraps midnight
    }
}

fn date_range(ctx: &PacContext<'_>, args: &[PacValue]) -> bool {
    let (args, now) = pac_clock(ctx, args);
    let month = |value: &PacValue| -> Option<u32> {
        let name = value.to_str().to_ascii_uppercase();
        [
            "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
        ]
        .iter()
        .position(|m| name.starts_with(m))
        .map(|i| i as u32 + 1)
    };
    // One (day, month, year) bound; missing fields fill from now
    // at comparison time via the precision key below.
    #[derive(Clone, Copy)]
    struct Bound {
        day: Option<u32>,
        month: Option<u32>,
        year: Option<i32>,
    }
    let parse_bound = |slice: &[PacValue]| -> Option<Bound> {
        let mut bound = Bound {
            day: None,
            month: None,
            year: None,
        };
        for value in slice {
            match value {
                PacValue::Str(_) => bound.month = Some(month(value)?),
                PacValue::Num(n) if *n > 31.0 => bound.year = Some(*n as i32),
                PacValue::Num(n) if (1.0..=31.0).contains(n) => bound.day = Some(*n as u32),
                _ => return None,
            }
        }
        Some(bound)
    };
    // Split into start/end bounds by argument shape (PAC spec forms).
    let bounds = (|| -> Option<(Bound, Bound)> {
        Some(match args.len() {
            1 | 2
                if args.iter().all(|a| matches!(a, PacValue::Num(_)))
                    && args.iter().all(|a| a.to_num() <= 31.0) =>
            {
                // dateRange(day) / dateRange(day1, day2): day of month.
                let first = parse_bound(&args[..1])?;
                let second = if args.len() == 2 {
                    parse_bound(&args[1..])?
                } else {
                    first
                };
                (first, second)
            }
            1 => {
                let bound = parse_bound(args)?;
                (bound, bound)
            }
            2 if matches!(args[0], PacValue::Str(_)) && matches!(args[1], PacValue::Str(_)) => {
                (parse_bound(&args[..1])?, parse_bound(&args[1..])?)
            }
            2 => {
                // dateRange(day, "MON") — a single date.
                let bound = parse_bound(args)?;
                (bound, bound)
            }
            3 => {
                // dateRange(day, "MON", year) — a single date.
                let bound = parse_bound(args)?;
                (bound, bound)
            }
            4 => (parse_bound(&args[..2])?, parse_bound(&args[2..])?),
            6 => (parse_bound(&args[..3])?, parse_bound(&args[3..])?),
            _ => return None,
        })
    })();
    let Some((start, end)) = bounds else {
        return false;
    };
    // Compare at the precision both bounds specify: year, then
    // month, then day. Unspecified fields do not constrain.
    let key = |bound: &Bound, is_end: bool| -> (i32, u32, u32) {
        (
            bound.year.unwrap_or(now.year),
            bound.month.unwrap_or(if is_end { 12 } else { 1 }),
            bound.day.unwrap_or(if is_end { 31 } else { 1 }),
        )
    };
    // When a bound names only a month, "now" must be in that month
    // regardless of day: the key above already spans the month.
    // When it names only a day, compare day-of-month directly.
    if start.year.is_none() && start.month.is_none() && start.day.is_some() {
        let (a, b) = (start.day.unwrap_or(0), end.day.unwrap_or(0));
        return if a <= b {
            (a..=b).contains(&now.day)
        } else {
            now.day >= a || now.day <= b
        };
    }
    let today = (now.year, now.month, now.day);
    let (from, to) = (key(&start, false), key(&end, true));
    if from <= to {
        today >= from && today <= to
    } else {
        today >= from || today <= to // wraps the year boundary
    }
}

// ------------------------------------------------------- Windows FFI

/// Minimal advapi32 registry reader for the WinINET settings. Kept
/// dependency-free on purpose: the engine must not grow a `windows`
/// crate dependency for three registry values.
#[cfg(windows)]
mod windows_registry {
    use super::RegistryProxy;
    use std::ffi::c_void;

    type Hkey = *mut c_void;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001usize as Hkey;
    const KEY_READ: u32 = 0x0002_0019;
    const ERROR_SUCCESS: i32 = 0;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const REG_DWORD: u32 = 4;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            key: Hkey,
            sub_key: *const u16,
            options: u32,
            sam_desired: u32,
            result: *mut Hkey,
        ) -> i32;
        fn RegQueryValueExW(
            key: Hkey,
            value_name: *const u16,
            reserved: *mut u32,
            value_type: *mut u32,
            data: *mut u8,
            data_len: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: Hkey) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Key(Hkey);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: handle came from a successful RegOpenKeyExW and
            // is closed exactly once here.
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn query_raw(key: Hkey, name: &str) -> Option<(u32, Vec<u8>)> {
        let name_w = wide(name);
        let mut value_type = 0u32;
        let mut len = 0u32;
        // SAFETY: null data buffer with len 0 asks for the size;
        // name_w is NUL-terminated and outlives the call.
        let rc = unsafe {
            RegQueryValueExW(
                key,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut value_type,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if rc != ERROR_SUCCESS || len == 0 || len > 64 * 1024 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        // SAFETY: buf has `len` bytes as reported by the size query;
        // if the value grew in between the call fails and we return
        // None instead of reading past the buffer.
        let rc = unsafe {
            RegQueryValueExW(
                key,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut value_type,
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        buf.truncate(len as usize);
        Some((value_type, buf))
    }

    fn query_string(key: Hkey, name: &str) -> Option<String> {
        let (value_type, buf) = query_raw(key, name)?;
        if value_type != REG_SZ && value_type != REG_EXPAND_SZ {
            return None;
        }
        // REG_EXPAND_SZ %VAR% references are not expanded (honest
        // limit; ProxyServer practically never contains them).
        let units: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let text = String::from_utf16_lossy(&units);
        Some(text.trim_end_matches('\0').trim().to_string())
    }

    fn query_dword(key: Hkey, name: &str) -> Option<u32> {
        let (value_type, buf) = query_raw(key, name)?;
        if value_type != REG_DWORD || buf.len() < 4 {
            return None;
        }
        Some(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
    }

    /// Local wall-clock now for PAC time/date functions
    /// (year, month, day, weekday 0=Sunday, hour, minute, second).
    pub(super) fn local_now() -> Option<(i32, u32, u32, u32, u32, u32, u32)> {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(time: *mut SystemTime);
        }
        let mut t = SystemTime::default();
        // SAFETY: t is a valid writable SYSTEMTIME for the call.
        unsafe { GetLocalTime(&mut t) };
        if t.month == 0 {
            return None;
        }
        Some((
            i32::from(t.year),
            u32::from(t.month),
            u32::from(t.day),
            u32::from(t.day_of_week),
            u32::from(t.hour),
            u32::from(t.minute),
            u32::from(t.second),
        ))
    }

    /// Read the WinINET settings; `None` when neither a manual
    /// proxy nor an `AutoConfigURL` is configured, or the key
    /// cannot be read. The PAC URL is honoured independently of
    /// `ProxyEnable` (the "automatic configuration script" option
    /// is separate from the manual proxy checkbox in Windows).
    pub(super) fn read() -> Option<RegistryProxy> {
        let sub_key = wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
        let mut handle: Hkey = std::ptr::null_mut();
        // SAFETY: sub_key is NUL-terminated; handle receives the
        // opened key on success and is owned by `Key` afterwards.
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                sub_key.as_ptr(),
                0,
                KEY_READ,
                &mut handle,
            )
        };
        if rc != ERROR_SUCCESS || handle.is_null() {
            return None;
        }
        let key = Key(handle);
        let auto_config_url = query_string(key.0, "AutoConfigURL").filter(|s| !s.is_empty());
        let server = if query_dword(key.0, "ProxyEnable").unwrap_or(0) == 0 {
            String::new()
        } else {
            query_string(key.0, "ProxyServer").unwrap_or_default()
        };
        if server.is_empty() && auto_config_url.is_none() {
            return None;
        }
        let override_list = query_string(key.0, "ProxyOverride").unwrap_or_default();
        Some(RegistryProxy {
            server,
            override_list,
            auto_config_url,
            pac_script: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| map.get(name).cloned()
    }

    fn url(s: &str) -> ParsedUrl {
        parse_url(s).unwrap()
    }

    #[test]
    fn env_per_scheme_and_all_proxy() {
        let env = env_of(&[
            ("HTTP_PROXY", "http://proxy.local:8080"),
            ("https_proxy", "socks5://127.0.0.1:1080"),
        ]);
        let p = resolve_system_proxy(&url("http://example.com/f"), &env, None).unwrap();
        assert_eq!(
            (p.kind, p.host.as_str(), p.port),
            (ProxyKind::Http, "proxy.local", 8080)
        );
        let p = resolve_system_proxy(&url("https://example.com/f"), &env, None).unwrap();
        assert_eq!(
            (p.kind, p.host.as_str(), p.port),
            (ProxyKind::Socks5, "127.0.0.1", 1080)
        );

        // ALL_PROXY fallback, bare host:port assumed HTTP, userinfo kept.
        let env = env_of(&[("ALL_PROXY", "user:secret@proxy.local:3128")]);
        let p = resolve_system_proxy(&url("https://example.com/f"), &env, None).unwrap();
        assert_eq!(p.kind, ProxyKind::Http);
        assert_eq!(p.username.as_deref(), Some("user"));
        assert_eq!(p.port, 3128);

        // Lowercase spelling wins over uppercase; empty counts unset.
        let env = env_of(&[
            ("http_proxy", "http://lower:1111"),
            ("HTTP_PROXY", "http://upper:2222"),
        ]);
        let p = resolve_system_proxy(&url("http://example.com/"), &env, None).unwrap();
        assert_eq!(p.host, "lower");
        let env = env_of(&[("http_proxy", "  "), ("HTTP_PROXY", "http://upper:2222")]);
        let p = resolve_system_proxy(&url("http://example.com/"), &env, None).unwrap();
        assert_eq!(p.host, "upper");

        // Nothing set -> direct. Garbage value -> direct (no registry).
        let env = env_of(&[]);
        assert!(resolve_system_proxy(&url("http://example.com/"), &env, None).is_none());
        let env = env_of(&[("HTTP_PROXY", "://nonsense")]);
        assert!(resolve_system_proxy(&url("http://example.com/"), &env, None).is_none());
    }

    #[test]
    fn no_proxy_matching_rules() {
        let env = env_of(&[
            ("ALL_PROXY", "http://proxy.local:8080"),
            (
                "NO_PROXY",
                "example.com, .internal.org, 10.0.0.5, db.local:5432",
            ),
        ]);
        let direct = |u: &str| resolve_system_proxy(&url(u), &env, None).is_none();
        assert!(direct("http://example.com/"));
        assert!(direct("http://www.example.com/")); // subdomain
        assert!(direct("https://deep.www.example.com:8443/"));
        assert!(direct("http://internal.org/")); // leading-dot entry, bare domain
        assert!(direct("http://api.internal.org/"));
        assert!(direct("http://10.0.0.5/")); // exact IP
        assert!(direct("http://db.local:5432/")); // host:port entry
        assert!(!direct("http://db.local:9999/")); // wrong port -> proxied
        assert!(!direct("http://notexample.com/")); // suffix without dot boundary
        assert!(!direct("http://example.com.evil.org/"));
        assert!(!direct("http://10.0.0.55/"));
        assert!(!direct("http://other.org/"));

        // Case-insensitive host and entry; trailing dot tolerated.
        let env = env_of(&[
            ("all_proxy", "http://proxy.local:8080"),
            ("no_proxy", "EXAMPLE.com."),
        ]);
        assert!(resolve_system_proxy(&url("http://Www.Example.COM/"), &env, None).is_none());

        // "*" bypasses everything.
        let env = env_of(&[("ALL_PROXY", "http://p:8080"), ("NO_PROXY", "*")]);
        assert!(resolve_system_proxy(&url("https://anything.example/"), &env, None).is_none());

        // Loopback always bypasses, even with no NO_PROXY.
        let env = env_of(&[("ALL_PROXY", "http://p:8080")]);
        for u in [
            "http://localhost:9000/f",
            "http://127.0.0.1:9000/f",
            "http://[::1]:9000/f",
            "https://app.localhost/f",
        ] {
            assert!(
                resolve_system_proxy(&url(u), &env, None).is_none(),
                "{u} must bypass"
            );
        }
    }

    #[test]
    fn registry_fallback_and_override() {
        let env = env_of(&[]);
        // Bare host:port applies to both schemes.
        let reg = RegistryProxy {
            server: "proxy.corp:8080".into(),
            override_list: String::new(),
            ..Default::default()
        };
        for u in ["http://example.com/", "https://example.com/"] {
            let p = resolve_system_proxy(&url(u), &env, Some(&reg)).unwrap();
            assert_eq!(
                (p.kind, p.host.as_str(), p.port),
                (ProxyKind::Http, "proxy.corp", 8080)
            );
        }

        // Per-scheme entries; uncovered scheme goes direct.
        let reg = RegistryProxy {
            server: "http=proxy.corp:8080;https=secure.corp:8443".into(),
            override_list: "intranet;*.local;<local>".into(),
            ..Default::default()
        };
        let p = resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!((p.host.as_str(), p.port), ("secure.corp", 8443));
        let reg_http_only = RegistryProxy {
            server: "http=proxy.corp:8080".into(),
            override_list: String::new(),
            ..Default::default()
        };
        assert!(
            resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg_http_only))
                .is_none()
        );
        // ProxyOverride: exact, wildcard-ish suffix entry, <local>.
        assert!(resolve_system_proxy(&url("http://intranet/"), &env, Some(&reg)).is_none());
        assert!(resolve_system_proxy(&url("http://fileserver/"), &env, Some(&reg)).is_none());
        assert!(resolve_system_proxy(&url("http://printer.local/"), &env, Some(&reg)).is_none());

        // socks= entry is the fallback for uncovered schemes.
        let reg = RegistryProxy {
            server: "http=proxy.corp:8080;socks=socks.corp".into(),
            override_list: String::new(),
            ..Default::default()
        };
        let p = resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!(
            (p.kind, p.host.as_str(), p.port),
            (ProxyKind::Socks5, "socks.corp", 1080)
        );

        // Environment wins over registry; NO_PROXY also bypasses the
        // registry proxy.
        let env = env_of(&[("HTTP_PROXY", "http://env.proxy:1234")]);
        let reg = RegistryProxy {
            server: "proxy.corp:8080".into(),
            override_list: String::new(),
            ..Default::default()
        };
        let p = resolve_system_proxy(&url("http://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!(p.host, "env.proxy");
        let env = env_of(&[("NO_PROXY", "example.com")]);
        assert!(resolve_system_proxy(&url("http://example.com/"), &env, Some(&reg)).is_none());
    }
}

#[cfg(test)]
mod tests_cov {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| map.get(name).cloned()
    }
    fn url(s: &str) -> ParsedUrl {
        parse_url(s).unwrap()
    }

    #[test]
    fn bypass_entry_edge_forms() {
        // Bracketed IPv6 with/without port; bare IPv6 kept whole.
        assert!(bypass_matches("[::1]:8080", ',', "::1", 8080));
        assert!(!bypass_matches("[::1]:8080", ',', "::1", 9090));
        assert!(bypass_matches("[::1]", ',', "::1", 80));
        assert!(bypass_matches("2001:db8::1", ',', "2001:db8::1", 80));
        assert!(!bypass_matches("2001:db8::1", ',', "2001:db8::2", 80));
        assert!(bypass_matches("[::1", ',', "::1", 80)); // malformed bracket tolerated
                                                         // Empty entries, wildcard-only, bad port suffix, CIDR never matches.
        assert!(!bypass_matches(", ,", ',', "example.com", 80));
        assert!(!bypass_matches("*.", ',', "example.com", 80));
        assert!(!bypass_matches(
            "example.com:banana",
            ',',
            "example.com",
            80
        ));
        assert!(!bypass_matches("10.0.0.0/8", ',', "10.0.0.5", 80));
        // <local> matches dot-less names only, not IPs or dotted hosts.
        assert!(bypass_matches("<local>", ';', "intranet", 80));
        assert!(!bypass_matches("<local>", ';', "10.0.0.5", 80));
        assert!(!bypass_matches("<local>", ';', "a.b", 80));
        // IP entry vs hostname and vice versa never suffix-match.
        assert!(!bypass_matches("0.5", ',', "10.0.0.5", 80));
        assert!(!bypass_matches("10.0.0.5", ',', "host10.0.0.5", 80));
        assert!(is_loopback("localhost") && is_loopback("x.localhost"));
        assert!(!is_loopback("notlocalhost") && !is_loopback("127.0.0.2"));
    }

    #[test]
    fn registry_and_env_value_edges() {
        let env = env_of(&[]);
        // Empty / whitespace registry server -> direct.
        for server in ["", "   ", "http=;https=", "garbage-without-equals=;"] {
            let reg = RegistryProxy {
                server: server.into(),
                override_list: String::new(),
                ..Default::default()
            };
            assert!(
                resolve_system_proxy(&url("http://example.com/"), &env, Some(&reg)).is_none(),
                "{server:?}"
            );
        }
        // socks= with explicit scheme and with explicit port.
        let reg = RegistryProxy {
            server: "socks=socks5://socks.corp:9999".into(),
            override_list: String::new(),
            ..Default::default()
        };
        let p = resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 9999));
        let reg = RegistryProxy {
            server: "socks=user@socks.corp:7777".into(),
            override_list: String::new(),
            ..Default::default()
        };
        let p = resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 7777));
        assert_eq!(p.username.as_deref(), Some("user"));
        // Per-scheme entry with userinfo; unknown proto ignored.
        let reg = RegistryProxy {
            server: "ftp=ftp.corp:21;http=user:pass@proxy.corp:8080".into(),
            override_list: String::new(),
            ..Default::default()
        };
        let p = resolve_system_proxy(&url("http://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!(p.username.as_deref(), Some("user"));
        // Unusable env value falls through to registry.
        let env = env_of(&[("HTTP_PROXY", "ftp://nope:21")]);
        let reg = RegistryProxy {
            server: "proxy.corp:8080".into(),
            override_list: String::new(),
            ..Default::default()
        };
        let p = resolve_system_proxy(&url("http://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!(p.host, "proxy.corp");
        // parse_proxy_value edges.
        assert!(parse_proxy_value("").is_none());
        assert!(parse_proxy_value("  ").is_none());
        assert_eq!(parse_proxy_value("proxy.corp").unwrap().port, 8080);
        // Public entry: unparseable URL -> None without touching env.
        assert!(system_proxy_for("not a url").is_none());
        assert!(system_proxy_for("ftp://example.com/").is_none());
    }
}

#[cfg(test)]
mod pac_tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read, Write};

    fn fixed_ctx() -> PacContext<'static> {
        // Local: Tue 2026-12-29 10:30:15. GMT: Mon 2026-12-28 23:05:00.
        PacContext {
            now: PacDateTime {
                year: 2026,
                month: 12,
                day: 29,
                weekday: 2,
                hour: 10,
                minute: 30,
                second: 15,
            },
            gmt_now: PacDateTime {
                year: 2026,
                month: 12,
                day: 28,
                weekday: 1,
                hour: 23,
                minute: 5,
                second: 0,
            },
            dns: &|host: &str| match host {
                "internal.corp" => Some(Ipv4Addr::new(10, 1, 2, 3)),
                "example.com" => Some(Ipv4Addr::new(93, 184, 216, 34)),
                _ => None,
            },
            my_ip: Some(Ipv4Addr::new(192, 168, 1, 50)),
            live_my_ip: false,
        }
    }

    fn eval(script: &str, url: &str) -> PacDecision {
        evaluate_pac(script, &parse_url(url).unwrap(), &fixed_ctx())
    }

    fn proxy_of(decision: PacDecision) -> ProxyConfig {
        match decision {
            PacDecision::Proxy(proxy) => proxy,
            other => panic!("expected proxy, got {other:?}"),
        }
    }

    #[test]
    fn pac_basic_direct_proxy_socks_and_chains() {
        let direct = "function FindProxyForURL(url, host) { return \"DIRECT\"; }";
        assert_eq!(eval(direct, "http://example.com/"), PacDecision::Direct);

        let p = proxy_of(eval(
            "function FindProxyForURL(url, host) { return \"PROXY proxy.corp:8080\"; }",
            "https://example.com/f",
        ));
        assert_eq!(
            (p.kind, p.host.as_str(), p.port),
            (ProxyKind::Http, "proxy.corp", 8080)
        );

        let p = proxy_of(eval(
            "function FindProxyForURL(url, host) { return \"SOCKS socks.corp:1080; DIRECT\"; }",
            "http://example.com/",
        ));
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 1080));

        // Chain: unusable/unsupported entries are skipped, first
        // usable wins; DIRECT later in chain is the fallback.
        let p = proxy_of(eval(
            "function FindProxyForURL(url, host) {
               return \"HTTPS tls.corp:443; SOCKS5 s.corp; PROXY p.corp:3128\";
             }",
            "http://example.com/",
        ));
        assert_eq!(
            (p.kind, p.host.as_str(), p.port),
            (ProxyKind::Socks5, "s.corp", 1080)
        );
        assert_eq!(
            eval(
                "function FindProxyForURL(url, host) { return \"GARBAGE x; direct\"; }",
                "http://example.com/"
            ),
            PacDecision::Direct
        );
        // Default ports and SOCKS4 keyword mapping.
        assert_eq!(proxy_of(parse_pac_result("PROXY p.corp")).port, 8080);
        let p = proxy_of(parse_pac_result("SOCKS4 s.corp:1081"));
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 1081));
        assert_eq!(parse_pac_result(""), PacDecision::Invalid);
        assert_eq!(parse_pac_result("PROXY"), PacDecision::Invalid);
        assert_eq!(parse_pac_result("WAT host:1"), PacDecision::Invalid);
        // FindProxyForURLEx entry point.
        assert_eq!(
            eval(
                "function FindProxyForURLEx(url, host) { return \"DIRECT\"; }",
                "http://example.com/"
            ),
            PacDecision::Direct
        );
    }

    #[test]
    fn pac_host_helpers() {
        let script = r#"
            function FindProxyForURL(url, host) {
                if (isPlainHostName(host)) return "DIRECT";
                if (dnsDomainIs(host, ".corp")) return "PROXY corp.proxy:8080";
                if (dnsDomainIs(host, "example.org")) return "PROXY org.proxy:8080";
                if (localHostOrDomainIs(host, "www.example.com")) return "PROXY www.proxy:8080";
                if (dnsDomainLevels(host) >= 3) return "PROXY deep.proxy:8080";
                return "DIRECT";
            }"#;
        assert_eq!(eval(script, "http://intranet/"), PacDecision::Direct);
        assert_eq!(
            proxy_of(eval(script, "http://mail.corp/")).host,
            "corp.proxy"
        );
        assert_eq!(
            proxy_of(eval(script, "http://example.org/")).host,
            "org.proxy"
        );
        assert_eq!(
            proxy_of(eval(script, "http://www.example.com/")).host,
            "www.proxy"
        );
        assert_eq!(
            proxy_of(eval(script, "http://a.b.c.example.net/")).host,
            "deep.proxy"
        );
        // localHostOrDomainIs plain-host form.
        let script = r#"function FindProxyForURL(url, host) {
            return localHostOrDomainIs(host, "intranet.corp") ? "DIRECT" : "PROXY p:8080";
        }"#;
        assert_eq!(eval(script, "http://intranet/"), PacDecision::Direct);
        assert_eq!(proxy_of(eval(script, "http://other/")).host, "p");
    }

    #[test]
    fn pac_network_helpers() {
        let script = r#"
            function FindProxyForURL(url, host) {
                if (isInNet(host, "10.0.0.0", "255.0.0.0")) return "DIRECT";
                if (isInNet(host, "93.184.216.0", "255.255.255.0")) return "PROXY ext:8080";
                if (!isResolvable(host)) return "PROXY dnsfail:8080";
                return "DIRECT";
            }"#;
        // DNS-resolved host inside 10/8.
        assert_eq!(eval(script, "http://internal.corp/"), PacDecision::Direct);
        // IP-literal host, and DNS host in the external net.
        assert_eq!(eval(script, "http://10.9.8.7/"), PacDecision::Direct);
        assert_eq!(proxy_of(eval(script, "http://example.com/")).host, "ext");
        assert_eq!(proxy_of(eval(script, "http://93.184.216.9/")).host, "ext");
        assert_eq!(
            proxy_of(eval(script, "http://nope.invalid/")).host,
            "dnsfail"
        );

        let script = r#"function FindProxyForURL(url, host) {
            if (dnsResolve(host) == "10.1.2.3") return "PROXY resolved:8080";
            if (myIpAddress() == "192.168.1.50") return "PROXY myip:8080";
            if (convert_addr("10.0.0.1") == 167772161) return "PROXY conv:8080";
            return "DIRECT";
        }"#;
        assert_eq!(
            proxy_of(eval(script, "http://internal.corp/")).host,
            "resolved"
        );
        assert_eq!(proxy_of(eval(script, "http://example.com/")).host, "myip");
    }

    #[test]
    fn pac_sh_exp_match_and_url_arg() {
        let script = r#"function FindProxyForURL(url, host) {
            if (shExpMatch(url, "http://*.example.com/*")) return "PROXY wild:8080";
            if (shExpMatch(host, "www?.example.net")) return "PROXY q:8080";
            if (shExpMatch(host, "*.EXAMPLE.com")) return "PROXY case:8080";
            return "DIRECT";
        }"#;
        assert_eq!(
            proxy_of(eval(script, "http://www.example.com/a/b")).host,
            "wild"
        );
        assert_eq!(
            proxy_of(eval(script, "https://www1.example.net/")).host,
            "q"
        );
        // Case-sensitive: uppercase pattern must not match.
        assert_eq!(eval(script, "https://x.example.com/"), PacDecision::Direct);
        assert!(sh_exp_match("abc", "a*c") && sh_exp_match("", "*") && sh_exp_match("a", "?"));
        assert!(!sh_exp_match("abc", "a?") && !sh_exp_match("abc", "abd"));
    }

    #[test]
    fn pac_language_subset() {
        let script = r#"
            var fallback = "PROXY fallback.corp:8080";
            function pick(host) {
                var parts = host.split(".");
                var n = parts.length;
                var joined = "";
                for (var i = 0; i < n; i++) { joined += parts[i]; }
                var count = 0;
                while (count < 3) { count++; }
                if (joined == "wwwexamplecom" && count == 3) return "PROXY " + "joined" + ".corp:" + 8080;
                return fallback;
            }
            function FindProxyForURL(url, host) {
                var lower = host.toLowerCase();
                if (lower.indexOf("example") >= 0 && lower.substring(0, 3) == "www") {
                    return pick(lower);
                } else if (host.length > 20 || !(1 < 2)) {
                    return "DIRECT";
                }
                var result = (host == "a.b") ? "DIRECT" : fallback;
                return result;
            }"#;
        let p = proxy_of(eval(script, "http://WWW.EXAMPLE.COM/"));
        assert_eq!((p.host.as_str(), p.port), ("joined.corp", 8080));
        assert_eq!(eval(script, "http://a.b/"), PacDecision::Direct);
        assert_eq!(
            proxy_of(eval(script, "http://other.net/")).host,
            "fallback.corp"
        );

        // Arithmetic, comparisons, assignment ops, comments.
        let script = r#"// line comment
            /* block */ function FindProxyForURL(url, host) {
                var x = 2 * 3 + 1; x -= 2; // 5
                if (x === 5 && x != "6" && 10 % 3 == 1 && 7 / 2 > 3) return "PROXY math:8080";
                return "DIRECT";
            }"#;
        assert_eq!(proxy_of(eval(script, "http://example.com/")).host, "math");
    }

    #[test]
    fn pac_time_and_date_helpers() {
        // Fixed local clock: Tue 2026-12-29 10:30:15; GMT Mon 23:05.
        let check = |expr: &str| {
            let script =
                format!("function FindProxyForURL(url, host) {{ return ({expr}) ? \"PROXY yes:8080\" : \"DIRECT\"; }}");
            eval(&script, "http://example.com/") != PacDecision::Direct
        };
        assert!(check("weekdayRange(\"TUE\")"));
        assert!(check("weekdayRange(\"MON\", \"FRI\")"));
        assert!(!check("weekdayRange(\"SAT\", \"SUN\")"));
        assert!(check("weekdayRange(\"FRI\", \"WED\")")); // wraps week
        assert!(check("weekdayRange(\"MON\", \"GMT\")"));
        assert!(!check("weekdayRange(\"TUE\", \"GMT\")"));

        assert!(check("timeRange(10)"));
        assert!(!check("timeRange(11)"));
        assert!(check("timeRange(9, 17)"));
        assert!(!check("timeRange(17, 9)")); // wraps midnight, 10:30 outside
        assert!(check("timeRange(10, 0, 11, 0)"));
        assert!(!check("timeRange(10, 31, 11, 0)"));
        assert!(check("timeRange(10, 30, 0, 10, 31, 0)"));
        assert!(check("timeRange(23, \"GMT\")"));
        assert!(!check("timeRange(10, \"GMT\")"));

        assert!(check("dateRange(29)"));
        assert!(check("dateRange(28, 30)"));
        assert!(!check("dateRange(1, 15)"));
        assert!(check("dateRange(\"DEC\")"));
        assert!(check("dateRange(\"NOV\", \"DEC\")"));
        assert!(!check("dateRange(\"JAN\", \"MAR\")"));
        assert!(check("dateRange(29, \"DEC\")"));
        assert!(check("dateRange(29, \"DEC\", 2026)"));
        assert!(!check("dateRange(29, \"DEC\", 2025)"));
        assert!(check("dateRange(1, \"DEC\", 31, \"DEC\")"));
        assert!(check("dateRange(1, \"DEC\", 2026, 31, \"DEC\", 2026)"));
        assert!(check("dateRange(28, \"GMT\")"));
    }

    #[test]
    fn pac_resolve_integration_precedence() {
        let env_none = |_: &str| None;
        let reg = RegistryProxy {
            server: "manual.corp:3128".into(),
            override_list: "example.com".into(),
            auto_config_url: Some("http://pac.corp/proxy.pac".into()),
            pac_script: Some(
                "function FindProxyForURL(url, host) { return \"PROXY pac.corp:8080\"; }".into(),
            ),
        };
        let url = parse_url("http://example.com/").unwrap();
        // PAC wins over manual server and ignores ProxyOverride.
        let p = resolve_system_proxy_ctx(&url, &env_none, Some(&reg), &fixed_ctx()).unwrap();
        assert_eq!(p.host, "pac.corp");

        // Explicit PAC DIRECT does not fall back to manual.
        let mut reg_direct = reg.clone();
        reg_direct.pac_script =
            Some("function FindProxyForURL(url, host) { return \"DIRECT\"; }".into());
        assert!(
            resolve_system_proxy_ctx(&url, &env_none, Some(&reg_direct), &fixed_ctx()).is_none()
        );

        // Broken PAC falls back to manual (override cleared here).
        let mut reg_broken = reg.clone();
        reg_broken.override_list = String::new();
        reg_broken.pac_script = Some("this is not javascript {{{".into());
        let p = resolve_system_proxy_ctx(&url, &env_none, Some(&reg_broken), &fixed_ctx()).unwrap();
        assert_eq!(p.host, "manual.corp");

        // Env proxy and NO_PROXY both win over PAC.
        let env_map: HashMap<String, String> =
            [("HTTP_PROXY".to_string(), "http://env.corp:1234".to_string())].into();
        let env = |name: &str| env_map.get(name).cloned();
        let p = resolve_system_proxy_ctx(&url, &env, Some(&reg), &fixed_ctx()).unwrap();
        assert_eq!(p.host, "env.corp");
        let env_map: HashMap<String, String> =
            [("NO_PROXY".to_string(), "example.com".to_string())].into();
        let env = |name: &str| env_map.get(name).cloned();
        assert!(resolve_system_proxy_ctx(&url, &env, Some(&reg), &fixed_ctx()).is_none());
    }

    #[test]
    fn pac_robustness_never_panics_or_hangs() {
        for script in [
            "",
            "   ",
            "function FindProxyForURL(url, host) { return 42; }",
            "function Other(url, host) { return \"DIRECT\"; }",
            "function FindProxyForURL(url, host) { return \"unterminated; }",
            "function FindProxyForURL(url, host) { if (/regex/.test(host)) return \"DIRECT\"; }",
            "function FindProxyForURL(url, host) { return unknownFn(host); }",
            "function FindProxyForURL(url, host) { var x = ; }",
        ] {
            assert_eq!(
                eval(script, "http://example.com/"),
                PacDecision::Invalid,
                "{script:?}"
            );
        }
        // Infinite loop is cut by the step budget.
        assert_eq!(
            eval(
                "function FindProxyForURL(url, host) { while (true) {} return \"DIRECT\"; }",
                "http://example.com/"
            ),
            PacDecision::Invalid
        );
        // Unbounded recursion is cut by the depth budget.
        assert_eq!(
            eval(
                "function f() { return f(); }
                 function FindProxyForURL(url, host) { return f(); }",
                "http://example.com/"
            ),
            PacDecision::Invalid
        );
        // Oversized script refused.
        let big = format!(
            "function FindProxyForURL(url, host) {{ return \"DIRECT\"; }} //{}",
            "x".repeat(PAC_MAX_SCRIPT)
        );
        assert_eq!(eval(&big, "http://example.com/"), PacDecision::Invalid);
    }

    #[test]
    fn pac_fetch_file_and_http() {
        let dir = std::env::temp_dir().join(format!("jdm-pac-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("proxy.pac");
        std::fs::write(
            &file,
            "function FindProxyForURL(url, host) { return \"DIRECT\"; }",
        )
        .unwrap();
        let file_url = format!("file://{}", file.display());
        assert!(fetch_pac_script(&file_url, 3).unwrap().contains("DIRECT"));
        assert!(fetch_pac_script(&file.display().to_string(), 3).is_some());
        assert!(fetch_pac_cached(&file_url).is_some());
        assert!(fetch_pac_script("https://pac.corp/proxy.pac", 3).is_none());
        assert!(fetch_pac_script("file:///nonexistent/nope.pac", 3).is_none());
        let _ = std::fs::remove_dir_all(&dir);

        // Local HTTP server: redirect, then chunked 200.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for response in [
                "HTTP/1.1 302 Found\r\nLocation: /real.pac\r\nContent-Length: 0\r\n\r\n"
                    .to_string(),
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n"
                    .to_string(),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        let script = fetch_pac_script(&format!("http://127.0.0.1:{port}/proxy.pac"), 3).unwrap();
        assert_eq!(script, "hello");
        server.join().unwrap();
    }

    #[test]
    fn pac_datetime_from_unix() {
        let epoch = PacDateTime::from_unix_utc(0);
        assert_eq!(
            (epoch.year, epoch.month, epoch.day, epoch.weekday),
            (1970, 1, 1, 4) // Thursday
        );
        // 1700000000 = 2023-11-14 22:13:20 UTC, Tuesday.
        let t = PacDateTime::from_unix_utc(1_700_000_000);
        assert_eq!(
            (t.year, t.month, t.day, t.weekday, t.hour, t.minute, t.second),
            (2023, 11, 14, 2, 22, 13, 20)
        );
    }
}

#[cfg(test)]
mod pac_cov_tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn fixed_ctx() -> PacContext<'static> {
        // Local: Tue 2026-12-29 10:30:15. GMT: Mon 2026-12-28 23:05:00.
        PacContext {
            now: PacDateTime {
                year: 2026,
                month: 12,
                day: 29,
                weekday: 2,
                hour: 10,
                minute: 30,
                second: 15,
            },
            gmt_now: PacDateTime {
                year: 2026,
                month: 12,
                day: 28,
                weekday: 1,
                hour: 23,
                minute: 5,
                second: 0,
            },
            dns: &|host: &str| match host {
                "internal.corp" => Some(Ipv4Addr::new(10, 1, 2, 3)),
                "example.com" => Some(Ipv4Addr::new(93, 184, 216, 34)),
                _ => None,
            },
            my_ip: Some(Ipv4Addr::new(192, 168, 1, 50)),
            live_my_ip: false,
        }
    }

    fn eval(script: &str) -> PacDecision {
        evaluate_pac(
            script,
            &parse_url("http://example.com/").unwrap(),
            &fixed_ctx(),
        )
    }

    /// True when the PAC expression evaluates truthy.
    fn yes_expr(expr: &str) -> bool {
        eval(&format!(
            "function FindProxyForURL(url, host) {{ return ({expr}) ? 'PROXY yes:8080' : 'DIRECT'; }}"
        )) != PacDecision::Direct
    }

    /// True when the PAC function body returns the proxy.
    fn yes_body(body: &str) -> bool {
        eval(&format!("function FindProxyForURL(url, host) {{ {body} }}")) != PacDecision::Direct
    }

    fn host_of(decision: PacDecision) -> String {
        match decision {
            PacDecision::Proxy(proxy) => proxy.host,
            _ => String::new(),
        }
    }

    fn s(value: &str) -> PacValue {
        PacValue::Str(value.to_string())
    }

    fn n(value: f64) -> PacValue {
        PacValue::Num(value)
    }

    #[test]
    fn pac_value_conversions() {
        assert!(!PacValue::Undefined.truthy());
        assert!(!PacValue::Null.truthy());
        assert!(PacValue::Bool(true).truthy());
        assert!(!PacValue::Bool(false).truthy());
        assert!(n(1.5).truthy() && !n(0.0).truthy() && !n(f64::NAN).truthy());
        assert!(s("x").truthy() && !s("").truthy());
        assert!(PacValue::Array(vec![]).truthy());

        assert_eq!(PacValue::Bool(true).to_num(), 1.0);
        assert_eq!(PacValue::Bool(false).to_num(), 0.0);
        assert_eq!(PacValue::Null.to_num(), 0.0);
        assert!(PacValue::Undefined.to_num().is_nan());
        assert!(PacValue::Array(vec![n(1.0)]).to_num().is_nan());
        assert_eq!(s(" 2.5 ").to_num(), 2.5);
        assert!(s("nope").to_num().is_nan());

        assert_eq!(PacValue::Undefined.to_str(), "undefined");
        assert_eq!(PacValue::Null.to_str(), "null");
        assert_eq!(PacValue::Bool(true).to_str(), "true");
        assert_eq!(n(f64::NAN).to_str(), "NaN");
        assert_eq!(n(42.0).to_str(), "42");
        assert_eq!(n(1.5).to_str(), "1.5");
        assert_eq!(
            PacValue::Array(vec![n(1.0), s("x"), PacValue::Null]).to_str(),
            "1,x,null"
        );

        assert!(PacValue::Null.loose_eq(&PacValue::Undefined));
        assert!(PacValue::Undefined.loose_eq(&PacValue::Null));
        assert!(PacValue::Bool(true).loose_eq(&PacValue::Bool(true)));
        assert!(!PacValue::Bool(true).loose_eq(&PacValue::Bool(false)));
        assert!(s("5").loose_eq(&n(5.0)));
        assert!(PacValue::Bool(true).loose_eq(&n(1.0)));
        assert!(!n(f64::NAN).loose_eq(&n(f64::NAN)));
    }

    #[test]
    fn pac_lexer_escapes_numbers_and_errors() {
        let tokens = pac_lex(r#""\n\t\r\0\x41\u0042\q\"""#).unwrap();
        assert_eq!(tokens[0], PacToken::Str("\n\t\r\0ABq\"".to_string()));
        let tokens = pac_lex("0x1F 0X10 .5 1e+3").unwrap();
        assert_eq!(tokens[0], PacToken::Num(31.0));
        assert_eq!(tokens[1], PacToken::Num(16.0));
        assert_eq!(tokens[2], PacToken::Num(0.5));
        assert_eq!(tokens[3], PacToken::Num(1000.0));
        // Backtick strings keep backslashes literally.
        let tokens = pac_lex(r"`a\nb`").unwrap();
        assert_eq!(tokens[0], PacToken::Str(r"a\nb".to_string()));

        for bad in [
            "/* unterminated",
            "\"line\nbreak\"",
            "~",
            "0x",
            "\"trailing\\",
            "'\\xZZ'",
            "'\\uZZZZ'",
        ] {
            assert!(pac_lex(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn pac_parser_and_statement_constructs() {
        for body in [
            "var i = 0; for (;;) { i++; if (i >= 3) break; } return i == 3 ? 'PROXY yes:8080' : 'DIRECT';",
            "var i = 0; for (; i < 3;) { i++; } return i == 3 ? 'PROXY yes:8080' : 'DIRECT';",
            "var s = 0; for (var i = 0;; i++) { if (i >= 3) break; s += i; } return s == 3 ? 'PROXY yes:8080' : 'DIRECT';",
            "var s = 0; var i; for (i = 0; i < 3; i++) s += i; return s == 3 ? 'PROXY yes:8080' : 'DIRECT';",
            "var s = 0; for (let i = 0; i < 5; i++) { if (i == 2) continue; s += i; } return s == 8 ? 'PROXY yes:8080' : 'DIRECT';",
            "var i = 0; var s = 0; while (i < 5) { i++; if (i == 2) continue; if (i == 4) break; s += i; } return s == 4 ? 'PROXY yes:8080' : 'DIRECT';",
            "while (true) { return 'PROXY yes:8080'; }",
            "for (;;) { return 'PROXY yes:8080'; }",
            "if (true); else return 'DIRECT'; return 'PROXY yes:8080';",
            "function inner() { return 1; } return 'PROXY yes:8080';",
            "var a, b = 2, c; return a === undefined && b == 2 && c === undefined ? 'PROXY yes:8080' : 'DIRECT';",
            "const a = 1; let b = 2; return a + b == 3 ? 'PROXY yes:8080' : 'DIRECT';",
            "undeclared = 7; return undeclared == 7 ? 'PROXY yes:8080' : 'DIRECT';",
            "var x = 1; ++x; --x; ++x; return x == 2 ? 'PROXY yes:8080' : 'DIRECT';",
            "var x = 3; x--; return x == 2 ? 'PROXY yes:8080' : 'DIRECT';",
            "var x = (1, 2, 3); return x == 3 ? 'PROXY yes:8080' : 'DIRECT';",
            "{ var x = 1; } return x == 1 ? 'PROXY yes:8080' : 'DIRECT';",
            "var a; var b; a = b = 3; return a == 3 && b == 3 ? 'PROXY yes:8080' : 'DIRECT';",
            "var x = 2; x *= 3; x /= 2; x %= 2; return x == 1 ? 'PROXY yes:8080' : 'DIRECT';",
            "var t = 'a'; t += 'b' + 1; return t == 'ab1' ? 'PROXY yes:8080' : 'DIRECT';",
            "var x = 0; false && (x = 1); true || (x = 2); return x == 0 ? 'PROXY yes:8080' : 'DIRECT';",
        ] {
            assert!(yes_body(body), "{body}");
        }

        // Bare `return;` and `return }` in a helper yield undefined.
        for script in [
            "function helper() { return; } \
             function FindProxyForURL(url, host) { return typeof helper() == 'undefined' ? 'PROXY yes:8080' : 'DIRECT'; }",
            "function helper() { return } \
             function FindProxyForURL(url, host) { return typeof helper() == 'undefined' ? 'PROXY yes:8080' : 'DIRECT'; }",
            // Top-level return does not stop the entry point.
            "return; function FindProxyForURL(url, host) { return 'PROXY yes:8080'; }",
            "var g = 5; function FindProxyForURL(url, host) { return g == 5 ? 'PROXY yes:8080' : 'DIRECT'; }",
        ] {
            assert_ne!(eval(script), PacDecision::Direct, "{script}");
        }

        for script in [
            "function FindProxyForURL(url, host) { 1 = 2; }",
            "function FindProxyForURL(url, host) { ++1; }",
            "function FindProxyForURL(url, host) { 1++; }",
            "function 123() {}",
            "function FindProxyForURL(url, host) { return ('x')(); }",
            "function FindProxyForURL(url, host) { var v = 42; return v.nope(); }",
            "function FindProxyForURL(url, host) { return 'abc'.nope(); }",
            "function FindProxyForURL(url, host) { return [1].nope(); }",
            "break; function FindProxyForURL(url, host) { return 'DIRECT'; }",
            "unknownTop(); function FindProxyForURL(url, host) { return 'DIRECT'; }",
        ] {
            assert_eq!(eval(script), PacDecision::Invalid, "{script}");
        }

        // Parser at EOF stays on the EOF token; non-ident is rejected.
        let mut parser = PacParser {
            tokens: vec![PacToken::Eof],
            pos: 0,
        };
        assert_eq!(parser.next(), PacToken::Eof);
        assert_eq!(parser.next(), PacToken::Eof);
        assert!(parser.take_ident().is_none());

        // Operators the parser never produces are refused, not guessed.
        let ctx = fixed_ctx();
        let mut interp = PacInterp {
            ctx: &ctx,
            functions: HashMap::new(),
            steps: 0,
            depth: 0,
        };
        let mut scopes = vec![HashMap::new()];
        assert!(interp
            .eval(
                &PacExpr::Unary("~".to_string(), Box::new(PacExpr::Lit(n(1.0)))),
                &mut scopes
            )
            .is_none());
        assert!(interp
            .eval_binary(
                "~",
                &PacExpr::Lit(n(1.0)),
                &PacExpr::Lit(n(2.0)),
                &mut scopes
            )
            .is_none());
        assert!(pac_arith("~", &n(1.0), &n(2.0)).is_none());
    }

    #[test]
    fn pac_operators_precedence_and_types() {
        for expr in [
            "2 + 3 * 4 == 14",
            "(2 + 3) * 4 == 20",
            "10 - 4 - 3 == 3",
            "2 * 3 % 4 == 2",
            "1 + 2 < 4 == true",
            "!false && true",
            "(false || 'x') == 'x'",
            "(0 || '') == ''",
            "(1 && 2) == 2",
            "(0 && 2) == 0",
            "'a' < 'b' && 'b' >= 'b' && 'c' > 'b' && 'a' <= 'a'",
            "3 !== '3' && 3 === 3 && 'a' !== 'b'",
            "-'5' == -5 && +'5' == 5",
            "(-'x') != (-'x')",
            "typeof undefined == 'undefined'",
            "typeof null == 'object'",
            "typeof [1] == 'object'",
            "typeof true == 'boolean'",
            "typeof 1 == 'number'",
            "typeof 'x' == 'string'",
            "!false && null == undefined && undefined == null",
            "[1, 2, 3].length == 3",
            "'abc'.length == 3",
            "typeof (42).length == 'undefined'",
            "'abc'[1] == 'b'",
            "typeof 'abc'[9] == 'undefined'",
            "[10, 20][0] == 10",
            "typeof [10][-1] == 'undefined'",
            "typeof [10][0.5] == 'undefined'",
            "typeof (42)[0] == 'undefined'",
            "0x10 == 16 && .5 * 2 == 1 && 1e3 == 1000",
            "(1 < 2 ? 3 < 4 ? 'a' : 'b' : 'c') == 'a'",
            "'x' + null == 'xnull' && 'x' + true == 'xtrue'",
            "true + 1 == 2 && null + 1 == 1",
        ] {
            assert!(yes_expr(expr), "{expr}");
        }
        for expr in ["1 > 2", "'b' < 'a'", "null === undefined", "1 === '1'"] {
            assert!(!yes_expr(expr), "{expr}");
        }
    }

    #[test]
    fn pac_string_and_array_methods() {
        for expr in [
            "'Hello World'.lastIndexOf('o') == 7",
            "'hello'.lastIndexOf('z') == -1",
            "'hello'.indexOf('z') == -1",
            "'hello'.includes('ell') && !'hello'.includes('z')",
            "'hello'.startsWith('he') && 'hello'.endsWith('lo')",
            "'AbC'.toUpperCase() == 'ABC'",
            "'  x  '.trim() == 'x'",
            "'abc'.charAt(1) == 'b' && 'abc'.charAt(99) == ''",
            "'a'.charCodeAt(0) == 97",
            "'a'.charCodeAt(9) != 'a'.charCodeAt(9)",
            "'abcdef'.slice(-3, -1) == 'de'",
            "'abcdef'.slice(2) == 'cdef'",
            "'abcdef'.slice(4, 2) == ''",
            "'abcdef'.slice(-99) == 'abcdef'",
            "'abcdef'.slice(0, -99) == ''",
            "'abcdef'.substr(-2) == 'ef'",
            "'abcdef'.substr(1, 3) == 'bcd'",
            "'abcdef'.substr(1) == 'bcdef'",
            "'abcdef'.substr(2, -1) == ''",
            "'abcdef'.substring(-5, 2) == 'ab'",
            "'abcdef'.substring(3, 1) == 'bc'",
            "'abcdef'.substring(2) == 'cdef'",
            "'a,b,c'.split(',').length == 3",
            "'abc'.split('').length == 3 && 'abc'.split('')[1] == 'b'",
            "'a,b'.split(',').join('-') == 'a-b'",
            "'aaa'.replace('a', 'b') == 'baa'",
            "'a'.concat('b') == 'ab'",
            "(42).toString() == '42'",
            "true.toString() == 'true'",
            "[1, 2].toString() == '1,2'",
            "'x'.toString() == 'x'",
            "[10, 20].indexOf(20) == 1 && [10, 20].indexOf(99) == -1",
            "[1, 2].join(',') == '1,2'",
        ] {
            assert!(yes_expr(expr), "{expr}");
        }
        assert!(pac_method(&n(1.0), "nope", &[]).is_none());
        assert!(pac_method(&s("x"), "nope", &[]).is_none());
        assert!(pac_method(&PacValue::Array(vec![]), "nope", &[]).is_none());
    }

    #[test]
    fn pac_builtins_more_and_live_helpers() {
        for expr in [
            "typeof alert('x') == 'undefined'",
            "isResolvableEx('example.com') == false",
            "dnsResolve('nope.invalid') === null",
            "dnsResolve('') === null",
            "dnsResolveEx('example.com') == ''",
            "myIpAddressEx() == '192.168.1.50'",
            "isInNetEx('10.1.2.3', '10.0.0.0', '255.0.0.0')",
            "!isInNet('example.com', 'bad', '255.0.0.0')",
            "!isInNet('example.com', '10.0.0.0', 'bad')",
            "!isInNet('', '10.0.0.0', '255.0.0.0')",
            "convert_addr('10.0.0.1') == 167772161",
            "convert_addr('bad') == 0",
            "sortIpAddressList('1.2.3.4') == '1.2.3.4'",
            "getClientVersion() == '1.0'",
            "dnsDomainIs('www.example.org', 'example.org')",
            "!dnsDomainIs('notexample.org', 'example.org')",
            "!localHostOrDomainIs('www', 'example.com')",
            "localHostOrDomainIs('www.example.com', 'www.example.com')",
            "isPlainHostName('intranet') && !isPlainHostName('a.b')",
            "isResolvable('127.0.0.1')",
        ] {
            assert!(yes_expr(expr), "{expr}");
        }
        // Oversized glob inputs are refused.
        assert!(!sh_exp_match(&"a".repeat(4097), "*"));
        assert!(!sh_exp_match("a", &"*".repeat(4097)));

        // Live helpers: loopback resolution is offline and exact;
        // my-IP probing may legitimately find no route, so only the
        // type of the result is asserted.
        assert_eq!(
            live_dns_resolve("127.0.0.1"),
            Some(Ipv4Addr::new(127, 0, 0, 1))
        );
        assert_eq!(live_dns_resolve("::1"), None);
        let _ = live_my_ip();
        let live = PacContext::live();
        assert!((1..=12).contains(&live.now.month));
        assert!((1..=31).contains(&live.gmt_now.day));
        let mut ctx = fixed_ctx();
        ctx.my_ip = None;
        ctx.live_my_ip = true;
        assert_ne!(
            evaluate_pac(
                "function FindProxyForURL(url, host) { \
                   return typeof myIpAddress() == 'string' ? 'PROXY yes:8080' : 'DIRECT'; }",
                &parse_url("http://example.com/").unwrap(),
                &ctx
            ),
            PacDecision::Direct
        );
    }

    #[test]
    fn pac_date_time_range_edges() {
        let ctx = fixed_ctx();
        assert!(!weekday_range(&ctx, &[]));
        assert!(!weekday_range(&ctx, &[s("XYZ")]));
        assert!(weekday_range(&ctx, &[s("TUE"), s("TUE")]));
        assert!(weekday_range(&ctx, &[s("tuesday")]));

        assert!(!time_range(&ctx, &[s("x")]));
        assert!(!time_range(&ctx, &[n(1.0), n(2.0), n(3.0)]));
        assert!(!time_range(&ctx, &[n(1.0), n(2.0), n(3.0), n(4.0), n(5.0)]));
        assert!(!time_range(&ctx, &[n(24.0), n(25.0)]));
        assert!(!time_range(&ctx, &[n(10.0), n(60.0), n(11.0), n(0.0)]));
        assert!(!time_range(
            &ctx,
            &[n(10.0), n(0.0), n(60.0), n(11.0), n(0.0), n(0.0)]
        ));
        assert!(time_range(&ctx, &[n(0.0), n(0.0)])); // all day
        assert!(time_range(&ctx, &[n(10.0), n(30.0), n(10.0), n(30.0)]));
        assert!(time_range(&ctx, &[n(22.0), n(11.0)])); // wraps, inside
        assert!(!time_range(&ctx, &[n(24.0)]));
        assert!(time_range(&ctx, &[n(23.0), s("gmt")]));

        assert!(date_range(&ctx, &[n(28.0), n(5.0)])); // wraps month
        assert!(!date_range(&ctx, &[n(30.0), n(5.0)]));
        assert!(!date_range(&ctx, &[s("XYZ")]));
        assert!(!date_range(&ctx, &[n(1.0), n(2.0), n(3.0), n(4.0), n(5.0)]));
        assert!(!date_range(&ctx, &[PacValue::Bool(true)]));
        assert!(!date_range(&ctx, &[n(0.0)]));
        assert!(date_range(&ctx, &[n(2026.0)])); // year only
        assert!(!date_range(&ctx, &[n(2025.0)]));
        assert!(date_range(&ctx, &[s("DEC"), s("JAN")])); // wraps year
        assert!(date_range(
            &ctx,
            &[n(1.0), s("DEC"), n(2026.0), n(31.0), s("JAN"), n(2026.0)]
        ));
        assert!(date_range(
            &ctx,
            &[n(29.0), s("DEC"), n(2026.0), n(29.0), s("DEC"), n(2026.0)]
        ));
        // Same wrapping range viewed from June is outside.
        let mut june = fixed_ctx();
        june.now.month = 6;
        june.now.day = 15;
        assert!(!date_range(
            &june,
            &[n(1.0), s("DEC"), n(2026.0), n(31.0), s("JAN"), n(2026.0)]
        ));
        assert!(date_range(&june, &[s("JUN")]));

        let epoch = PacDateTime::from_unix_utc(-1);
        assert_eq!(
            (
                epoch.year,
                epoch.month,
                epoch.day,
                epoch.weekday,
                epoch.hour
            ),
            (1969, 12, 31, 3, 23)
        );
        let leap = PacDateTime::from_unix_utc(951_782_400);
        assert_eq!(
            (leap.year, leap.month, leap.day, leap.weekday),
            (2000, 2, 29, 2)
        );
    }

    fn serve(responses: Vec<Vec<u8>>) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(&response);
            }
        });
        (port, handle)
    }

    #[test]
    fn pac_fetch_http_errors_and_redirects() {
        // LF-only header split and a plain (non-chunked) body.
        let (port, server) = serve(vec![b"HTTP/1.0 200 OK\n\nlf-body".to_vec()]);
        assert_eq!(
            fetch_pac_script(&format!("http://127.0.0.1:{port}/p.pac"), 3).as_deref(),
            Some("lf-body")
        );
        server.join().unwrap();

        let (port, server) = serve(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nplain".to_vec()
        ]);
        assert_eq!(
            fetch_pac_script(&format!("http://127.0.0.1:{port}/p.pac"), 3).as_deref(),
            Some("plain")
        );
        server.join().unwrap();

        for response in [
            b"HTTP/1.1 404 Not Found\r\n\r\nnope".to_vec(),
            b"HTTP/1.1 abc Weird\r\n\r\nnope".to_vec(),
            b"garbage-without-header-split".to_vec(),
            b"HTTP/1.1 302 Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
            b"HTTP/1.1 302 Found\r\nLocation: real.pac\r\n\r\n".to_vec(),
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel".to_vec(),
        ] {
            let (port, server) = serve(vec![response]);
            assert!(
                fetch_pac_script(&format!("http://127.0.0.1:{port}/p.pac"), 3).is_none(),
                "port {port}"
            );
            server.join().unwrap();
        }

        // Redirect budget exhausted.
        let (port, server) = serve(vec![
            b"HTTP/1.1 302 Found\r\nLocation: /real.pac\r\n\r\n".to_vec()
        ]);
        assert!(fetch_pac_script(&format!("http://127.0.0.1:{port}/p.pac"), 0).is_none());
        server.join().unwrap();

        // Absolute-URL redirect to a second server.
        let (real_port, real_server) = serve(vec![b"HTTP/1.1 200 OK\r\n\r\nreal-body".to_vec()]);
        let (port, server) = serve(vec![format!(
            "HTTP/1.1 301 Moved\r\nLocation: http://127.0.0.1:{real_port}/real.pac\r\n\r\n"
        )
        .into_bytes()]);
        assert_eq!(
            fetch_pac_script(&format!("http://127.0.0.1:{port}/p.pac"), 3).as_deref(),
            Some("real-body")
        );
        server.join().unwrap();
        real_server.join().unwrap();

        // Oversized raw response and oversized decoded body.
        let big_raw = format!(
            "HTTP/1.1 200 OK\r\n\r\n{}",
            "x".repeat(PAC_MAX_SCRIPT + 70_000)
        );
        let (port, server) = serve(vec![big_raw.into_bytes()]);
        assert!(fetch_pac_script(&format!("http://127.0.0.1:{port}/p.pac"), 3).is_none());
        server.join().unwrap();
        let big_body = format!(
            "HTTP/1.1 200 OK\r\n\r\n{}",
            "x".repeat(PAC_MAX_SCRIPT + 1_000)
        );
        let (port, server) = serve(vec![big_body.into_bytes()]);
        assert!(fetch_pac_script(&format!("http://127.0.0.1:{port}/p.pac"), 3).is_none());
        server.join().unwrap();

        // Connection refused and unsupported schemes fail cleanly.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = listener.local_addr().unwrap().port();
        drop(listener);
        assert!(fetch_pac_script(&format!("http://127.0.0.1:{dead_port}/p.pac"), 3).is_none());
        assert!(fetch_pac_script("ftp://127.0.0.1/p.pac", 3).is_none());

        assert_eq!(
            decode_chunked(b"5;ext=1\r\nhello\r\n0\r\n\r\n").as_deref(),
            Some(&b"hello"[..])
        );
        assert!(decode_chunked(b"zz\r\nhello\r\n").is_none());
        assert!(decode_chunked(b"5\r\nhel").is_none());
        assert!(decode_chunked(b"no-crlf").is_none());
        assert!(decode_chunked(b"ffffff\r\nx").is_none());
        assert_eq!(percent_decode("%41%20x%zz%4"), "A x%zz%4");
        assert_eq!(percent_decode("plain"), "plain");
    }

    #[test]
    fn pac_fetch_file_edges_and_cache() {
        let dir = std::env::temp_dir().join(format!("jdm-pac-cov-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let spaced = dir.join("a b.pac");
        std::fs::write(&spaced, "DIRECT-body").unwrap();
        let spaced_url = format!("file://localhost{}/a%20b.pac", dir.display());
        assert_eq!(
            fetch_pac_script(&spaced_url, 3).as_deref(),
            Some("DIRECT-body")
        );

        let big = dir.join("big.pac");
        std::fs::write(&big, vec![b'x'; PAC_MAX_SCRIPT + 1]).unwrap();
        assert!(fetch_pac_script(&format!("file://{}", big.display()), 3).is_none());
        assert!(fetch_pac_script(&big.display().to_string(), 3).is_none());
        // Windows drive form is normalised before the read attempt.
        assert!(fetch_pac_script("file:///C:/nonexistent-xyz.pac", 3).is_none());

        // Cache: repeat fetches hit the cache, and enough distinct
        // URLs roll the bounded cache over.
        for i in 0..12 {
            let file = dir.join(format!("cache{i}.pac"));
            std::fs::write(&file, format!("body-{i}")).unwrap();
            let file_url = format!("file://{}", file.display());
            assert_eq!(
                fetch_pac_cached(&file_url).as_deref(),
                Some(format!("body-{i}").as_str())
            );
            assert!(fetch_pac_cached(&file_url).is_some());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pac_chains_and_precedence_more() {
        assert_eq!(parse_pac_result("SOCKS ; DIRECT"), PacDecision::Direct);
        assert_eq!(
            parse_pac_result("SOCKS ftp://bad; DIRECT"),
            PacDecision::Direct
        );
        assert_eq!(
            parse_pac_result("PROXY ftp://bad; DIRECT"),
            PacDecision::Direct
        );
        assert_eq!(parse_pac_result("; ; DIRECT"), PacDecision::Direct);
        assert_eq!(host_of(parse_pac_result("HTTP h.corp:3128")), "h.corp");
        assert_eq!(host_of(parse_pac_result("direct")), "");
        let socks = parse_pac_result("SOCKS user@s.corp");
        assert_eq!(host_of(socks), "s.corp");

        let url = parse_url("http://example.com/").unwrap();
        let reg = RegistryProxy {
            server: "manual.corp:3128".into(),
            override_list: "example.com".into(),
            auto_config_url: None,
            pac_script: Some("broken {{{".into()),
        };
        let env_none = |_: &str| None;
        // Broken PAC falls back to manual, which the override bypasses.
        assert!(resolve_system_proxy_ctx(&url, &env_none, Some(&reg), &fixed_ctx()).is_none());
        // Unusable env value falls through to a working PAC.
        let mut reg_pac = reg.clone();
        reg_pac.override_list = String::new();
        reg_pac.pac_script =
            Some("function FindProxyForURL(url, host) { return 'PROXY pac.corp:8080'; }".into());
        let env_map: HashMap<String, String> =
            [("HTTP_PROXY".to_string(), "ftp://bad:21".to_string())].into();
        let env = |name: &str| env_map.get(name).cloned();
        let proxy = resolve_system_proxy_ctx(&url, &env, Some(&reg_pac), &fixed_ctx()).unwrap();
        assert_eq!(proxy.host, "pac.corp");
        // A part without '=' in the per-scheme list is skipped.
        let reg_list = RegistryProxy {
            server: "http=p.corp:8080;garbage;socks=s.corp:1080".into(),
            override_list: String::new(),
            ..Default::default()
        };
        let https = parse_url("https://example.com/").unwrap();
        let proxy =
            resolve_system_proxy_ctx(&https, &env_none, Some(&reg_list), &fixed_ctx()).unwrap();
        assert_eq!(
            (proxy.kind, proxy.host.as_str()),
            (ProxyKind::Socks5, "s.corp")
        );
    }

    #[test]
    fn system_proxy_for_live_pac_env() {
        // Only pac_url is touched: a parallel test may set HTTP_PROXY,
        // which wins over PAC either way, so the result is a proxy
        // in both interleavings.
        let dir = std::env::temp_dir().join(format!("jdm-pac-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("env.pac");
        std::fs::write(
            &file,
            "function FindProxyForURL(url, host) { return 'PROXY pac-cov.example:18080'; }",
        )
        .unwrap();
        let saved: Vec<(&str, Option<String>)> = ["pac_url", "PAC_URL"]
            .iter()
            .map(|name| (*name, std::env::var(name).ok()))
            .collect();
        std::env::set_var("pac_url", format!("file://{}", file.display()));
        let result = system_proxy_for("http://pac-cov.invalid/file.bin");
        for (name, value) in saved {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            result.is_some(),
            "live PAC/env resolution must yield a proxy"
        );
    }
}
