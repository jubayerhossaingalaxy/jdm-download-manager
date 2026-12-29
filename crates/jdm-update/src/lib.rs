//! JDM auto-update decision logic.
//!
//! This crate deliberately does no network or process work: the engine/app
//! fetches the manifest and installer bytes, this crate decides whether an
//! update exists, whether it is mandatory, and whether the downloaded
//! installer matches the manifest hash before anything is executed.
//! That split keeps every rule unit-testable offline.
//!
//! Manifest (JSON, served over HTTPS by the release server):
//! ```json
//! {
//!   "version": "0.2.0",
//!   "channel": "stable",
//!   "url": "https://example.com/JDM-Setup.exe",
//!   "sha256": "<64 hex chars>",
//!   "size": 1234567,
//!   "notes": "What changed",
//!   "mandatory": false,
//!   "minSupported": "0.1.0",
//!   "publishedUnix": 1767225600
//! }
//! ```

use std::cmp::Ordering;
use std::fmt;

/// Semantic version `major.minor.patch` with optional `-prerelease`.
/// A prerelease sorts before the same release (0.2.0-beta.1 < 0.2.0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub prerelease: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    BadVersion(String),
    BadManifest(&'static str),
    /// Manifest URL is not https — refuse to even offer the update.
    InsecureUrl,
    HashMismatch,
    SizeMismatch {
        expected: u64,
        actual: u64,
    },
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadVersion(v) => write!(f, "unrecognised version {v:?}"),
            Self::BadManifest(field) => write!(f, "update manifest field {field} is invalid"),
            Self::InsecureUrl => write!(f, "update URL must be https"),
            Self::HashMismatch => write!(f, "installer SHA-256 does not match the manifest"),
            Self::SizeMismatch { expected, actual } => {
                write!(f, "installer size {actual} != manifest size {expected}")
            }
        }
    }
}
impl std::error::Error for UpdateError {}

