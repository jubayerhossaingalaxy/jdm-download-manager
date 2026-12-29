//! System proxy resolution (Phase 4), clean-room, dependency-free.
//!
//! Resolution order for a target URL:
//! 1. Environment: `HTTP_PROXY`/`HTTPS_PROXY` (per scheme), then
//!    `ALL_PROXY`; names are matched case-insensitively (lowercase
//!    spelling wins when both are set, following the curl convention
//!    for `http_proxy`). `NO_PROXY` bypasses.
//! 2. On Windows only, when the environment yields nothing: the
//!    per-user WinINET settings under
//!    `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet
//!    Settings` (`ProxyEnable`, `ProxyServer`, `ProxyOverride`),
//!    read with minimal advapi32 FFI — no `windows` crate dependency
//!    in the engine. `NO_PROXY` and `ProxyOverride` both bypass.
//!
//! `localhost`, `127.0.0.1` and `::1` always bypass (curl/browser
//! behaviour). PAC files (`AutoConfigURL`) are NOT evaluated — an
//! honest limit; a PAC-only setup resolves to direct.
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
    let registry = windows_registry::read();
    #[cfg(not(windows))]
    let registry: Option<RegistryProxy> = None;
    resolve_system_proxy(url, &env, registry.as_ref())
}

/// Snapshot of the WinINET per-user proxy settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RegistryProxy {
    /// Raw `ProxyServer` value: `host:port` or
    /// `http=host:port;https=host:port;socks=host:port`.
    pub server: String,
    /// Raw `ProxyOverride` bypass list (`;`-separated, may contain
    /// `<local>`).
    pub override_list: String,
}

/// Pure resolution core. `env` looks up a variable by exact name;
/// case-insensitive matching is done here by trying both spellings.
pub(crate) fn resolve_system_proxy(
    url: &ParsedUrl,
    env: &dyn Fn(&str) -> Option<String>,
    registry: Option<&RegistryProxy>,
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
    // 2. Windows registry settings.
    let registry = registry?;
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

    /// Read the WinINET settings; `None` when the proxy is disabled,
    /// unconfigured, or the key cannot be read.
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
        if query_dword(key.0, "ProxyEnable").unwrap_or(0) == 0 {
            return None;
        }
        let server = query_string(key.0, "ProxyServer")?;
        if server.is_empty() {
            return None;
        }
        let override_list = query_string(key.0, "ProxyOverride").unwrap_or_default();
        Some(RegistryProxy {
            server,
            override_list,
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
        };
        let p = resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!((p.host.as_str(), p.port), ("secure.corp", 8443));
        let reg_http_only = RegistryProxy {
            server: "http=proxy.corp:8080".into(),
            override_list: String::new(),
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
        };
        let p = resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 9999));
        let reg = RegistryProxy {
            server: "socks=user@socks.corp:7777".into(),
            override_list: String::new(),
        };
        let p = resolve_system_proxy(&url("https://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!((p.kind, p.port), (ProxyKind::Socks5, 7777));
        assert_eq!(p.username.as_deref(), Some("user"));
        // Per-scheme entry with userinfo; unknown proto ignored.
        let reg = RegistryProxy {
            server: "ftp=ftp.corp:21;http=user:pass@proxy.corp:8080".into(),
            override_list: String::new(),
        };
        let p = resolve_system_proxy(&url("http://example.com/"), &env, Some(&reg)).unwrap();
        assert_eq!(p.username.as_deref(), Some("user"));
        // Unusable env value falls through to registry.
        let env = env_of(&[("HTTP_PROXY", "ftp://nope:21")]);
        let reg = RegistryProxy {
            server: "proxy.corp:8080".into(),
            override_list: String::new(),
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
