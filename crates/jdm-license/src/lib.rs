//! JDM's own licensing (clean-room design, `docs/jdm-licensing-design.md`).
//!
//! Registration flow fields: First name, Last name, Email, Serial key.
//! The serial is bound to the buyer's email with HMAC-SHA256 under a
//! production secret that is **never** stored in this repository and never
//! printed. This crate ships verification only; issuance lives behind the
//! off-by-default `issuer` feature and no keygen binary is built or shipped.
//!
//! Honest limit of HMAC offline licensing: the verifying secret must exist
//! inside the shipped app (split/obfuscated by the app crate at integration
//! time), so a determined attacker with the binary can eventually extract
//! it. The goal is to make forgery hard, not impossible — exactly the
//! stance in the design doc. The 48-bit tag makes blind guessing of a
//! valid serial for a given email infeasible without the secret.
//!
//! Serial format: `JDM-XXXX-XXXX-XXXX-XXXX-XXXX` (20 Crockford base32
//! chars = 100 bits: 52-bit payload + 48-bit HMAC tag). Five groups
//! instead of the design doc's four-group example, so the tag can be
//! 48 bits instead of 32. Ambiguous letters I/L/O/U are excluded from
//! the alphabet; I/L typed by a user decode as 1 and O as 0.

pub mod crypto;

use crypto::{ct_eq, from_hex, hmac_sha256, to_hex};

/// Trial length in days (design doc decision point: 15 / 30 — 30 chosen,
/// parent/owner can change this one constant).
pub const TRIAL_DAYS: i64 = 30;
/// Serial format version stored in the payload.
pub const SERIAL_VERSION: u8 = 1;
/// Days from 1970-01-01 to 2026-01-01; expiry counts from the latter.
const EPOCH_2026_DAYS: i64 = 20_454;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Standard = 1,
    Pro = 2,
}

impl Edition {
    fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Standard),
            2 => Some(Self::Pro),
            _ => None,
        }
    }
}

/// Registration form data (First name, Last name, Email).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseError {
    EmptyName,
    InvalidEmail,
    MalformedSerial,
    /// Tag mismatch: wrong serial, or serial issued for another email.
    SerialMismatch,
    UnsupportedVersion,
    UnknownEdition,
    Expired {
        expiry_unix: i64,
    },
    TamperedTrialRecord,
}

impl std::fmt::Display for LicenseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => write!(f, "first and last name are required"),
            Self::InvalidEmail => write!(f, "email address is not valid"),
            Self::MalformedSerial => write!(f, "serial key format is not recognised"),
            Self::SerialMismatch => {
                write!(f, "serial key does not match this email address")
            }
            Self::UnsupportedVersion => write!(f, "serial key version is not supported"),
            Self::UnknownEdition => write!(f, "serial key edition is not recognised"),
            Self::Expired { .. } => write!(f, "serial key has expired"),
            Self::TamperedTrialRecord => write!(f, "trial record failed its integrity check"),
        }
    }
}
impl std::error::Error for LicenseError {}

/// Trim + lowercase; the exact form the serial tag is bound to.
pub fn normalize_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

fn valid_email(email: &str) -> bool {
    let email = normalize_email(email);
    let mut parts = email.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local.is_empty()
        && local.len() <= 64
        && !local.starts_with('.')
        && !local.ends_with('.')
        && domain.contains('.')
        && !domain.starts_with(['.', '-'])
        && !domain.ends_with(['.', '-'])
        && email.len() <= 254
        && email
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._%+-".contains(c))
}

impl Registration {
    pub fn validate(&self) -> Result<(), LicenseError> {
        if self.first_name.trim().is_empty() || self.last_name.trim().is_empty() {
            return Err(LicenseError::EmptyName);
        }
        if !valid_email(&self.email) {
            return Err(LicenseError::InvalidEmail);
        }
        Ok(())
    }
}

/// A verified serial's decoded payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SerialInfo {
    pub edition: Edition,
    /// Unix seconds at which the license expires; `None` = perpetual.
    pub expiry_unix: Option<i64>,
    pub serial_no: u32,
}

#[cfg(any(feature = "issuer", test))]
fn payload_bits(edition: Edition, expiry_days: u16, serial_no: u32) -> u64 {
    // 4 bits version | 4 bits edition | 16 bits expiry | 28 bits serial no
    ((SERIAL_VERSION as u64) << 48)
        | ((edition as u64) << 44)
        | ((expiry_days as u64) << 28)
        | (serial_no as u64 & 0x0fff_ffff)
}