impl Version {
    pub fn parse(text: &str) -> Result<Self, UpdateError> {
        let text = text.trim().trim_start_matches('v');
        let (core, prerelease) = match text.split_once('-') {
            Some((core, pre)) => {
                if pre.is_empty()
                    || !pre
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
                {
                    return Err(UpdateError::BadVersion(text.to_string()));
                }
                (core, Some(pre.to_string()))
            }
            None => (text, None),
        };
        let mut parts = core.split('.');
        let mut nums = [0u32; 3];
        for slot in &mut nums {
            let part = parts
                .next()
                .ok_or_else(|| UpdateError::BadVersion(text.to_string()))?;
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(UpdateError::BadVersion(text.to_string()));
            }
            *slot = part
                .parse()
                .map_err(|_| UpdateError::BadVersion(text.to_string()))?;
        }
        if parts.next().is_some() {
            return Err(UpdateError::BadVersion(text.to_string()));
        }
        Ok(Self {
            major: nums[0],
            minor: nums[1],
            patch: nums[2],
            prerelease,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        self.prerelease.is_some()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.prerelease {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}
impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(xn), Ok(yn)) => xn.cmp(&yn),
                    (Ok(_), Err(_)) => Ordering::Less, // numeric < alphanumeric (semver)
                    (Err(_), Ok(_)) => Ordering::Greater,
                    _ => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
}

impl Channel {
    fn parse(text: &str) -> Result<Self, UpdateError> {
        match text {
            "stable" => Ok(Self::Stable),
            "beta" => Ok(Self::Beta),
            _ => Err(UpdateError::BadManifest("channel")),
        }
    }
    /// Stable users never see beta builds; beta users see both.
    fn accepts(self, manifest_channel: Channel) -> bool {
        matches!(
            (self, manifest_channel),
            (Self::Stable, Channel::Stable) | (Self::Beta, _)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: Version,
    pub channel: Channel,
    pub url: String,
    pub sha256_hex: String,
    pub size: u64,
    pub notes: String,
    pub mandatory: bool,
    pub min_supported: Option<Version>,
    pub published_unix: Option<i64>,
}

// Flat-object JSON extraction: the manifest schema is fixed and flat, so
// this strict little parser is enough and rejects anything unexpected
// in the fields it reads. (Full JSON lives in jdm-msghost.)
fn field_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let after_key = &json[json.find(&needle)? + needle.len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
    let body = after_colon.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = body.chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

fn field_raw<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let after_key = &json[json.find(&needle)? + needle.len()..];
    let after_colon = after_key.trim_start().strip_prefix(':')?.trim_start();
    let end = after_colon
        .find([',', '}', '\n'])
        .unwrap_or(after_colon.len());
    Some(after_colon[..end].trim())
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, UpdateError> {
        if json.len() > 64 * 1024 {
            return Err(UpdateError::BadManifest("size"));
        }
        let version = Version::parse(
            &field_str(json, "version").ok_or(UpdateError::BadManifest("version"))?,
        )?;
        let channel = Channel::parse(
            &field_str(json, "channel").ok_or(UpdateError::BadManifest("channel"))?,
        )?;
        let url = field_str(json, "url").ok_or(UpdateError::BadManifest("url"))?;
        if !url.to_ascii_lowercase().starts_with("https://") || url.len() > 8192 {
            return Err(UpdateError::InsecureUrl);
        }
        let sha256_hex = field_str(json, "sha256")
            .ok_or(UpdateError::BadManifest("sha256"))?
            .to_ascii_lowercase();
        if sha256_hex.len() != 64 || jdm_license::crypto::from_hex(&sha256_hex).is_none() {
            return Err(UpdateError::BadManifest("sha256"));
        }
        let size: u64 = field_raw(json, "size")
            .and_then(|raw| raw.parse().ok())
            .filter(|n| *n > 0)
            .ok_or(UpdateError::BadManifest("size"))?;
        let notes = field_str(json, "notes").unwrap_or_default();
        if notes.len() > 8192 {
            return Err(UpdateError::BadManifest("notes"));
        }
        let mandatory = field_raw(json, "mandatory") == Some("true");
        let min_supported = match field_str(json, "minSupported") {
            Some(text) => Some(Version::parse(&text)?),
            None => None,
        };
        let published_unix = field_raw(json, "publishedUnix").and_then(|raw| raw.parse().ok());
        Ok(Self {
            version,
            channel,
            url,
            sha256_hex,
            size,
            notes,
            mandatory,
            min_supported,
            published_unix,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateDecision {
    UpToDate,
    /// A newer build exists on a channel this user does not follow.
    WrongChannel,
    Available {
        version: Version,
        mandatory: bool,
        /// Current build is below the manifest's minimum supported
        /// version: the app should insist, not just offer.
        below_min_supported: bool,
    },
}

/// Decide from the running version + user channel + fetched manifest.
/// Downgrades are never offered, even if the server sends an old build.
pub fn check(current: &Version, user_channel: Channel, manifest: &Manifest) -> UpdateDecision {
    if manifest.version <= *current {
        return UpdateDecision::UpToDate;
    }
    if !user_channel.accepts(manifest.channel) {
        return UpdateDecision::WrongChannel;
    }
    let below_min_supported = manifest
        .min_supported
        .as_ref()
        .is_some_and(|min| current < min);
    UpdateDecision::Available {
        version: manifest.version.clone(),
        mandatory: manifest.mandatory || below_min_supported,
        below_min_supported,
    }
}

/// Verify downloaded installer bytes against the manifest before the app
/// executes anything. Size first (cheap), then SHA-256 (constant-time
/// compare of the decoded digests).
pub fn verify_installer(manifest: &Manifest, bytes: &[u8]) -> Result<(), UpdateError> {
    if bytes.len() as u64 != manifest.size {
        return Err(UpdateError::SizeMismatch {
            expected: manifest.size,
            actual: bytes.len() as u64,
        });
    }
    let digest = jdm_license::crypto::sha256(bytes);
    let expected = jdm_license::crypto::from_hex(&manifest.sha256_hex)
        .ok_or(UpdateError::BadManifest("sha256"))?;
    if !jdm_license::crypto::ct_eq(&digest, &expected) {
        return Err(UpdateError::HashMismatch);
    }
    Ok(())
}

/// How the app should run the verified installer (Inno Setup silent
/// upgrade). Returned as data; executing it is the app's job, after
/// `verify_installer` has passed and the user has agreed (or the update
/// is mandatory). The installer filename stays the same across versions,
/// so the UI must always state the version being installed.
pub fn installer_args() -> &'static [&'static str] {
    &[
        "/VERYSILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/CLOSEAPPLICATIONS",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn manifest(version: &str, channel: &str, extra: &str) -> Manifest {
        let json = format!(
            r#"{{"version":"{version}","channel":"{channel}","url":"https://example.com/JDM-Setup.exe","sha256":"{}","size":3,"notes":"hi"{extra}}}"#,
            "a".repeat(64)
        );
        Manifest::parse(&json).unwrap()
    }

    #[test]
    fn version_ordering() {
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.2.0-beta.1") < v("0.2.0"));
        assert!(v("0.2.0-beta.2") > v("0.2.0-beta.1"));
        assert!(v("0.2.0-beta.10") > v("0.2.0-beta.2"));
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert_eq!(v("1.2.3-beta.1").to_string(), "1.2.3-beta.1");
        for bad in ["", "1.2", "1.2.3.4", "a.b.c", "1..3", "1.2.3-"] {
            assert!(Version::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn check_decisions() {
        let current = v("0.1.0");
        assert_eq!(
            check(&current, Channel::Stable, &manifest("0.1.0", "stable", "")),
            UpdateDecision::UpToDate
        );
        // Downgrade never offered.
        assert_eq!(
            check(&current, Channel::Stable, &manifest("0.0.9", "stable", "")),
            UpdateDecision::UpToDate
        );
        // Beta hidden from stable users, visible to beta users.
        assert_eq!(
            check(
                &current,
                Channel::Stable,
                &manifest("0.2.0-beta.1", "beta", "")
            ),
            UpdateDecision::WrongChannel
        );
        assert!(matches!(
            check(
                &current,
                Channel::Beta,
                &manifest("0.2.0-beta.1", "beta", "")
            ),
            UpdateDecision::Available {
                mandatory: false,
                ..
            }
        ));
        // Below minSupported -> mandatory.
        assert!(matches!(
            check(
                &current,
                Channel::Stable,
                &manifest("0.3.0", "stable", r#","minSupported":"0.2.0""#)
            ),
            UpdateDecision::Available {
                mandatory: true,
                below_min_supported: true,
                ..
            }
        ));
    }

    #[test]
    fn manifest_validation_and_installer_verify() {
        // http URL refused.
        let bad = r#"{"version":"0.2.0","channel":"stable","url":"http://example.com/x.exe","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","size":3}"#;
        assert_eq!(Manifest::parse(bad), Err(UpdateError::InsecureUrl));
        // Short hash refused.
        let bad2 = r#"{"version":"0.2.0","channel":"stable","url":"https://example.com/x.exe","sha256":"abcd","size":3}"#;
        assert!(matches!(
            Manifest::parse(bad2),
            Err(UpdateError::BadManifest("sha256"))
        ));

        let bytes = b"abc";
        let digest = jdm_license::crypto::to_hex(&jdm_license::crypto::sha256(bytes));
        let json = format!(
            r#"{{"version":"0.2.0","channel":"stable","url":"https://example.com/JDM-Setup.exe","sha256":"{digest}","size":3}}"#
        );
        let m = Manifest::parse(&json).unwrap();
        assert_eq!(verify_installer(&m, bytes), Ok(()));
        assert_eq!(verify_installer(&m, b"abd"), Err(UpdateError::HashMismatch));
        assert!(matches!(
            verify_installer(&m, b"abcd"),
            Err(UpdateError::SizeMismatch { .. })
        ));
    }
}
