//! Adapter between UI settings and the engine's `DownloadOptions`.
//!
//! The UI builds this adapter struct from settings on every download
//! start and converts it into `jdm_engine::DownloadOptions` in
//! `win.rs` (connections, speed_limit_bps, HTTP proxy + proxy auth,
//! site username/password — those engine fields landed during this
//! unit and are wired directly). `unenforced_warnings()` names the
//! settings still collected-but-not-enforced (system-proxy
//! resolution, custom User-Agent, manual proxy with no host), so
//! nothing is claimed as working before it is.

use crate::settings::UiSettings;

/// Login credentials. Debug is redacted by hand: a password must
/// never reach a log line or a panic message.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl Credentials {
    /// RFC 7617 `Authorization: Basic …` value (own base64, no dep).
    pub fn basic_auth_value(&self) -> String {
        format!(
            "Basic {}",
            base64_encode(format!("{}:{}", self.username, self.password).as_bytes())
        )
    }
}

/// Standard base64 (RFC 4648, with padding).
pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyConfig {
    None,
    /// Windows system proxy: the UI cannot resolve it without the
    /// engine/netmon unit reading WinINET settings.
    System,
    Manual {
        host: String,
        port: u16,
        auth: Option<Credentials>,
    },
}

/// Everything the UI wants the engine to honour for one download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineAdapterOptions {
    pub connections: u32,
    /// Bytes/sec cap; None = unlimited.
    pub speed_limit_bps: Option<u64>,
    pub proxy: ProxyConfig,
    pub user_agent: Option<String>,
    pub retry_count: u32,
    pub timeout_secs: u32,
    /// Site login for this download's host (session-collected).
    pub auth: Option<Credentials>,
}

impl EngineAdapterOptions {
    /// Build from Options settings. `item_connections` is the
    /// per-download value stored with the item (wins over the global
    /// default, matching how Add Download seeds it).
    pub fn from_settings(
        settings: &UiSettings,
        item_connections: u32,
        auth: Option<Credentials>,
        proxy_auth: Option<Credentials>,
    ) -> Self {
        let s = settings.clone().sanitized();
        let proxy = match s.proxy_mode {
            1 => ProxyConfig::System,
            2 if !s.proxy_host.trim().is_empty() => ProxyConfig::Manual {
                host: s.proxy_host.trim().to_string(),
                port: s.proxy_port as u16,
                auth: proxy_auth,
            },
            // Manual mode with no host cannot route anywhere; treat
            // as no proxy and say so in warnings().
            _ => ProxyConfig::None,
        };
        Self {
            connections: item_connections.clamp(1, jdm_core::MAX_CONNECTIONS),
            speed_limit_bps: if s.speed_limit_kbps == 0 {
                None
            } else {
                Some(u64::from(s.speed_limit_kbps) * 1024)
            },
            proxy,
            user_agent: {
                let ua = s.user_agent.trim();
                if ua.is_empty() {
                    None
                } else {
                    Some(ua.to_string())
                }
            },
            retry_count: s.retry_count,
            timeout_secs: s.timeout_secs,
            auth,
        }
    }

    /// Settings the user set that cannot be enforced yet. Speed
    /// limit, manual proxy and site/proxy auth ARE passed into the
    /// engine; system-proxy resolution and custom User-Agent have
    /// no engine field yet. Empty when everything configured is
    /// actually passed through.
    pub fn unenforced_warnings(&self, settings: &UiSettings) -> Vec<&'static str> {
        let mut warnings = Vec::new();
        match &self.proxy {
            ProxyConfig::System => {
                warnings.push("system proxy is saved but not resolved yet; downloading direct")
            }
            ProxyConfig::None if settings.proxy_mode == 2 => {
                warnings.push("manual proxy selected but no host entered; downloading direct")
            }
            _ => {}
        }
        if self.user_agent.is_some() {
            warnings.push("custom User-Agent is saved but the engine has no field for it yet");
        }
        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_basic_auth() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        // RFC 7617 example.
        let cred = Credentials {
            username: "Aladdin".into(),
            password: "open sesame".into(),
        };
        assert_eq!(
            cred.basic_auth_value(),
            "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
        );
        assert!(!format!("{cred:?}").contains("open sesame"));
    }

    #[test]
    fn adapter_from_settings() {
        let s = UiSettings {
            speed_limit_kbps: 100,
            proxy_mode: 2,
            proxy_host: " 127.0.0.1 ".into(),
            proxy_port: 3128,
            user_agent: " MyUA/1.0 ".into(),
            ..Default::default()
        };
        let proxy_auth = Credentials {
            username: "p".into(),
            password: "x".into(),
        };
        let opts = EngineAdapterOptions::from_settings(&s, 99, None, Some(proxy_auth));
        assert_eq!(opts.connections, jdm_core::MAX_CONNECTIONS);
        assert_eq!(opts.speed_limit_bps, Some(100 * 1024));
        assert_eq!(opts.user_agent.as_deref(), Some("MyUA/1.0"));
        match &opts.proxy {
            ProxyConfig::Manual { host, port, auth } => {
                assert_eq!(host, "127.0.0.1");
                assert_eq!(*port, 3128);
                assert!(auth.is_some());
            }
            other => panic!("expected manual proxy, got {other:?}"),
        }
        // Speed + manual proxy are enforced by the engine now;
        // only the custom User-Agent is not.
        assert_eq!(opts.unenforced_warnings(&s).len(), 1);

        let plain = UiSettings::default();
        let opts = EngineAdapterOptions::from_settings(&plain, 8, None, None);
        assert_eq!(opts.speed_limit_bps, None);
        assert_eq!(opts.proxy, ProxyConfig::None);
        assert!(opts.unenforced_warnings(&plain).is_empty());

        let no_host = UiSettings {
            proxy_mode: 2,
            ..Default::default()
        };
        let opts = EngineAdapterOptions::from_settings(&no_host, 8, None, None);
        assert_eq!(opts.proxy, ProxyConfig::None);
        assert_eq!(opts.unenforced_warnings(&no_host).len(), 1);
    }
}