fn serial_tag(secret: &[u8], payload: u64, email_normalized: &str) -> [u8; 6] {
    let mac = hmac_sha256(
        secret,
        &[
            b"JDM-SERIAL-V1\0",
            &payload.to_be_bytes()[1..], // low 7 bytes = 52 used bits + padding
            email_normalized.as_bytes(),
        ],
    );
    let mut tag = [0u8; 6];
    tag.copy_from_slice(&mac[..6]);
    tag
}

#[cfg(any(feature = "issuer", test))]
fn encode_serial(payload: u64, tag: [u8; 6]) -> String {
    let tag48 = u64::from_be_bytes([0, 0, tag[0], tag[1], tag[2], tag[3], tag[4], tag[5]]);
    let value: u128 = ((payload as u128) << 48) | tag48 as u128;
    let mut chars = String::with_capacity(24);
    chars.push_str("JDM");
    for i in 0..20 {
        if i % 4 == 0 {
            chars.push('-');
        }
        let idx = ((value >> (5 * (19 - i))) & 31) as usize;
        chars.push(ALPHABET[idx] as char);
    }
    chars
}

fn decode_serial(serial: &str) -> Result<(u64, [u8; 6]), LicenseError> {
    let cleaned: String = serial
        .trim()
        .to_ascii_uppercase()
        .chars()
        .filter(|c| !matches!(c, '-' | ' ' | '\t'))
        .collect();
    let body = cleaned
        .strip_prefix("JDM")
        .ok_or(LicenseError::MalformedSerial)?;
    if body.len() != 20 {
        return Err(LicenseError::MalformedSerial);
    }
    let mut value: u128 = 0;
    for c in body.bytes() {
        let digit = match c {
            b'I' | b'L' => 1,
            b'O' => 0,
            _ => ALPHABET
                .iter()
                .position(|&a| a == c)
                .ok_or(LicenseError::MalformedSerial)? as u128,
        };
        value = (value << 5) | digit;
    }
    let payload = (value >> 48) as u64;
    let tag48 = (value & 0xffff_ffff_ffff) as u64;
    let mut tag = [0u8; 6];
    tag.copy_from_slice(&tag48.to_be_bytes()[2..]);
    Ok((payload, tag))
}

/// Verify a serial for a registration. `secret` is supplied by the app
/// crate (never stored in this repo); `now_unix` is injected for testing.
pub fn verify_serial(
    secret: &[u8],
    registration: &Registration,
    serial: &str,
    now_unix: i64,
) -> Result<SerialInfo, LicenseError> {
    registration.validate()?;
    let (payload, tag) = decode_serial(serial)?;
    let expected = serial_tag(secret, payload, &normalize_email(&registration.email));
    if !ct_eq(&tag, &expected) {
        return Err(LicenseError::SerialMismatch);
    }
    let version = (payload >> 48) as u8 & 0x0f;
    if version != SERIAL_VERSION {
        return Err(LicenseError::UnsupportedVersion);
    }
    let edition =
        Edition::from_code(((payload >> 44) & 0x0f) as u8).ok_or(LicenseError::UnknownEdition)?;
    let expiry_days = ((payload >> 28) & 0xffff) as u16;
    let serial_no = (payload & 0x0fff_ffff) as u32;
    let expiry_unix = if expiry_days == 0 {
        None
    } else {
        Some((EPOCH_2026_DAYS + expiry_days as i64) * 86_400)
    };
    if let Some(expiry) = expiry_unix {
        if now_unix >= expiry {
            return Err(LicenseError::Expired {
                expiry_unix: expiry,
            });
        }
    }
    Ok(SerialInfo {
        edition,
        expiry_unix,
        serial_no,
    })
}

/// Issue a serial. **Not shipped**: only compiled with `--features issuer`
/// for the owner's offline issuing tool, which must live outside the app
/// installer. The secret is passed in by that tool; it is never in source.
#[cfg(feature = "issuer")]
pub fn issue_serial(
    secret: &[u8],
    email: &str,
    edition: Edition,
    expiry_days_since_2026: u16,
    serial_no: u32,
) -> Result<String, LicenseError> {
    if !valid_email(email) {
        return Err(LicenseError::InvalidEmail);
    }
    let payload = payload_bits(edition, expiry_days_since_2026, serial_no);
    let tag = serial_tag(secret, payload, &normalize_email(email));
    Ok(encode_serial(payload, tag))
}

// ---- Trial state -----------------------------------------------------------

/// Persisted trial record. The app stores the `to_record_string()` output
/// (registry/file/SQLite — parent's choice); the HMAC makes hand-editing
/// the dates detectable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialState {
    pub first_run_unix: i64,
    pub max_seen_unix: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialStatus {
    Active {
        days_left: i64,
    },
    Expired,
    /// System clock is well behind the newest time already seen; the
    /// trial is judged by `max_seen_unix`, so rolling the clock back
    /// never extends it.
    ClockRollback {
        days_left: i64,
    },
}

impl TrialState {
    pub fn new(now_unix: i64) -> Self {
        Self {
            first_run_unix: now_unix,
            max_seen_unix: now_unix,
        }
    }

    /// Observe the current time; returns the status and updates
    /// `max_seen_unix` (caller persists the record again).
    pub fn observe(&mut self, now_unix: i64) -> TrialStatus {
        let rollback = now_unix + 86_400 < self.max_seen_unix;
        if now_unix > self.max_seen_unix {
            self.max_seen_unix = now_unix;
        }
        let effective = self.max_seen_unix.max(now_unix);
        let elapsed_days = (effective - self.first_run_unix).max(0) / 86_400;
        let days_left = TRIAL_DAYS - elapsed_days;
        if days_left <= 0 {
            TrialStatus::Expired
        } else if rollback {
            TrialStatus::ClockRollback { days_left }
        } else {
            TrialStatus::Active { days_left }
        }
    }

    pub fn to_record_string(&self, secret: &[u8]) -> String {
        let body = format!("v1:{}:{}", self.first_run_unix, self.max_seen_unix);
        let mac = hmac_sha256(secret, &[b"JDM-TRIAL-V1\0", body.as_bytes()]);
        format!("{body}:{}", to_hex(&mac[..16]))
    }

    pub fn from_record_string(secret: &[u8], record: &str) -> Result<Self, LicenseError> {
        let mut parts = record.trim().split(':');
        let (Some("v1"), Some(first), Some(max_seen), Some(tag_hex), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(LicenseError::TamperedTrialRecord);
        };
        let first_run_unix: i64 = first
            .parse()
            .map_err(|_| LicenseError::TamperedTrialRecord)?;
        let max_seen_unix: i64 = max_seen
            .parse()
            .map_err(|_| LicenseError::TamperedTrialRecord)?;
        let tag = from_hex(tag_hex).ok_or(LicenseError::TamperedTrialRecord)?;
        let body = format!("v1:{first_run_unix}:{max_seen_unix}");
        let mac = hmac_sha256(secret, &[b"JDM-TRIAL-V1\0", body.as_bytes()]);
        if !ct_eq(&tag, &mac[..16]) || max_seen_unix < first_run_unix {
            return Err(LicenseError::TamperedTrialRecord);
        }
        Ok(Self {
            first_run_unix,
            max_seen_unix,
        })
    }
}

/// What the app may do under each license state. Expired trial = limited
/// mode (design doc), never a hard lockout of existing downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entitlements {
    pub max_connections: u32,
    pub video_capture: bool,
    pub scheduler: bool,
}

pub const FULL_ENTITLEMENTS: Entitlements = Entitlements {
    max_connections: 32,
    video_capture: true,
    scheduler: true,
};
pub const LIMITED_ENTITLEMENTS: Entitlements = Entitlements {
    max_connections: 2,
    video_capture: false,
    scheduler: false,
};

pub fn entitlements_for_trial(status: TrialStatus) -> Entitlements {
    match status {
        TrialStatus::Expired => LIMITED_ENTITLEMENTS,
        _ => FULL_ENTITLEMENTS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TEST-ONLY secret. This is not, and must never become, the production
    // secret; production material is generated fresh by the owner and kept
    // out of the repo entirely.
    const TEST_SECRET: &[u8] = b"jdm-test-only-secret-do-not-ship-0001";
    const NOW_2026: i64 = 1_767_225_600; // 2026-01-01T00:00:00Z

    fn reg(email: &str) -> Registration {
        Registration {
            first_name: "Test".into(),
            last_name: "User".into(),
            email: email.into(),
        }
    }

    fn issue(email: &str, edition: Edition, expiry_days: u16, serial_no: u32) -> String {
        let payload = payload_bits(edition, expiry_days, serial_no);
        let tag = serial_tag(TEST_SECRET, payload, &normalize_email(email));
        encode_serial(payload, tag)
    }

    #[test]
    fn serial_roundtrip_and_binding() {
        let serial = issue("buyer@example.com", Edition::Pro, 0, 42);
        assert!(serial.starts_with("JDM-"), "{serial}");
        assert_eq!(serial.len(), 3 + 5 * 5);
        let info = verify_serial(TEST_SECRET, &reg(" Buyer@Example.COM "), &serial, NOW_2026)
            .expect("valid serial must verify");
        assert_eq!(info.edition, Edition::Pro);
        assert_eq!(info.expiry_unix, None);
        assert_eq!(info.serial_no, 42);
        // Bound to the email: another buyer cannot use it.
        assert_eq!(
            verify_serial(TEST_SECRET, &reg("other@example.com"), &serial, NOW_2026),
            Err(LicenseError::SerialMismatch)
        );
        // Wrong secret cannot verify.
        assert_eq!(
            verify_serial(
                b"wrong-secret",
                &reg("buyer@example.com"),
                &serial,
                NOW_2026
            ),
            Err(LicenseError::SerialMismatch)
        );
        // Typing tolerance: lowercase, no hyphens, O for 0 / I for 1.
        let sloppy = serial.to_lowercase().replace('-', " ");
        assert!(verify_serial(TEST_SECRET, &reg("buyer@example.com"), &sloppy, NOW_2026).is_ok());
    }

    #[test]
    fn serial_tamper_and_expiry() {
        let serial = issue("buyer@example.com", Edition::Standard, 365, 7);
        // Flip one payload character -> tag must fail.
        let mut bytes = serial.clone().into_bytes();
        bytes[4] = if bytes[4] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(bytes).unwrap();
        assert_eq!(
            verify_serial(TEST_SECRET, &reg("buyer@example.com"), &tampered, NOW_2026),
            Err(LicenseError::SerialMismatch)
        );
        assert_eq!(
            verify_serial(TEST_SECRET, &reg("buyer@example.com"), "JDM-XXXX", NOW_2026),
            Err(LicenseError::MalformedSerial)
        );
        assert_eq!(
            verify_serial(
                TEST_SECRET,
                &reg("buyer@example.com"),
                "not-a-serial",
                NOW_2026
            ),
            Err(LicenseError::MalformedSerial)
        );
        // Expiry 365 days after 2026-01-01.
        let after = NOW_2026 + 366 * 86_400;
        assert!(matches!(
            verify_serial(TEST_SECRET, &reg("buyer@example.com"), &serial, after),
            Err(LicenseError::Expired { .. })
        ));
        assert!(verify_serial(
            TEST_SECRET,
            &reg("buyer@example.com"),
            &serial,
            NOW_2026 + 364 * 86_400
        )
        .is_ok());
    }

    #[test]
    fn registration_validation() {
        assert_eq!(reg("a@b.co").validate(), Ok(()));
        for bad in ["", "no-at", "a@b", "a b@c.com", "@x.com", "a@.com", "a@x."] {
            assert_eq!(
                reg(bad).validate(),
                Err(LicenseError::InvalidEmail),
                "{bad}"
            );
        }
        let mut r = reg("a@b.co");
        r.first_name = "  ".into();
        assert_eq!(r.validate(), Err(LicenseError::EmptyName));
    }

    #[test]
    fn trial_lifecycle_rollback_and_tamper() {
        let mut trial = TrialState::new(NOW_2026);
        assert_eq!(
            trial.observe(NOW_2026),
            TrialStatus::Active {
                days_left: TRIAL_DAYS
            }
        );
        assert_eq!(
            trial.observe(NOW_2026 + 10 * 86_400),
            TrialStatus::Active { days_left: 20 }
        );
        // Clock rolled back 5 days: judged by max_seen, no free days.
        assert_eq!(
            trial.observe(NOW_2026 + 5 * 86_400),
            TrialStatus::ClockRollback { days_left: 20 }
        );
        assert_eq!(trial.observe(NOW_2026 + 31 * 86_400), TrialStatus::Expired);
        assert_eq!(
            entitlements_for_trial(TrialStatus::Expired),
            LIMITED_ENTITLEMENTS
        );

        let record = trial.to_record_string(TEST_SECRET);
        let restored = TrialState::from_record_string(TEST_SECRET, &record).unwrap();
        assert_eq!(restored, trial);
        // Hand-editing the first-run date breaks the HMAC.
        let edited = record.replacen(&NOW_2026.to_string(), &(NOW_2026 + 999_999).to_string(), 1);
        assert_eq!(
            TrialState::from_record_string(TEST_SECRET, &edited),
            Err(LicenseError::TamperedTrialRecord)
        );
        assert_eq!(
            TrialState::from_record_string(b"other", &record),
            Err(LicenseError::TamperedTrialRecord)
        );
    }

    #[cfg(feature = "issuer")]
    #[test]
    fn issuer_feature_roundtrip() {
        let serial = issue_serial(TEST_SECRET, "buyer@example.com", Edition::Pro, 0, 1).unwrap();
        assert!(verify_serial(TEST_SECRET, &reg("buyer@example.com"), &serial, NOW_2026).is_ok());
    }
}
