//! HLS (RFC 8216 m3u8) and DASH (ISO 23009 MPD) support, clean-room.
//!
//! Parsers are own, dependency-free, and deliberately scoped:
//! - HLS: master playlists (variants + audio renditions noted), media
//!   playlists (segments, EXT-X-MAP init, EXT-X-BYTERANGE, EXT-X-KEY).
//!   `METHOD=AES-128` segments are decrypted (own AES-128-CBC +
//!   PKCS#7 unpad; explicit IV or media-sequence-derived IV; key
//!   rotation and `METHOD=NONE` mid-playlist handled per segment).
//!   `SAMPLE-AES` and other methods are an honest error at download
//!   time, never written out as garbage. The EXT-X-MAP init segment
//!   is fetched as-is (not decrypted), matching common packager
//!   practice for AES-128.
//! - DASH: SegmentTemplate (with SegmentTimeline or duration math),
//!   SegmentList, SegmentBase (Initialization range + indexRange
//!   sidx parsing, media ranges fetched via Range requests), BaseURL,
//!   `$Number$`/`$Time$`/`$RepresentationID$`/`$Bandwidth$`
//!   substitution. Live/dynamic MPDs without a known duration are an
//!   honest error.
//!
//! Downloads fetch init segment (when present) then media segments
//! sequentially into one file — the right shape for fMP4/TS VOD.
//! Separate audio+video rendition merging (muxing) is out of scope:
//! the chosen variant is downloaded as-is, and a master playlist's
//! separate audio rendition is noted in the parse result, not merged.
//! Live HLS playlists are downloaded as currently listed (no polling).

use crate::{
    parse_url, request_follow, resolve_url, Ctx, DownloadOptions, DownloadOutcome, EngineError,
    ProgressInfo, Result, SpeedMeter,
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
    /// Encryption key in force for this segment (EXT-X-KEY state at
    /// the segment's position; `None` = plain, incl. after
    /// `METHOD=NONE`).
    pub key: Option<HlsKey>,
    /// Media sequence number of this segment (playlist
    /// EXT-X-MEDIA-SEQUENCE + index) — the AES-128 IV source when
    /// EXT-X-KEY carries no explicit IV.
    pub sequence: u64,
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
    /// First non-NONE EXT-X-KEY declared, if any. Per-segment keys
    /// (rotation-aware) live on [`HlsSegment::key`].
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
    let mut current_key: Option<HlsKey> = None;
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
            if method == "NONE" {
                current_key = None;
            } else {
                // SEC-13: never fetch a key over plain http when the
                // playlist came from https — the key would leak to
                // whatever network sits in between.
                // SEC-13: never fetch a key over plain http when the
                // playlist came from https — the key would leak to
                // whatever network sits in between. Refuse the playlist
                // (before any file is created) instead of silently
                // downloading it without encryption. A missing URI
                // keeps the old path: the key stays unusable and the
                // download fails later, as before.
                let key = match attr(&attrs, "URI") {
                    None => Some(HlsKey {
                        method,
                        uri: None,
                        iv: attr(&attrs, "IV").map(|s| s.to_string()),
                    }),
                    Some(u) => {
                        let uri = resolve_url(&base, u);
                        if base.scheme == "https" && uri.starts_with("http://") {
                            return Err(EngineError::Protocol(
                                "HLS AES-128 key URI downgrades https to http".into(),
                            ));
                        }
                        Some(HlsKey {
                            method,
                            uri: Some(uri),
                            iv: attr(&attrs, "IV").map(|s| s.to_string()),
                        })
                    }
                };
                if let Some(key) = key {
                    if pl.key.is_none() {
                        pl.key = Some(key.clone());
                    }
                    current_key = Some(key);
                }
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
                let sequence = pl.media_sequence + pl.segments.len() as u64;
                pl.segments.push(HlsSegment {
                    uri,
                    duration: pending_duration,
                    byte_range: pending_range.take(),
                    key: current_key.clone(),
                    sequence,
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

// ------------------------------------------------------------- AES-128
//
// Own AES-128 implementation (FIPS-197) for HLS EXT-X-KEY
// METHOD=AES-128: CBC decryption with PKCS#7 unpadding (RFC 8216
// §5.2). No new dependency — the S-box is generated algebraically
// (GF(2^8) inverse + affine transform) instead of embedding tables.
// Encryption exists only under cfg(test), to build encrypted
// fixtures; the shipped path decrypts only. Verified against the
// FIPS-197 and NIST SP 800-38A known-answer vectors in tests.

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if b & 1 != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    p
}

fn gf_pow(mut base: u8, mut exp: u16) -> u8 {
    let mut result = 1u8;
    while exp > 0 {
        if exp & 1 != 0 {
            result = gf_mul(result, base);
        }
        base = gf_mul(base, base);
        exp >>= 1;
    }
    result
}

/// (S-box, inverse S-box), generated once.
fn sboxes() -> &'static ([u8; 256], [u8; 256]) {
    static BOXES: std::sync::OnceLock<([u8; 256], [u8; 256])> = std::sync::OnceLock::new();
    BOXES.get_or_init(|| {
        let mut sbox = [0u8; 256];
        let mut inv_sbox = [0u8; 256];
        for x in 0..=255u8 {
            let inv = if x == 0 { 0 } else { gf_pow(x, 254) };
            let s = inv
                ^ inv.rotate_left(1)
                ^ inv.rotate_left(2)
                ^ inv.rotate_left(3)
                ^ inv.rotate_left(4)
                ^ 0x63;
            sbox[x as usize] = s;
            inv_sbox[s as usize] = x;
        }
        (sbox, inv_sbox)
    })
}

struct Aes128 {
    /// Expanded key, 11 round keys in state layout (column-major:
    /// byte `c*4+r` is row r, column c — same as the block layout).
    round_keys: [u8; 176],
}

impl Aes128 {
    fn new(key: &[u8; 16]) -> Aes128 {
        let (sbox, _) = sboxes();
        let mut w = [0u8; 176];
        w[..16].copy_from_slice(key);
        let mut rcon = 1u8;
        for i in 4..44 {
            let mut temp = [
                w[(i - 1) * 4],
                w[(i - 1) * 4 + 1],
                w[(i - 1) * 4 + 2],
                w[(i - 1) * 4 + 3],
            ];
            if i % 4 == 0 {
                temp = [
                    sbox[temp[1] as usize] ^ rcon,
                    sbox[temp[2] as usize],
                    sbox[temp[3] as usize],
                    sbox[temp[0] as usize],
                ];
                rcon = gf_mul(rcon, 2);
            }
            for j in 0..4 {
                w[i * 4 + j] = w[(i - 4) * 4 + j] ^ temp[j];
            }
        }
        Aes128 { round_keys: w }
    }

    fn add_round_key(&self, state: &mut [u8; 16], round: usize) {
        for i in 0..16 {
            state[i] ^= self.round_keys[round * 16 + i];
        }
    }

    fn decrypt_block(&self, block: &mut [u8; 16]) {
        let (_, inv_sbox) = sboxes();
        self.add_round_key(block, 10);
        for round in (1..10).rev() {
            inv_shift_rows(block);
            for b in block.iter_mut() {
                *b = inv_sbox[*b as usize];
            }
            self.add_round_key(block, round);
            inv_mix_columns(block);
        }
        inv_shift_rows(block);
        for b in block.iter_mut() {
            *b = inv_sbox[*b as usize];
        }
        self.add_round_key(block, 0);
    }

    #[cfg(test)]
    fn encrypt_block(&self, block: &mut [u8; 16]) {
        let (sbox, _) = sboxes();
        self.add_round_key(block, 0);
        for round in 1..10 {
            for b in block.iter_mut() {
                *b = sbox[*b as usize];
            }
            shift_rows(block);
            mix_columns(block);
            self.add_round_key(block, round);
        }
        for b in block.iter_mut() {
            *b = sbox[*b as usize];
        }
        shift_rows(block);
        self.add_round_key(block, 10);
    }
}

#[cfg(test)]
fn shift_rows(state: &mut [u8; 16]) {
    let old = *state;
    for r in 0..4 {
        for c in 0..4 {
            state[c * 4 + r] = old[((c + r) % 4) * 4 + r];
        }
    }
}

fn inv_shift_rows(state: &mut [u8; 16]) {
    let old = *state;
    for r in 0..4 {
        for c in 0..4 {
            state[c * 4 + r] = old[((c + 4 - r) % 4) * 4 + r];
        }
    }
}

#[cfg(test)]
fn mix_columns(state: &mut [u8; 16]) {
    for c in 0..4 {
        let a = [
            state[c * 4],
            state[c * 4 + 1],
            state[c * 4 + 2],
            state[c * 4 + 3],
        ];
        state[c * 4] = gf_mul(a[0], 2) ^ gf_mul(a[1], 3) ^ a[2] ^ a[3];
        state[c * 4 + 1] = a[0] ^ gf_mul(a[1], 2) ^ gf_mul(a[2], 3) ^ a[3];
        state[c * 4 + 2] = a[0] ^ a[1] ^ gf_mul(a[2], 2) ^ gf_mul(a[3], 3);
        state[c * 4 + 3] = gf_mul(a[0], 3) ^ a[1] ^ a[2] ^ gf_mul(a[3], 2);
    }
}

fn inv_mix_columns(state: &mut [u8; 16]) {
    for c in 0..4 {
        let a = [
            state[c * 4],
            state[c * 4 + 1],
            state[c * 4 + 2],
            state[c * 4 + 3],
        ];
        state[c * 4] = gf_mul(a[0], 14) ^ gf_mul(a[1], 11) ^ gf_mul(a[2], 13) ^ gf_mul(a[3], 9);
        state[c * 4 + 1] = gf_mul(a[0], 9) ^ gf_mul(a[1], 14) ^ gf_mul(a[2], 11) ^ gf_mul(a[3], 13);
        state[c * 4 + 2] = gf_mul(a[0], 13) ^ gf_mul(a[1], 9) ^ gf_mul(a[2], 14) ^ gf_mul(a[3], 11);
        state[c * 4 + 3] = gf_mul(a[0], 11) ^ gf_mul(a[1], 13) ^ gf_mul(a[2], 9) ^ gf_mul(a[3], 14);
    }
}

/// Raw AES-128-CBC decryption (no padding handling). `data` must be a
/// non-empty multiple of 16 bytes.
fn aes128_cbc_decrypt_raw(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Result<Vec<u8>> {
    if data.is_empty() || data.len() % 16 != 0 {
        return Err(EngineError::Protocol(format!(
            "AES-128 segment length {} is not a non-empty multiple of 16",
            data.len()
        )));
    }
    let cipher = Aes128::new(key);
    let mut out = Vec::with_capacity(data.len());
    let mut prev = *iv;
    for chunk in data.as_chunks::<16>().0 {
        let mut block: [u8; 16] = *chunk;
        let cipher_block = block;
        cipher.decrypt_block(&mut block);
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        out.extend_from_slice(&block);
        prev = cipher_block;
    }
    Ok(out)
}

/// AES-128-CBC decryption with PKCS#7 unpadding — the HLS segment
/// transform (RFC 8216 §5.2).
pub(crate) fn aes128_cbc_decrypt(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Result<Vec<u8>> {
    let mut out = aes128_cbc_decrypt_raw(key, iv, data)?;
    let pad = *out.last().expect("non-empty checked above") as usize;
    if pad == 0 || pad > 16 || pad > out.len() {
        return Err(EngineError::Protocol(
            "AES-128 segment has invalid PKCS#7 padding (wrong key or corrupt segment)".into(),
        ));
    }
    if out[out.len() - pad..].iter().any(|b| *b as usize != pad) {
        return Err(EngineError::Protocol(
            "AES-128 segment has invalid PKCS#7 padding (wrong key or corrupt segment)".into(),
        ));
    }
    out.truncate(out.len() - pad);
    Ok(out)
}

/// Test fixture builder: AES-128-CBC encryption with PKCS#7 padding.
#[cfg(test)]
pub(crate) fn aes128_cbc_encrypt_padded(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let cipher = Aes128::new(key);
    let pad = 16 - (data.len() % 16);
    let mut padded = data.to_vec();
    padded.extend(std::iter::repeat_n(pad as u8, pad));
    let mut out = Vec::with_capacity(padded.len());
    let mut prev = *iv;
    for chunk in padded.as_chunks::<16>().0 {
        let mut block: [u8; 16] = *chunk;
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&block);
        prev = block;
    }
    out
}

/// Parse an EXT-X-KEY `IV` attribute: hex with optional `0x` prefix,
/// left-padded with zero bytes to 16 when shorter (RFC 8216 allows
/// shorter hex sequences).
fn parse_hls_iv(s: &str) -> Result<[u8; 16]> {
    let hex = s
        .trim()
        .strip_prefix("0x")
        .or_else(|| s.trim().strip_prefix("0X"))
        .unwrap_or_else(|| s.trim());
    if hex.is_empty() || hex.len() > 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(EngineError::Protocol(format!("invalid EXT-X-KEY IV: {s}")));
    }
    let padded = format!("{hex:0>32}");
    let mut iv = [0u8; 16];
    for i in 0..16 {
        iv[i] = u8::from_str_radix(&padded[i * 2..i * 2 + 2], 16)
            .map_err(|_| EngineError::Protocol(format!("invalid EXT-X-KEY IV: {s}")))?;
    }
    Ok(iv)
}

/// IV derived from the media sequence number: the sequence as a
/// 128-bit big-endian integer (RFC 8216 §5.2).
fn sequence_iv(sequence: u64) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[8..].copy_from_slice(&sequence.to_be_bytes());
    iv
}

// ---------------------------------------------------------------- DASH

/// One downloadable DASH piece: a URL plus an optional byte range
/// `(offset, length)`; `length: None` means "to end of file"
/// (open-ended Range request).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashSegment {
    pub uri: String,
    pub byte_range: Option<(u64, Option<u64>)>,
}

impl DashSegment {
    fn whole(uri: String) -> DashSegment {
        DashSegment {
            uri,
            byte_range: None,
        }
    }
}

/// SegmentBase layout: one media file addressed by byte ranges.
/// `init_range`/`index_range` are `(offset, length)` from the
/// Initialization `range` attribute and the SegmentBase `indexRange`
/// attribute. The media ranges themselves are only known after
/// fetching and parsing the sidx box at `index_range`, so they are
/// resolved at download time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashSegmentBase {
    /// The single media file (effective BaseURL).
    pub uri: String,
    pub init_range: Option<(u64, u64)>,
    pub index_range: Option<(u64, u64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DashManifest {
    pub init: Option<DashSegment>,
    pub segments: Vec<DashSegment>,
    /// Set instead of `segments` for SegmentBase Representations.
    pub segment_base: Option<DashSegmentBase>,
    pub duration_secs: Option<f64>,
    pub bandwidth: Option<u64>,
}

/// Parse a DASH range attribute `start-end` (inclusive end) into
/// `(offset, length)`.
fn parse_dash_range(s: &str) -> Option<(u64, u64)> {
    let (start, end) = s.trim().split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let end: u64 = end.trim().parse().ok()?;
    if end < start {
        return None;
    }
    Some((start, end - start + 1))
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
        let name = &tag_inner[name_start..i];
        // Valid XML allows whitespace around '=' (`duration = "4"`).
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            // skip to next whitespace-separated token
            while i < bytes.len() && !(bytes[i] as char).is_whitespace() {
                i += 1;
            }
            continue;
        }
        i += 1; // '='
        while i < bytes.len() && (bytes[i] as char).is_whitespace() {
            i += 1;
        }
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

#[derive(Clone, Default)]
struct SegmentBaseInfo {
    index_range: Option<(u64, u64)>,
    init_range: Option<(u64, u64)>,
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
/// that yields segments; SegmentTemplate/SegmentBase may live on
/// Period, AdaptationSet or Representation level, SegmentList on
/// Representation level.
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
    let mut period_template: Option<TemplateInfo> = None;
    let mut adaptation_template: Option<TemplateInfo> = None;
    let mut period_segment_base: Option<SegmentBaseInfo> = None;
    let mut adaptation_segment_base: Option<SegmentBaseInfo> = None;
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
                period_template = None;
                period_segment_base = None;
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
                adaptation_segment_base = None;
            }
            ("AdaptationSet", true) => {
                in_adaptation = false;
                adaptation_template = None;
                adaptation_segment_base = None;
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
                    period_template = Some(tpl);
                }
            }
            ("SegmentBase", false) => {
                // Period- or AdaptationSet-level SegmentBase; the
                // Representation-level one is captured in the
                // Representation scan below.
                let mut info = SegmentBaseInfo {
                    index_range: xattr(&tag.attrs, "indexRange").and_then(parse_dash_range),
                    init_range: None,
                };
                if !tag.self_closing {
                    let mut j = i + 1;
                    while j < tags.len() && !(tags[j].name == "SegmentBase" && tags[j].closing) {
                        if tags[j].name == "Initialization" && !tags[j].closing {
                            info.init_range =
                                xattr(&tags[j].attrs, "range").and_then(parse_dash_range);
                        }
                        j += 1;
                    }
                    i = j - 1;
                }
                if in_adaptation {
                    adaptation_segment_base = Some(info);
                } else {
                    period_segment_base = Some(info);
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
                let mut rep_segment_base: Option<SegmentBaseInfo> = None;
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
                            "SegmentBase" if !t.closing => {
                                let mut info = SegmentBaseInfo {
                                    index_range: xattr(&t.attrs, "indexRange")
                                        .and_then(parse_dash_range),
                                    init_range: None,
                                };
                                if !t.self_closing {
                                    let mut k = j + 1;
                                    while k < tags.len()
                                        && !(tags[k].name == "SegmentBase" && tags[k].closing)
                                    {
                                        if tags[k].name == "Initialization" && !tags[k].closing {
                                            info.init_range = xattr(&tags[k].attrs, "range")
                                                .and_then(parse_dash_range);
                                        }
                                        k += 1;
                                    }
                                    j = k;
                                }
                                rep_segment_base = Some(info);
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
                let template = rep_template
                    .as_ref()
                    .or(adaptation_template.as_ref())
                    .or(period_template.as_ref());
                let segment_base_info = rep_segment_base
                    .as_ref()
                    .or(adaptation_segment_base.as_ref())
                    .or(period_segment_base.as_ref());
                if !seg_list.is_empty() {
                    candidates.push(Candidate {
                        bandwidth,
                        manifest: DashManifest {
                            init: seg_list_init
                                .as_deref()
                                .map(|u| DashSegment::whole(resolve_url(&effective_base, u))),
                            segments: seg_list
                                .iter()
                                .map(|u| DashSegment::whole(resolve_url(&effective_base, u)))
                                .collect(),
                            segment_base: None,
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
                                    segments.push(DashSegment::whole(resolve_url(
                                        &effective_base,
                                        &substitute_template(
                                            media, number, time, &rep_id, bandwidth,
                                        ),
                                    )));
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
                                    segments.push(DashSegment::whole(resolve_url(
                                        &effective_base,
                                        &substitute_template(
                                            media, number, time, &rep_id, bandwidth,
                                        ),
                                    )));
                                }
                            }
                        }
                        if !segments.is_empty() {
                            candidates.push(Candidate {
                                bandwidth,
                                manifest: DashManifest {
                                    init: tpl.initialization.as_deref().map(|u| {
                                        DashSegment::whole(resolve_url(
                                            &effective_base,
                                            &substitute_template(
                                                u,
                                                tpl.start_number,
                                                0,
                                                &rep_id,
                                                bandwidth,
                                            ),
                                        ))
                                    }),
                                    segments,
                                    segment_base: None,
                                    duration_secs,
                                    bandwidth: Some(bandwidth),
                                },
                            });
                        }
                    }
                } else if let Some(info) = segment_base_info {
                    // The media file is the effective BaseURL; it
                    // must actually name a file (a declared BaseURL
                    // that does not end in '/'), otherwise there is
                    // nothing addressable to range-fetch.
                    let base_declared = rep_base.is_some() || !base_scopes.is_empty();
                    if base_declared && !effective_base_str.ends_with('/') {
                        candidates.push(Candidate {
                            bandwidth,
                            manifest: DashManifest {
                                init: None,
                                segments: Vec::new(),
                                segment_base: Some(DashSegmentBase {
                                    uri: effective_base_str.clone(),
                                    init_range: info.init_range,
                                    index_range: info.index_range,
                                }),
                                duration_secs,
                                bandwidth: Some(bandwidth),
                            },
                        });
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

/// Fetch a small resource fully into memory (HLS key, DASH sidx):
/// retries transient failures up to 3 attempts. `range` is
/// `(start, Option<end-inclusive>)` as in [`request_follow`]; a
/// ranged fetch requires a 206 response.
fn fetch_bytes(ctx: &Ctx, url: &str, range: Option<(u64, Option<u64>)>) -> Result<Vec<u8>> {
    let mut last_err: Option<EngineError> = None;
    for _ in 0..3 {
        if ctx.cancel.load(Ordering::Relaxed) {
            return Err(EngineError::Cancelled);
        }
        match request_follow(ctx, "GET", url, range) {
            Ok((mut resp, _)) => {
                if resp.head.status >= 400 {
                    last_err = Some(EngineError::Http {
                        status: resp.head.status,
                        message: format!("fetch failed: {url}"),
                    });
                    continue;
                }
                if range.is_some() && resp.head.status != 206 {
                    return Err(EngineError::Protocol(format!(
                        "server ignored byte-range for {url}"
                    )));
                }
                let mut data = Vec::new();
                match resp.body.read_to_end(&mut data) {
                    Ok(_) => {
                        if data.len() > 64 * 1024 * 1024 {
                            return Err(EngineError::Protocol(format!(
                                "resource too large to buffer: {url}"
                            )));
                        }
                        return Ok(data);
                    }
                    Err(e) => last_err = Some(EngineError::Io(e)),
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| EngineError::Protocol("fetch failed".into())))
}

/// Fetch and validate an HLS AES-128 key: exactly 16 bytes (a
/// trailing newline from sloppy key servers is tolerated).
fn fetch_hls_key(ctx: &Ctx, uri: &str) -> Result<[u8; 16]> {
    let mut data = fetch_bytes(ctx, uri, None)?;
    while matches!(data.last(), Some(b'\n' | b'\r' | b' ' | b'\t')) && data.len() > 16 {
        data.pop();
    }
    data.try_into().map_err(|data: Vec<u8>| {
        EngineError::Protocol(format!(
            "HLS AES-128 key from {uri} is {} bytes, expected 16",
            data.len()
        ))
    })
}

/// Download one segment appending at the file's current end; retries
/// transient failures up to 3 attempts, truncating any partial bytes
/// from a failed attempt. `byte_range` is `(offset, Option<length>)`
/// (`None` length = to end of file). When `decrypt` is set the
/// segment is buffered whole, AES-128-CBC-decrypted + unpadded, and
/// only then written — a failed attempt never leaves ciphertext or
/// partial plaintext in the file. Progress counts plaintext bytes
/// written; the speed limiter is charged on wire bytes read.
struct SegmentSink {
    file: File,
    downloaded: u64,
    meter: SpeedMeter,
    http2_used: bool,
}

fn download_segment(
    ctx: &Ctx,
    url: &str,
    byte_range: Option<(u64, Option<u64>)>,
    decrypt: Option<(&[u8; 16], [u8; 16])>,
    sink: &mut SegmentSink,
    on_progress: &mut dyn FnMut(u64, Option<u64>, f64),
) -> Result<()> {
    let start_pos = sink.file.stream_position()?;
    let range = byte_range.map(|(offset, len)| (offset, len.map(|len| offset + len - 1)));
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
                let mut wire_bytes = 0u64;
                let mut written = 0u64;
                let mut cipher: Vec<u8> = Vec::new();
                let mut read_err: Option<EngineError> = None;
                loop {
                    if ctx.cancel.load(Ordering::Relaxed) {
                        return Err(EngineError::Cancelled);
                    }
                    match resp.body.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            ctx.throttle(n as u64)?;
                            wire_bytes += n as u64;
                            if decrypt.is_some() {
                                cipher.extend_from_slice(&buf[..n]);
                            } else {
                                sink.file.write_all(&buf[..n])?;
                                written += n as u64;
                                sink.downloaded += n as u64;
                                on_progress(
                                    sink.downloaded,
                                    None,
                                    sink.meter.sample(sink.downloaded),
                                );
                            }
                        }
                        Err(e) => {
                            read_err = Some(EngineError::Io(e));
                            break;
                        }
                    }
                }
                if let Some(e) = read_err {
                    sink.downloaded -= written;
                    last_err = Some(e);
                    continue;
                }
                if let Some((_, Some(len))) = byte_range {
                    if wire_bytes != len {
                        sink.downloaded -= written;
                        last_err = Some(EngineError::Protocol(format!(
                            "segment byte-range short: {wire_bytes}/{len}"
                        )));
                        continue;
                    }
                }
                if let Some((key, iv)) = decrypt {
                    match aes128_cbc_decrypt(key, &iv, &cipher) {
                        Ok(plain) => {
                            sink.file.write_all(&plain)?;
                            sink.downloaded += plain.len() as u64;
                            on_progress(sink.downloaded, None, sink.meter.sample(sink.downloaded));
                        }
                        Err(e) => {
                            // Wrong key or a truncated/corrupt
                            // segment: retry (truncation can be
                            // transient), then report honestly.
                            last_err = Some(e);
                            continue;
                        }
                    }
                }
                return Ok(());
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
/// `opts.max_bandwidth_bps`. `METHOD=AES-128` segments are decrypted
/// (key fetched per EXT-X-KEY URI, cached; explicit IV or
/// media-sequence IV). Other encryption methods (SAMPLE-AES, …) fail
/// before the destination file is created. Progress total is unknown
/// (`None`).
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
    // Validate encryption up front: unsupported methods and keyless
    // AES-128 fail before any file is created, never as garbage.
    for segment in &playlist.segments {
        if let Some(key) = &segment.key {
            if key.method != "AES-128" {
                return Err(EngineError::Protocol(format!(
                    "encrypted HLS ({}) is not supported",
                    key.method
                )));
            }
            if key.uri.is_none() {
                return Err(EngineError::Protocol(
                    "HLS AES-128 EXT-X-KEY without URI".into(),
                ));
            }
            if let Some(iv) = &key.iv {
                parse_hls_iv(iv)?;
            }
        }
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
            playlist.init_byte_range.map(|(o, l)| (o, Some(l))),
            None,
            &mut sink,
            &mut on_progress,
        )?;
    }
    let mut key_cache: std::collections::HashMap<String, [u8; 16]> =
        std::collections::HashMap::new();
    for segment in &playlist.segments {
        let decrypt = match &segment.key {
            None => None,
            Some(key) => {
                let uri = key.uri.as_deref().expect("validated above");
                if !key_cache.contains_key(uri) {
                    let fetched = fetch_hls_key(&ctx, uri)?;
                    key_cache.insert(uri.to_string(), fetched);
                }
                let iv = match &key.iv {
                    Some(iv) => parse_hls_iv(iv)?,
                    None => sequence_iv(segment.sequence),
                };
                Some((key_cache.get(uri).expect("just inserted"), iv))
            }
        };
        download_segment(
            &ctx,
            &segment.uri,
            segment.byte_range.map(|(o, l)| (o, Some(l))),
            decrypt,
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

/// Parse an ISO-BMFF `sidx` box (the DASH SegmentBase index) into
/// media byte ranges `(offset, length)`. `index_end` is the last
/// byte offset of the index range in the media file; referenced
/// segments start at `index_end + 1 + first_offset`. References to
/// further sidx boxes (reference_type 1) are an honest error.
fn parse_sidx(data: &[u8], index_end: u64) -> Result<Vec<(u64, u64)>> {
    let bad = |why: &str| EngineError::Protocol(format!("invalid sidx index: {why}"));
    if data.len() < 8 || &data[4..8] != b"sidx" {
        return Err(bad("not an sidx box"));
    }
    let size32 = u32::from_be_bytes(data[0..4].try_into().expect("4 bytes")) as u64;
    let (box_size, header_len) = match size32 {
        1 => {
            if data.len() < 16 {
                return Err(bad("truncated largesize"));
            }
            (
                u64::from_be_bytes(data[8..16].try_into().expect("8 bytes")),
                16usize,
            )
        }
        0 => (data.len() as u64, 8usize),
        n => (n, 8usize),
    };
    if box_size < header_len as u64 || box_size as usize > data.len() {
        return Err(bad("box size beyond fetched index range"));
    }
    let body = &data[header_len..box_size as usize];
    // version/flags(4) reference_ID(4) timescale(4)
    if body.len() < 12 {
        return Err(bad("truncated header"));
    }
    let version = body[0];
    let (first_offset, refs_start) = match version {
        0 => {
            // earliest_presentation_time(4) first_offset(4)
            if body.len() < 24 {
                return Err(bad("truncated version 0 header"));
            }
            (
                u32::from_be_bytes(body[16..20].try_into().expect("4 bytes")) as u64,
                24usize,
            )
        }
        1 => {
            // earliest_presentation_time(8) first_offset(8)
            if body.len() < 32 {
                return Err(bad("truncated version 1 header"));
            }
            (
                u64::from_be_bytes(body[20..28].try_into().expect("8 bytes")),
                32usize,
            )
        }
        v => return Err(bad(&format!("unsupported sidx version {v}"))),
    };
    // reserved(2) reference_count(2) precede the references; the
    // offsets above already include them (refs_start points past).
    let count_at = refs_start - 2;
    let reference_count =
        u16::from_be_bytes(body[count_at..count_at + 2].try_into().expect("2 bytes")) as usize;
    if body.len() < refs_start + reference_count * 12 {
        return Err(bad("truncated reference list"));
    }
    let mut pos = index_end + 1 + first_offset;
    let mut ranges = Vec::with_capacity(reference_count);
    for n in 0..reference_count {
        let at = refs_start + n * 12;
        let word = u32::from_be_bytes(body[at..at + 4].try_into().expect("4 bytes"));
        if word >> 31 != 0 {
            return Err(EngineError::Protocol(
                "nested sidx references (reference_type 1) are not supported".into(),
            ));
        }
        let referenced_size = (word & 0x7fff_ffff) as u64;
        if referenced_size == 0 {
            return Err(bad("zero-size referenced segment"));
        }
        ranges.push((pos, referenced_size));
        pos += referenced_size;
    }
    if ranges.is_empty() {
        return Err(bad("no referenced segments"));
    }
    Ok(ranges)
}

/// Download a DASH stream (MPD URL) to `dest`: init segment then media
/// segments of the chosen Representation, sequentially. SegmentBase
/// Representations fetch the Initialization range, then the sidx
/// index range, then each referenced media range via Range requests,
/// appended in order (the sidx box itself is not written out). With
/// no indexRange, the media tail after the init range is fetched
/// open-ended to end of file.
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
    let segments_used = if let Some(sb) = &manifest.segment_base {
        // Init: the declared Initialization range; when absent but
        // an index exists, everything before the index is the init
        // section (the de-facto SegmentBase layout).
        let init_range = sb
            .init_range
            .or_else(|| sb.index_range.map(|(offset, _)| (0, offset)));
        if let Some((offset, len)) = init_range {
            if len > 0 {
                download_segment(
                    &ctx,
                    &sb.uri,
                    Some((offset, Some(len))),
                    None,
                    &mut sink,
                    &mut on_progress,
                )?;
            }
        }
        match sb.index_range {
            Some((offset, len)) => {
                let index = fetch_bytes(&ctx, &sb.uri, Some((offset, Some(offset + len - 1))))?;
                let ranges = parse_sidx(&index, offset + len - 1)?;
                for (offset, len) in &ranges {
                    download_segment(
                        &ctx,
                        &sb.uri,
                        Some((*offset, Some(*len))),
                        None,
                        &mut sink,
                        &mut on_progress,
                    )?;
                }
                ranges.len()
            }
            None => {
                let start = init_range.map(|(offset, len)| offset + len).unwrap_or(0);
                let byte_range = if start == 0 {
                    None // whole file, plain GET
                } else {
                    Some((start, None))
                };
                download_segment(&ctx, &sb.uri, byte_range, None, &mut sink, &mut on_progress)?;
                1
            }
        }
    } else {
        if let Some(init) = &manifest.init {
            download_segment(
                &ctx,
                &init.uri,
                init.byte_range,
                None,
                &mut sink,
                &mut on_progress,
            )?;
        }
        for segment in &manifest.segments {
            download_segment(
                &ctx,
                &segment.uri,
                segment.byte_range,
                None,
                &mut sink,
                &mut on_progress,
            )?;
        }
        manifest.segments.len()
    };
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

/// Test fixture builder: version-0 sidx box referencing `sizes`,
/// first_offset 0.
#[cfg(test)]
pub(crate) fn make_sidx_box(sizes: &[u32]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&[0, 0, 0, 0]); // version/flags
    body.extend_from_slice(&1u32.to_be_bytes()); // reference_ID
    body.extend_from_slice(&1000u32.to_be_bytes()); // timescale
    body.extend_from_slice(&0u32.to_be_bytes()); // earliest_presentation_time
    body.extend_from_slice(&0u32.to_be_bytes()); // first_offset
    body.extend_from_slice(&0u16.to_be_bytes()); // reserved
    body.extend_from_slice(&(sizes.len() as u16).to_be_bytes());
    for size in sizes {
        body.extend_from_slice(&size.to_be_bytes());
        body.extend_from_slice(&4000u32.to_be_bytes()); // duration
        body.extend_from_slice(&0x9000_0000u32.to_be_bytes()); // SAP
    }
    let mut out = Vec::new();
    out.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(b"sidx");
    out.extend_from_slice(&body);
    out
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
        let key = pl.key.clone().unwrap();
        assert_eq!(key.method, "AES-128");
        assert_eq!(key.uri.as_deref(), Some("http://h/key.bin"));
        assert_eq!(pl.segments[0].key.as_ref(), Some(&key));
        assert_eq!(pl.segments[0].sequence, 0);
        assert_eq!(pl.segments[1].sequence, 1);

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
            m.init.as_ref().map(|i| i.uri.as_str()),
            Some("http://cdn.example.com/d/init-v2.mp4")
        );
        assert!(m.segment_base.is_none());
        assert_eq!(m.segments.len(), 15); // 60s / 4s
        assert_eq!(m.segments[0].uri, "http://cdn.example.com/d/seg-0001.m4s");
        assert_eq!(m.segments[14].uri, "http://cdn.example.com/d/seg-0015.m4s");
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
        let uris: Vec<&str> = m.segments.iter().map(|s| s.uri.as_str()).collect();
        assert_eq!(
            uris,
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
            m.init.as_ref().map(|i| i.uri.as_str()),
            Some("http://cdn2.example.com/x/init.mp4")
        );
        assert_eq!(m.segments.len(), 2);
        assert_eq!(m.segments[1].uri, "http://cdn2.example.com/x/2.m4s");

        assert!(parse_dash("<html></html>", "http://h/m.mpd").is_err());
        assert_eq!(parse_iso8601_duration("PT1H2M3.5S"), Some(3723.5));
        assert_eq!(
            substitute_template("a-$$-$Number%03d$-$Bandwidth$", 7, 0, "v", 42),
            "a-$-007-42"
        );
    }
    fn hex_bytes(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn aes128_known_answer_vectors() {
        // FIPS-197 Appendix C.1 AES-128 example.
        let key: [u8; 16] = hex_bytes("000102030405060708090a0b0c0d0e0f")
            .try_into()
            .unwrap();
        let plain: [u8; 16] = hex_bytes("00112233445566778899aabbccddeeff")
            .try_into()
            .unwrap();
        let cipher_expected = hex_bytes("69c4e0d86a7b0430d8cdb78070b4c55a");
        let aes = Aes128::new(&key);
        let mut block = plain;
        aes.encrypt_block(&mut block);
        assert_eq!(block.to_vec(), cipher_expected);
        aes.decrypt_block(&mut block);
        assert_eq!(block, plain);

        // NIST SP 800-38A F.2 CBC-AES128 (4 blocks, raw, no padding).
        let key: [u8; 16] = hex_bytes("2b7e151628aed2a6abf7158809cf4f3c")
            .try_into()
            .unwrap();
        let iv: [u8; 16] = hex_bytes("000102030405060708090a0b0c0d0e0f")
            .try_into()
            .unwrap();
        let cipher = hex_bytes(
            "7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2\
             73bed6b8e3c1743b7116e69e222295163ff1caa1681fac09120eca307586e1a7",
        );
        let plain = aes128_cbc_decrypt_raw(&key, &iv, &cipher).unwrap();
        assert_eq!(
            plain,
            hex_bytes(
                "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51\
                 30c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710"
            )
        );

        // PKCS#7 roundtrip at padding boundaries (empty, exact block,
        // one byte over) via the test-only encryptor.
        for len in [0usize, 1, 15, 16, 17, 1000] {
            let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let cipher = aes128_cbc_encrypt_padded(&key, &iv, &data);
            assert_eq!(cipher.len() % 16, 0);
            assert_eq!(aes128_cbc_decrypt(&key, &iv, &cipher).unwrap(), data);
        }
        // Wrong key / corrupt padding / bad length are honest errors.
        let cipher = aes128_cbc_encrypt_padded(&key, &iv, b"hello hls world!");
        let mut wrong_key = key;
        wrong_key[0] ^= 1;
        assert!(aes128_cbc_decrypt(&wrong_key, &iv, &cipher).is_err());
        assert!(aes128_cbc_decrypt(&key, &iv, &cipher[..20]).is_err());
        assert!(aes128_cbc_decrypt(&key, &iv, &[]).is_err());
    }

    #[test]
    fn hls_iv_parsing_and_sequence_iv() {
        assert_eq!(
            parse_hls_iv("0x000102030405060708090a0b0c0d0e0f").unwrap(),
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
        );
        // Short hex left-pads with zero bytes; 0X and bare hex work.
        let mut expected = [0u8; 16];
        expected[14] = 0x12;
        expected[15] = 0x34;
        assert_eq!(parse_hls_iv("0x1234").unwrap(), expected);
        assert_eq!(parse_hls_iv("1234").unwrap(), expected);
        assert!(parse_hls_iv("0xZZ").is_err());
        assert!(parse_hls_iv("").is_err());
        assert!(parse_hls_iv("0x00112233445566778899aabbccddeeff00").is_err());

        let mut expected = [0u8; 16];
        expected[15] = 42;
        assert_eq!(sequence_iv(42), expected);
        assert_eq!(sequence_iv(0), [0u8; 16]);
        let iv = sequence_iv(0x0102_0304_0506_0708);
        assert_eq!(&iv[8..], &[1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn hls_key_rotation_and_none_parse() {
        let playlist = "#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:100\n\
            #EXTINF:4,\nplain.ts\n\
            #EXT-X-KEY:METHOD=AES-128,URI=\"k1.bin\"\n\
            #EXTINF:4,\nenc1.ts\n#EXTINF:4,\nenc2.ts\n\
            #EXT-X-KEY:METHOD=AES-128,URI=\"k2.bin\",IV=0x2a\n\
            #EXTINF:4,\nenc3.ts\n\
            #EXT-X-KEY:METHOD=NONE\n\
            #EXTINF:4,\nplain2.ts\n#EXT-X-ENDLIST\n";
        let pl = parse_hls(playlist, "http://h/v/pl.m3u8").unwrap();
        assert_eq!(pl.segments.len(), 5);
        assert!(pl.segments[0].key.is_none());
        assert_eq!(
            pl.segments[1].key.as_ref().unwrap().uri.as_deref(),
            Some("http://h/v/k1.bin")
        );
        assert_eq!(pl.segments[1].sequence, 101);
        assert_eq!(pl.segments[2].sequence, 102);
        let k2 = pl.segments[3].key.as_ref().unwrap();
        assert_eq!(k2.uri.as_deref(), Some("http://h/v/k2.bin"));
        assert_eq!(k2.iv.as_deref(), Some("0x2a"));
        assert!(pl.segments[4].key.is_none());
        // Playlist-level key is the first declared.
        assert_eq!(
            pl.key.as_ref().unwrap().uri.as_deref(),
            Some("http://h/v/k1.bin")
        );
    }

    #[test]
    fn dash_segment_base_parse() {
        // Representation-level SegmentBase + BaseURL media file.
        let mpd = r#"<MPD mediaPresentationDuration="PT20S" type="static"><Period>
          <AdaptationSet mimeType="video/mp4">
           <Representation id="v1" bandwidth="800000">
            <BaseURL>movie-800k.mp4</BaseURL>
            <SegmentBase indexRange="1000-1099" timescale="1000">
             <Initialization range="0-999"/>
            </SegmentBase>
           </Representation>
           <Representation id="v2" bandwidth="2000000">
            <BaseURL>movie-2m.mp4</BaseURL>
            <SegmentBase indexRange="2000-2199">
             <Initialization range="0-1999"/>
            </SegmentBase>
           </Representation>
          </AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://cdn.example.com/d/manifest.mpd").unwrap();
        assert_eq!(m.bandwidth, Some(2000000));
        let sb = m.segment_base.as_ref().unwrap();
        assert_eq!(sb.uri, "http://cdn.example.com/d/movie-2m.mp4");
        assert_eq!(sb.init_range, Some((0, 2000)));
        assert_eq!(sb.index_range, Some((2000, 200)));
        assert!(m.segments.is_empty() && m.init.is_none());
        let capped = parse_dash_capped(
            mpd,
            "http://cdn.example.com/d/manifest.mpd",
            Some(1_000_000),
        )
        .unwrap();
        assert_eq!(
            capped.segment_base.as_ref().unwrap().uri,
            "http://cdn.example.com/d/movie-800k.mp4"
        );

        // AdaptationSet-level SegmentBase, self-closing (no
        // Initialization child), Period BaseURL names the file.
        let mpd = r#"<MPD type="static"><Period><BaseURL>film.mp4</BaseURL>
          <AdaptationSet><SegmentBase indexRange="500-599"/>
           <Representation id="v" bandwidth="10"/>
          </AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        let sb = m.segment_base.as_ref().unwrap();
        assert_eq!(sb.uri, "http://h/d/film.mp4");
        assert_eq!(sb.init_range, None);
        assert_eq!(sb.index_range, Some((500, 100)));

        // SegmentBase without any BaseURL naming a file: no candidate.
        let mpd = r#"<MPD type="static"><Period><AdaptationSet>
           <Representation id="v" bandwidth="10">
            <SegmentBase indexRange="500-599"><Initialization range="0-499"/></SegmentBase>
           </Representation></AdaptationSet></Period></MPD>"#;
        assert!(parse_dash(mpd, "http://h/d/m.mpd").is_err());

        assert_eq!(parse_dash_range("0-999"), Some((0, 1000)));
        assert_eq!(parse_dash_range("1000-1000"), Some((1000, 1)));
        assert_eq!(parse_dash_range("999-0"), None);
        assert_eq!(parse_dash_range("abc"), None);
    }

    #[test]
    fn sidx_parse_ranges_and_errors() {
        // Index occupies file bytes 1000..=1099; media follows it.
        let sidx = make_sidx_box(&[5000, 6000, 7000]);
        assert_eq!(sidx.len(), 8 + 24 + 36);
        let ranges = parse_sidx(&sidx, 1099).unwrap();
        assert_eq!(ranges, vec![(1100, 5000), (6100, 6000), (12100, 7000)]);

        // first_offset shifts the anchor.
        let mut shifted = make_sidx_box(&[100]);
        // first_offset field: 8 (box header) + 16 into body.
        shifted[24..28].copy_from_slice(&50u32.to_be_bytes());
        assert_eq!(parse_sidx(&shifted, 1099).unwrap(), vec![(1150, 100)]);

        // Errors: not sidx, truncated, nested reference, zero size.
        assert!(parse_sidx(b"not a box at all", 99).is_err());
        assert!(parse_sidx(&sidx[..20], 1099).is_err());
        let nested = make_sidx_box(&[0x8000_0100]);
        assert!(parse_sidx(&nested, 1099).is_err());
        let zero = make_sidx_box(&[0]);
        assert!(parse_sidx(&zero, 1099).is_err());
    }
}

#[cfg(test)]
mod tests_cov {
    use super::*;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn hls_parse_malformed_variants() {
        // Master with STREAM-INF but no variant URI line.
        assert!(parse_hls(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=100\n",
            "http://h/m.m3u8"
        )
        .is_err());
        // Garbage numbers degrade to None/0, unknown tags ignored,
        // CRLF + blank lines tolerated.
        let pl = parse_hls(
            "#EXTM3U\r\n\r\n#EXT-X-TARGETDURATION:soon\r\n#EXT-X-MEDIA-SEQUENCE:xyz\r\n\
             #EXT-X-UNKNOWN-TAG:whatever\r\n#EXTINF:later,\r\nseg.ts\r\n",
            "http://h/pl.m3u8",
        )
        .unwrap();
        assert_eq!(pl.target_duration, None);
        assert_eq!(pl.media_sequence, 0);
        assert_eq!(pl.segments[0].duration, 0.0);
        // Non-audio rendition and audio without URI are noted by omission.
        let pl = parse_hls(
            "#EXTM3U\n#EXT-X-MEDIA:TYPE=SUBTITLES,URI=\"subs.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=AUDIO,NAME=\"en\"\n#EXTINF:1,\na.ts\n",
            "http://h/pl.m3u8",
        )
        .unwrap();
        assert!(pl.audio_renditions.is_empty());
        // EXT-X-MAP with BYTERANGE; EXT-X-KEY without METHOD = NONE.
        let pl = parse_hls(
            "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"100@50\"\n\
             #EXT-X-KEY:URI=\"k.bin\"\n#EXTINF:1,\na.ts\n",
            "http://h/pl.m3u8",
        )
        .unwrap();
        assert_eq!(pl.init_byte_range, Some((50, 100)));
        assert!(pl.key.is_none() && pl.segments[0].key.is_none());
        // Variant with garbage bandwidth; quoted attr containing '='.
        let pl = parse_hls(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=fast,CODECS=\"a=b,c=d\"\nlo.m3u8\n",
            "http://h/m.m3u8",
        )
        .unwrap();
        assert_eq!(pl.variants[0].bandwidth, None);
        assert_eq!(pl.variants[0].codecs.as_deref(), Some("a=b,c=d"));
        // Attr parser edges: missing '=', empty key, unterminated quote.
        assert_eq!(parse_attrs("A=1,BROKEN"), vec![("A".into(), "1".into())]);
        assert!(parse_attrs("=orphan").is_empty());
        assert_eq!(
            parse_attrs("A=\"unterminated"),
            vec![("A".into(), "unterminated".into())]
        );
        assert_eq!(parse_byte_range("100@x", 0), None);
        assert_eq!(parse_byte_range("x", 7), None);
        assert_eq!(parse_byte_range(" 100 ", 7), Some((7, 100)));
        // Bad base URL is an error, empty playlist parses empty.
        assert!(parse_hls("#EXTM3U\n", "not a url").is_err());
        let pl = parse_hls("#EXTM3U\n", "http://h/pl.m3u8").unwrap();
        assert!(pl.segments.is_empty() && !pl.is_master);
    }

    #[test]
    fn aes_and_iv_error_paths() {
        let key = [3u8; 16];
        let iv = [0u8; 16];
        assert!(aes128_cbc_decrypt(&key, &iv, &[]).is_err());
        assert!(aes128_cbc_decrypt(&key, &iv, &[0u8; 15]).is_err());
        // First block of an encryption of 16 zero bytes decrypts to
        // zeros: pad byte 0 is invalid.
        let ct = aes128_cbc_encrypt_padded(&key, &iv, &[0u8; 16]);
        assert!(aes128_cbc_decrypt(&key, &iv, &ct[..16]).is_err());
        // Pad byte 32 (> block size) and mismatched pad bytes.
        let mut plain = [0u8; 16];
        plain[15] = 32;
        let ct = aes128_cbc_encrypt_padded(&key, &iv, &plain);
        assert!(aes128_cbc_decrypt(&key, &iv, &ct[..16]).is_err());
        plain[14] = 3;
        plain[15] = 2;
        let ct = aes128_cbc_encrypt_padded(&key, &iv, &plain);
        assert!(aes128_cbc_decrypt(&key, &iv, &ct[..16]).is_err());
        // Roundtrip incl. empty plaintext (full padding block).
        let ct = aes128_cbc_encrypt_padded(&key, &iv, &[]);
        assert_eq!(
            aes128_cbc_decrypt(&key, &iv, &ct).unwrap(),
            Vec::<u8>::new()
        );

        for bad in ["", "0x", "0X", "zz", "0x123g", &"ab".repeat(17)] {
            assert!(parse_hls_iv(bad).is_err(), "{bad:?}");
        }
        assert_eq!(parse_hls_iv("0X1").unwrap()[15], 1);
        assert_eq!(parse_hls_iv("abc").unwrap()[14..], [0x0a, 0xbc]);
        assert_eq!(sequence_iv(0), [0u8; 16]);
        assert_eq!(sequence_iv(u64::MAX)[8..], [0xff; 8]);
    }

    #[test]
    fn dash_parse_malformed_variants() {
        assert!(parse_dash("", "http://h/m.mpd").is_err());
        assert!(parse_dash("<MPD>", "not a url").is_err());
        // MPD with no representations at all.
        assert!(parse_dash("<MPD><Period/></MPD>", "http://h/m.mpd").is_err());
        // Truncated tag at EOF does not hang or panic.
        assert!(parse_dash("<MPD><Period><AdaptationSet", "http://h/m.mpd").is_err());

        assert_eq!(parse_iso8601_duration("P1W"), Some(604800.0));
        assert_eq!(parse_iso8601_duration("P1DT2H"), Some(93600.0));
        assert_eq!(parse_iso8601_duration("PT"), Some(0.0));
        assert_eq!(parse_iso8601_duration("1H"), None);
        assert_eq!(parse_iso8601_duration("P1Y"), None);
        assert_eq!(parse_iso8601_duration("PT1X"), None);
        assert_eq!(parse_iso8601_duration("PT.S"), None);
        assert_eq!(parse_dash_range(" 5 - 9 "), Some((5, 5)));
        assert_eq!(parse_dash_range("5-"), None);
        assert_eq!(parse_dash_range("-5"), None);

        // XML attr edges: single quotes, unquoted value skipped, bare
        // token skipped, entities unescaped.
        let attrs = xml_attrs("a='1' b=2 bare c=\"x&amp;y&lt;z&gt;&quot;q&apos;\"");
        assert_eq!(xattr(&attrs, "a"), Some("1"));
        assert_eq!(xattr(&attrs, "b"), None);
        assert_eq!(xattr(&attrs, "c"), Some("x&y<z>\"q'"));
        assert!(xml_attrs("").is_empty());
        assert!(xml_attrs("a=").is_empty());

        // Template substitution edges.
        assert_eq!(
            substitute_template("a-$Unknown$-b", 1, 2, "v", 3),
            "a-$Unknown$-b"
        );
        assert_eq!(substitute_template("a-$Number", 1, 2, "v", 3), "a-$Number");
        assert_eq!(
            substitute_template("$Time$-$RepresentationID$-$Number%0d$", 5, 9, "r1", 3),
            "9-r1-5"
        );
        assert_eq!(substitute_template("plain", 1, 2, "v", 3), "plain");
    }

    #[test]
    fn dash_parse_layout_variants() {
        // Period-level SegmentTemplate; Period duration beats MPD;
        // comment + doctype tags skipped; MPD-level BaseURL.
        let mpd = r#"<!DOCTYPE MPD><!-- c --><MPD mediaPresentationDuration="PT100S">
          <BaseURL>cdn/</BaseURL><Period duration="PT12S">
          <SegmentTemplate timescale="1" duration="4" media="s$Number$.m4s"/>
          <AdaptationSet><Representation id="v" bandwidth="10"/></AdaptationSet>
          </Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        assert_eq!(m.segments.len(), 3);
        assert_eq!(m.duration_secs, Some(12.0));
        assert_eq!(m.segments[0].uri, "http://h/d/cdn/s1.m4s");

        // Timeline r=-1 repeats to period end; d=0 entries skipped.
        let mpd = r#"<MPD mediaPresentationDuration="PT30S"><Period><AdaptationSet>
          <Representation id="v" bandwidth="10"><SegmentTemplate media="s$Time$.m4s">
          <SegmentTimeline><S t="0" d="0" r="5"/><S t="0" d="10" r="-1"/></SegmentTimeline>
          </SegmentTemplate></Representation></AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/m.mpd").unwrap();
        assert_eq!(m.segments.len(), 3);
        // r=-1 without any duration: exactly one segment (honest limit).
        let mpd = mpd.replace(" mediaPresentationDuration=\"PT30S\"", "");
        let m = parse_dash(&mpd, "http://h/m.mpd").unwrap();
        assert_eq!(m.segments.len(), 1);

        // Template with zero duration or no media yields no candidate.
        for tpl in [
            r#"<SegmentTemplate duration="0" media="s$Number$.m4s"/>"#,
            r#"<SegmentTemplate duration="4"/>"#,
            r#"<SegmentTemplate media="s$Number$.m4s"/>"#, // no duration known
        ] {
            let mpd = format!(
                "<MPD><Period><AdaptationSet>{tpl}\
                 <Representation id=\"v\" bandwidth=\"10\"/></AdaptationSet></Period></MPD>"
            );
            assert!(parse_dash(&mpd, "http://h/m.mpd").is_err(), "{tpl}");
        }

        // Cap below every bandwidth picks the lowest above it.
        let mpd = r#"<MPD mediaPresentationDuration="PT8S"><Period><AdaptationSet>
          <SegmentTemplate duration="4" media="s$Number$.m4s"/>
          <Representation id="a" bandwidth="500"/><Representation id="b" bandwidth="900"/>
          </AdaptationSet></Period></MPD>"#;
        let m = parse_dash_capped(mpd, "http://h/m.mpd", Some(100)).unwrap();
        assert_eq!(m.bandwidth, Some(500));

        // SegmentList without Initialization; empty BaseURL ignored.
        let mpd = r#"<MPD><Period><BaseURL></BaseURL><AdaptationSet>
          <Representation id="v" bandwidth="5"><SegmentList>
          <SegmentURL media="1.m4s"/></SegmentList></Representation>
          </AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        assert!(m.init.is_none());
        assert_eq!(m.segments[0].uri, "http://h/d/1.m4s");

        // Period-level SegmentBase (non-self-closing) + Period BaseURL.
        let mpd = r#"<MPD><Period><BaseURL>film.mp4</BaseURL>
          <SegmentBase indexRange="500-599"><Initialization range="0-499"/></SegmentBase>
          <AdaptationSet><Representation id="v" bandwidth="10"/></AdaptationSet>
          </Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        let sb = m.segment_base.unwrap();
        assert_eq!(sb.init_range, Some((0, 500)));
        assert_eq!(sb.index_range, Some((500, 100)));

        // AdaptationSet-level SegmentBase with Initialization child.
        let mpd = r#"<MPD><Period><BaseURL>film.mp4</BaseURL><AdaptationSet>
          <SegmentBase indexRange="500-599"><Initialization range="0-499"/></SegmentBase>
          <Representation id="v" bandwidth="10"/></AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        assert_eq!(m.segment_base.unwrap().init_range, Some((0, 500)));
    }

    #[test]
    fn sidx_more_error_variants() {
        // Version 1 box (64-bit times/offsets).
        let mut body = vec![1, 0, 0, 0];
        body.extend_from_slice(&1u32.to_be_bytes());
        body.extend_from_slice(&1000u32.to_be_bytes());
        body.extend_from_slice(&0u64.to_be_bytes()); // EPT
        body.extend_from_slice(&10u64.to_be_bytes()); // first_offset
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes()); // count
        body.extend_from_slice(&100u32.to_be_bytes());
        body.extend_from_slice(&4000u32.to_be_bytes());
        body.extend_from_slice(&0x9000_0000u32.to_be_bytes());
        let mut sidx = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        sidx.extend_from_slice(b"sidx");
        sidx.extend_from_slice(&body);
        assert_eq!(parse_sidx(&sidx, 99).unwrap(), vec![(110, 100)]);

        // Largesize (size32 == 1) and size32 == 0 (to end of data).
        let base = make_sidx_box(&[50]);
        let mut large = 1u32.to_be_bytes().to_vec();
        large.extend_from_slice(b"sidx");
        large.extend_from_slice(&((base.len() + 8) as u64).to_be_bytes());
        large.extend_from_slice(&base[8..]);
        assert_eq!(parse_sidx(&large, 99).unwrap(), vec![(100, 50)]);
        assert!(parse_sidx(&large[..12], 99).is_err()); // truncated largesize
        let mut zero = base.clone();
        zero[0..4].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(parse_sidx(&zero, 99).unwrap(), vec![(100, 50)]);

        // Unsupported version, truncated headers, empty reference list,
        // box size beyond data.
        let mut v2 = base.clone();
        v2[8] = 2;
        assert!(parse_sidx(&v2, 99).is_err());
        let mut tiny = 20u32.to_be_bytes().to_vec();
        tiny.extend_from_slice(b"sidx");
        tiny.extend_from_slice(&[0u8; 12]);
        assert!(parse_sidx(&tiny, 99).is_err());
        let empty = make_sidx_box(&[]);
        assert!(parse_sidx(&empty, 99).is_err());
        let mut beyond = base.clone();
        beyond[0..4].copy_from_slice(&9999u32.to_be_bytes());
        assert!(parse_sidx(&beyond, 99).is_err());
        assert!(parse_sidx(&[], 99).is_err());
        assert!(parse_sidx(b"1234sidx", 99).is_err());
    }

    #[test]
    fn pick_variant_edges() {
        assert!(pick_variant(&[], None).is_none());
        let mk = |bw| HlsVariant {
            uri: "v.m3u8".into(),
            bandwidth: bw,
            resolution: None,
            codecs: None,
            audio_group: None,
        };
        let variants = vec![mk(Some(500)), mk(None), mk(Some(900))];
        assert_eq!(pick_variant(&variants, Some(100)).unwrap().bandwidth, None);
        assert_eq!(pick_variant(&variants, None).unwrap().bandwidth, Some(900));
    }

    // ---- download error paths against a local scripted server ----

    struct Resp {
        status: u16,
        body: Vec<u8>,
        honor_range: bool,
        raw: Option<Vec<u8>>,
    }
    impl Resp {
        fn ok(body: impl Into<Vec<u8>>) -> Resp {
            Resp {
                status: 200,
                body: body.into(),
                honor_range: true,
                raw: None,
            }
        }
    }

    fn serve(files: HashMap<String, Resp>) -> (String, Arc<Mutex<HashMap<String, usize>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let files = Arc::new(files);
        let hits = Arc::new(Mutex::new(HashMap::new()));
        let hits2 = Arc::clone(&hits);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let files = Arc::clone(&files);
                let hits = Arc::clone(&hits2);
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    let _ = reader.read_line(&mut line);
                    let mut range = None;
                    loop {
                        let mut h = String::new();
                        if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                            break;
                        }
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            if let Some((a, b)) = v.trim().split_once('-') {
                                range = Some((
                                    a.parse::<u64>().unwrap_or(0),
                                    b.parse::<u64>().unwrap_or(u64::MAX),
                                ));
                            }
                        }
                    }
                    let path = line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("/")
                        .split('?')
                        .next()
                        .unwrap_or("/")
                        .to_string();
                    *hits.lock().unwrap().entry(path.clone()).or_default() += 1;
                    let Some(resp) = files.get(&path) else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    };
                    if let Some(raw) = &resp.raw {
                        let _ = stream.write_all(raw);
                        return;
                    }
                    let (status, body): (u16, &[u8]) = match (range, resp.honor_range) {
                        (Some((a, b)), true) if resp.status == 200 => {
                            let end = (b.min(resp.body.len().saturating_sub(1) as u64)) as usize;
                            (206, &resp.body[a as usize..=end])
                        }
                        _ => (resp.status, &resp.body),
                    };
                    let head = format!(
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(body);
                });
            }
        });
        (format!("http://{addr}"), hits)
    }

    fn dest(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("jdm-media-cov-{}-{name}", std::process::id()))
    }

    #[test]
    fn hls_download_error_paths() {
        let opts = DownloadOptions::default();
        // Manifest 404.
        let (base, _) = serve(HashMap::new());
        assert!(download_hls(&format!("{base}/x.m3u8"), &dest("a"), &opts, |_, _, _| {}).is_err());
        assert!(download_dash(&format!("{base}/x.mpd"), &dest("a"), &opts, |_, _, _| {}).is_err());

        // No segments; AES-128 without URI; bad IV: all fail pre-file.
        for (name, playlist) in [
            ("empty", "#EXTM3U\n#EXT-X-ENDLIST\n"),
            (
                "nouri",
                "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128\n#EXTINF:1,\na.ts\n",
            ),
            (
                "badiv",
                "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\",IV=0xzz\n#EXTINF:1,\na.ts\n",
            ),
        ] {
            let mut files = HashMap::new();
            files.insert("/pl.m3u8".into(), Resp::ok(playlist.as_bytes().to_vec()));
            let (base, _) = serve(files);
            let d = dest(name);
            let _ = std::fs::remove_file(&d);
            assert!(
                download_hls(&format!("{base}/pl.m3u8"), &d, &opts, |_, _, _| {}).is_err(),
                "{name}"
            );
            assert!(!d.exists(), "{name} must not create dest");
        }

        // Segment 404 retries exactly 3 attempts.
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXTINF:1,\nseg.ts\n".to_vec()),
        );
        let (base, hits) = serve(files);
        assert!(download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("seg404"),
            &opts,
            |_, _, _| {}
        )
        .is_err());
        assert_eq!(hits.lock().unwrap()["/seg.ts"], 3);

        // Byte-range segment whose server ignores Range: honest error.
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXT-X-BYTERANGE:4@0\n#EXTINF:1,\nfile.ts\n".to_vec()),
        );
        let mut seg = Resp::ok(b"0123456789".to_vec());
        seg.honor_range = false;
        files.insert("/file.ts".into(), seg);
        let (base, _) = serve(files);
        assert!(download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("range"),
            &opts,
            |_, _, _| {}
        )
        .is_err());

        // Short byte-range body (206 but fewer bytes than declared).
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXT-X-BYTERANGE:100@0\n#EXTINF:1,\nfile.ts\n".to_vec()),
        );
        files.insert("/file.ts".into(), Resp::ok(b"0123456789".to_vec()));
        let (base, hits) = serve(files);
        assert!(download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("short"),
            &opts,
            |_, _, _| {}
        )
        .is_err());
        assert_eq!(hits.lock().unwrap()["/file.ts"], 3);

        // Key of wrong length; key with trailing newline accepted.
        let key = [9u8; 16];
        let plain = b"hello hls world!!";
        let cipher = aes128_cbc_encrypt_padded(&key, &sequence_iv(0), plain);
        for (name, key_body, ok) in [
            ("badkey", vec![1u8; 10], false),
            ("nlkey", [key.as_slice(), b"\r\n"].concat(), true),
        ] {
            let mut files = HashMap::new();
            files.insert(
                "/pl.m3u8".into(),
                Resp::ok(
                    b"#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k.bin\"\n#EXTINF:1,\na.ts\n"
                        .to_vec(),
                ),
            );
            files.insert("/k.bin".into(), Resp::ok(key_body));
            files.insert("/a.ts".into(), Resp::ok(cipher.clone()));
            let (base, _) = serve(files);
            let d = dest(name);
            let result = download_hls(&format!("{base}/pl.m3u8"), &d, &opts, |_, _, _| {});
            assert_eq!(result.is_ok(), ok, "{name}");
            if ok {
                assert_eq!(std::fs::read(&d).unwrap(), plain);
            }
        }

        // Master whose variant playlist 404s.
        let mut files = HashMap::new();
        files.insert(
            "/master.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nmissing.m3u8\n".to_vec()),
        );
        let (base, _) = serve(files);
        assert!(download_hls(
            &format!("{base}/master.m3u8"),
            &dest("master404"),
            &opts,
            |_, _, _| {}
        )
        .is_err());

        // Cancelled before segment fetch.
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXTINF:1,\na.ts\n".to_vec()),
        );
        files.insert("/a.ts".into(), Resp::ok(b"data".to_vec()));
        let (base, _) = serve(files);
        let opts = DownloadOptions {
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            ..DownloadOptions::default()
        };
        // Manifest fetch itself is not cancel-checked; segment is.
        let result = download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("cancel"),
            &opts,
            |_, _, _| {},
        );
        assert!(matches!(result, Err(EngineError::Cancelled)));
    }

    #[test]
    fn dash_download_error_and_segment_base_paths() {
        let opts = DownloadOptions::default();
        // Segment 404 retries 3x.
        let mpd = r#"<MPD mediaPresentationDuration="PT4S"><Period><AdaptationSet>
          <SegmentTemplate duration="4" media="s$Number$.m4s"/>
          <Representation id="v" bandwidth="10"/></AdaptationSet></Period></MPD>"#;
        let mut files = HashMap::new();
        files.insert("/m.mpd".into(), Resp::ok(mpd.as_bytes().to_vec()));
        let (base, hits) = serve(files);
        assert!(download_dash(
            &format!("{base}/m.mpd"),
            &dest("dash404"),
            &opts,
            |_, _, _| {}
        )
        .is_err());
        assert_eq!(hits.lock().unwrap()["/s1.m4s"], 3);

        // SegmentBase with no indexRange and no init: whole file GET.
        let mpd = r#"<MPD><Period><AdaptationSet>
          <Representation id="v" bandwidth="10"><BaseURL>movie.mp4</BaseURL>
          <SegmentBase/></Representation></AdaptationSet></Period></MPD>"#;
        let mut files = HashMap::new();
        files.insert("/m.mpd".into(), Resp::ok(mpd.as_bytes().to_vec()));
        files.insert("/movie.mp4".into(), Resp::ok(b"whole-movie".to_vec()));
        let (base, _) = serve(files);
        let d = dest("dashwhole");
        let out = download_dash(&format!("{base}/m.mpd"), &d, &opts, |_, _, _| {}).unwrap();
        assert_eq!(out.segments_used, 1);
        assert_eq!(std::fs::read(&d).unwrap(), b"whole-movie");

        // SegmentBase: init range length 0 skipped, sidx then media.
        let sidx = make_sidx_box(&[4]);
        let mut movie = vec![0u8; 100];
        movie.extend_from_slice(&sidx);
        movie.extend_from_slice(b"DATA");
        let index_end = 100 + sidx.len() - 1;
        let mpd = format!(
            r#"<MPD><Period><AdaptationSet>
            <Representation id="v" bandwidth="10"><BaseURL>movie.mp4</BaseURL>
            <SegmentBase indexRange="100-{index_end}"><Initialization range="0-0"/></SegmentBase>
            </Representation></AdaptationSet></Period></MPD>"#
        );
        // range 0-0 is length 1, so expect 1 init byte + DATA.
        let mut files = HashMap::new();
        files.insert("/m.mpd".into(), Resp::ok(mpd.into_bytes()));
        files.insert("/movie.mp4".into(), Resp::ok(movie));
        let (base, _) = serve(files);
        let d = dest("dashsb");
        download_dash(&format!("{base}/m.mpd"), &d, &opts, |_, _, _| {}).unwrap();
        assert_eq!(std::fs::read(&d).unwrap(), b"\0DATA");

        // sidx fetch where server ignores Range: honest error.
        let mut files = HashMap::new();
        let mpd = format!(
            r#"<MPD><Period><AdaptationSet>
            <Representation id="v" bandwidth="10"><BaseURL>movie.mp4</BaseURL>
            <SegmentBase indexRange="100-{index_end}"/>
            </Representation></AdaptationSet></Period></MPD>"#
        );
        files.insert("/m.mpd".into(), Resp::ok(mpd.into_bytes()));
        let mut movie_resp = Resp::ok(vec![0u8; 300]);
        movie_resp.honor_range = false;
        files.insert("/movie.mp4".into(), movie_resp);
        let (base, _) = serve(files);
        assert!(download_dash(
            &format!("{base}/m.mpd"),
            &dest("dashrange"),
            &opts,
            |_, _, _| {}
        )
        .is_err());

        // Nested destination directories are created.
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXTINF:1,\na.ts\n".to_vec()),
        );
        files.insert("/a.ts".into(), Resp::ok(b"xy".to_vec()));
        let (base, _) = serve(files);
        let d = dest("nested").join("deep/out.ts");
        let _ = std::fs::remove_dir_all(dest("nested"));
        download_hls(&format!("{base}/pl.m3u8"), &d, &opts, |_, _, _| {}).unwrap();
        assert_eq!(std::fs::read(&d).unwrap(), b"xy");
    }

    #[test]
    fn dash_timeline_templates_at_period_and_adaptation_level() {
        // Period-level (non-self-closing) SegmentTemplate carrying a
        // SegmentTimeline: explicit t anchors, a missing t continues
        // from the previous entry, a missing d entry is skipped but
        // its t still re-anchors the following entry.
        let mpd = r#"<MPD mediaPresentationDuration="PT60S"><Period>
          <SegmentTemplate timescale="1" startNumber="3" media="s-$Number$-$Time$.m4s">
           <SegmentTimeline>
            <S t="100" d="10" r="1"/><S d="10"/><S t="200"/><S d="5"/>
           </SegmentTimeline>
          </SegmentTemplate>
          <AdaptationSet><Representation id="v" bandwidth="10"/></AdaptationSet>
          </Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        let uris: Vec<&str> = m.segments.iter().map(|s| s.uri.as_str()).collect();
        assert_eq!(
            uris,
            vec![
                "http://h/d/s-3-100.m4s",
                "http://h/d/s-4-110.m4s",
                "http://h/d/s-5-120.m4s",
                "http://h/d/s-6-200.m4s",
            ]
        );

        // AdaptationSet-level timeline template (also non-self-closing).
        let mpd = r#"<MPD><Period><AdaptationSet>
          <SegmentTemplate media="a-$Time$.m4s"><SegmentTimeline>
           <S t="0" d="4" r="2"/>
          </SegmentTimeline></SegmentTemplate>
          <Representation id="a" bandwidth="10"/>
          </AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/m.mpd").unwrap();
        let uris: Vec<&str> = m.segments.iter().map(|s| s.uri.as_str()).collect();
        assert_eq!(
            uris,
            vec!["http://h/a-0.m4s", "http://h/a-4.m4s", "http://h/a-8.m4s"]
        );

        // Representation-level template with duration math (no
        // timeline) plus a Representation BaseURL.
        let mpd = r#"<MPD mediaPresentationDuration="PT12S"><Period><AdaptationSet>
          <Representation id="v1" bandwidth="42"><BaseURL>rep/</BaseURL>
           <SegmentTemplate timescale="2" duration="8" startNumber="3"
             initialization="init-$RepresentationID$.mp4"
             media="s$Number$-$Time$-$Bandwidth$.m4s"/>
          </Representation></AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        assert_eq!(
            m.init.as_ref().map(|i| i.uri.as_str()),
            Some("http://h/d/rep/init-v1.mp4")
        );
        let uris: Vec<&str> = m.segments.iter().map(|s| s.uri.as_str()).collect();
        assert_eq!(
            uris,
            vec![
                "http://h/d/rep/s3-0-42.m4s",
                "http://h/d/rep/s4-8-42.m4s",
                "http://h/d/rep/s5-16-42.m4s",
            ]
        );

        // A BaseURL appearing before <MPD> (malformed, tolerated):
        // no enclosing element, so it scopes to the MPD subtree.
        let mpd = r#"<BaseURL>cdn/</BaseURL>
          <MPD mediaPresentationDuration="PT8S"><Period><AdaptationSet>
          <SegmentTemplate duration="4" media="s$Number$.m4s"/>
          <Representation id="v" bandwidth="10"/>
          </AdaptationSet></Period></MPD>"#;
        let m = parse_dash(mpd, "http://h/d/m.mpd").unwrap();
        assert_eq!(m.segments[0].uri, "http://h/d/cdn/s1.m4s");
        assert_eq!(m.segments.len(), 2);

        // XML attrs: an empty attribute name is dropped, the rest parse.
        let attrs = xml_attrs("=\"orphan\" a=\"1\"");
        assert_eq!(attrs, vec![("a".to_string(), "1".to_string())]);
    }

    #[test]
    fn hls_renditions_variants_and_sidx_truncation_edges() {
        // Only AUDIO renditions are collected; SUBTITLES and
        // CLOSED-CAPTIONS are noted by omission. The variant keeps
        // its AUDIO group / resolution / codecs.
        let master = "#EXTM3U\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"sub\",NAME=\"en\",URI=\"sub/en.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=CLOSED-CAPTIONS,GROUP-ID=\"cc\",NAME=\"cc\"\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"en\",URI=\"audio/en.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS=\"avc1,mp4a\",AUDIO=\"aud\"\n\
            low.m3u8\n";
        let pl = parse_hls(master, "http://h/v/master.m3u8").unwrap();
        assert_eq!(pl.audio_renditions, vec!["http://h/v/audio/en.m3u8"]);
        assert_eq!(pl.variants[0].audio_group.as_deref(), Some("aud"));
        assert_eq!(pl.variants[0].resolution.as_deref(), Some("640x360"));
        assert_eq!(pl.variants[0].codecs.as_deref(), Some("avc1,mp4a"));

        // EXT-X-MAP with BYTERANGE but no URI: range kept, no init URI.
        let pl = parse_hls(
            "#EXTM3U\n#EXT-X-MAP:BYTERANGE=\"100@50\"\n#EXTINF:1,\na.ts\n",
            "http://h/pl.m3u8",
        )
        .unwrap();
        assert!(pl.init_uri.is_none());
        assert_eq!(pl.init_byte_range, Some((50, 100)));

        // Cap below every variant picks the lowest-bandwidth one.
        let mk = |bw| HlsVariant {
            uri: "v.m3u8".into(),
            bandwidth: Some(bw),
            resolution: None,
            codecs: None,
            audio_group: None,
        };
        let variants = vec![mk(900), mk(500)];
        assert_eq!(
            pick_variant(&variants, Some(100)).unwrap().bandwidth,
            Some(500)
        );

        // sidx truncations: body shorter than the fixed header,
        // version-1 header cut short, reference list cut short.
        let mut short = 16u32.to_be_bytes().to_vec();
        short.extend_from_slice(b"sidx");
        short.extend_from_slice(&[0u8; 8]);
        let err = parse_sidx(&short, 99).unwrap_err();
        assert!(format!("{err:?}").contains("truncated header"), "{err:?}");

        let mut v1 = 32u32.to_be_bytes().to_vec();
        v1.extend_from_slice(b"sidx");
        v1.extend_from_slice(&[1u8; 24]); // version 1, body 24 < 32
        let err = parse_sidx(&v1, 99).unwrap_err();
        assert!(
            format!("{err:?}").contains("truncated version 1"),
            "{err:?}"
        );

        let mut refs = make_sidx_box(&[50]);
        refs[30..32].copy_from_slice(&2u16.to_be_bytes()); // count 2, one ref
        let err = parse_sidx(&refs, 99).unwrap_err();
        assert!(
            format!("{err:?}").contains("truncated reference list"),
            "{err:?}"
        );
    }

    #[test]
    fn hls_key_fetch_error_paths() {
        let opts = DownloadOptions::default();
        let playlist = b"#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k.bin\"\n#EXTINF:1,\na.ts\n";

        // Key 404: fetch_bytes retries 3 attempts, then HTTP error.
        let mut files = HashMap::new();
        files.insert("/pl.m3u8".into(), Resp::ok(playlist.to_vec()));
        files.insert("/a.ts".into(), Resp::ok(vec![0u8; 16]));
        let (base, hits) = serve(files);
        let err = download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("key404"),
            &opts,
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(
            matches!(err, EngineError::Http { status: 404, .. }),
            "{err:?}"
        );
        assert_eq!(hits.lock().unwrap()["/k.bin"], 3);

        // Key host unreachable (connection refused): also retried.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed.local_addr().unwrap().port();
        drop(closed);
        let pl = format!(
            "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"http://127.0.0.1:{closed_port}/k.bin\"\n\
             #EXTINF:1,\na.ts\n"
        );
        let mut files = HashMap::new();
        files.insert("/pl.m3u8".into(), Resp::ok(pl.into_bytes()));
        files.insert("/a.ts".into(), Resp::ok(vec![0u8; 16]));
        let (base, _) = serve(files);
        assert!(download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("keyrefused"),
            &opts,
            |_, _, _| {}
        )
        .is_err());

        // Key body truncated mid-chunk: read error, retried 3 times.
        let mut files = HashMap::new();
        files.insert("/pl.m3u8".into(), Resp::ok(playlist.to_vec()));
        files.insert(
            "/k.bin".into(),
            Resp {
                status: 200,
                body: Vec::new(),
                honor_range: true,
                raw: Some(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\
                      Connection: close\r\n\r\n10\r\nabc"
                        .to_vec(),
                ),
            },
        );
        files.insert("/a.ts".into(), Resp::ok(vec![0u8; 16]));
        let (base, hits) = serve(files);
        assert!(download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("keytrunc"),
            &opts,
            |_, _, _| {}
        )
        .is_err());
        assert_eq!(hits.lock().unwrap()["/k.bin"], 3);

        // Cancelled before the key fetch: no key request is made.
        let mut files = HashMap::new();
        files.insert("/pl.m3u8".into(), Resp::ok(playlist.to_vec()));
        files.insert("/k.bin".into(), Resp::ok(vec![1u8; 16]));
        files.insert("/a.ts".into(), Resp::ok(vec![0u8; 16]));
        let (base, hits) = serve(files);
        let opts = DownloadOptions {
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            ..DownloadOptions::default()
        };
        let result = download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("keycancel"),
            &opts,
            |_, _, _| {},
        );
        assert!(matches!(result, Err(EngineError::Cancelled)));
        assert!(!hits.lock().unwrap().contains_key("/k.bin"));

        // Oversized key resource (>64 MiB buffered cap) is refused
        // before the segment is fetched.
        let opts = DownloadOptions::default();
        let mut files = HashMap::new();
        files.insert("/pl.m3u8".into(), Resp::ok(playlist.to_vec()));
        files.insert("/k.bin".into(), Resp::ok(vec![0u8; 64 * 1024 * 1024 + 1]));
        files.insert("/a.ts".into(), Resp::ok(vec![0u8; 16]));
        let (base, hits) = serve(files);
        let err = download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("keybig"),
            &opts,
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(format!("{err:?}").contains("too large"), "{err:?}");
        assert!(!hits.lock().unwrap().contains_key("/a.ts"));
    }

    #[test]
    fn hls_segment_retry_cancel_and_explicit_iv_paths() {
        let opts = DownloadOptions::default();

        // Segment host unreachable: request error retried, then Err.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed.local_addr().unwrap().port();
        drop(closed);
        let pl = format!("#EXTM3U\n#EXTINF:1,\nhttp://127.0.0.1:{closed_port}/seg.ts\n");
        let mut files = HashMap::new();
        files.insert("/pl.m3u8".into(), Resp::ok(pl.into_bytes()));
        let (base, _) = serve(files);
        assert!(download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("segrefused"),
            &opts,
            |_, _, _| {}
        )
        .is_err());

        // Segment body truncated mid-chunk: partial bytes are rolled
        // back between attempts (file holds one attempt's prefix,
        // not three), 3 attempts total.
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXTINF:1,\nseg.ts\n".to_vec()),
        );
        files.insert(
            "/seg.ts".into(),
            Resp {
                status: 200,
                body: Vec::new(),
                honor_range: true,
                raw: Some(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\
                      Connection: close\r\n\r\n10\r\nabc"
                        .to_vec(),
                ),
            },
        );
        let (base, hits) = serve(files);
        let d = dest("segtrunc");
        assert!(download_hls(&format!("{base}/pl.m3u8"), &d, &opts, |_, _, _| {}).is_err());
        assert_eq!(hits.lock().unwrap()["/seg.ts"], 3);
        assert_eq!(std::fs::read(&d).unwrap(), b"abc");

        // Cancel raised from the progress callback mid-segment
        // (body larger than the 64 KiB read buffer).
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXTINF:1,\nbig.ts\n".to_vec()),
        );
        files.insert("/big.ts".into(), Resp::ok(vec![7u8; 256 * 1024]));
        let (base, _) = serve(files);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let opts = DownloadOptions {
            cancel: Arc::clone(&cancel),
            ..DownloadOptions::default()
        };
        let result = download_hls(
            &format!("{base}/pl.m3u8"),
            &dest("segcancel"),
            &opts,
            |_, _, _| {
                cancel.store(true, Ordering::Relaxed);
            },
        );
        assert!(matches!(result, Err(EngineError::Cancelled)));

        // Explicit-IV AES-128 download decrypts with the declared IV
        // (not the media-sequence IV).
        let opts = DownloadOptions::default();
        let key = [5u8; 16];
        let iv = [7u8; 16];
        let plain = b"explicit iv segment payload";
        let cipher = aes128_cbc_encrypt_padded(&key, &iv, plain);
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(
                b"#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:9\n\
                  #EXT-X-KEY:METHOD=AES-128,URI=\"k.bin\",IV=0x07070707070707070707070707070707\n\
                  #EXTINF:1,\na.ts\n"
                    .to_vec(),
            ),
        );
        files.insert("/k.bin".into(), Resp::ok(key.to_vec()));
        files.insert("/a.ts".into(), Resp::ok(cipher));
        let (base, _) = serve(files);
        let d = dest("explicitiv");
        download_hls(&format!("{base}/pl.m3u8"), &d, &opts, |_, _, _| {}).unwrap();
        assert_eq!(std::fs::read(&d).unwrap(), plain);

        // Init-only playlist (EXT-X-MAP, no media segments) succeeds
        // with just the init bytes.
        let mut files = HashMap::new();
        files.insert(
            "/pl.m3u8".into(),
            Resp::ok(b"#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXT-X-ENDLIST\n".to_vec()),
        );
        files.insert("/init.mp4".into(), Resp::ok(b"INIT".to_vec()));
        let (base, _) = serve(files);
        let d = dest("initonly");
        let out = download_hls(&format!("{base}/pl.m3u8"), &d, &opts, |_, _, _| {}).unwrap();
        assert_eq!(out.segments_used, 0);
        assert_eq!(std::fs::read(&d).unwrap(), b"INIT");
    }

    #[test]
    fn dash_segment_base_download_more_paths() {
        let opts = DownloadOptions::default();

        // sidx fetch where the server ignores Range and there is no
        // init section before the index (indexRange starts at 0):
        // the ranged fetch_bytes itself reports the ignored range.
        let sidx = make_sidx_box(&[4]);
        let index_end = sidx.len() - 1;
        let mpd = format!(
            r#"<MPD><Period><AdaptationSet>
            <Representation id="v" bandwidth="10"><BaseURL>movie.mp4</BaseURL>
            <SegmentBase indexRange="0-{index_end}"/>
            </Representation></AdaptationSet></Period></MPD>"#
        );
        let mut files = HashMap::new();
        files.insert("/m.mpd".into(), Resp::ok(mpd.into_bytes()));
        let mut movie = Resp::ok(vec![0u8; 300]);
        movie.honor_range = false;
        files.insert("/movie.mp4".into(), movie);
        let (base, hits) = serve(files);
        let err = download_dash(
            &format!("{base}/m.mpd"),
            &dest("sidxrange"),
            &opts,
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(format!("{err:?}").contains("ignored byte-range"), "{err:?}");
        assert_eq!(hits.lock().unwrap()["/movie.mp4"], 1);

        // SegmentBase without indexRange but with an Initialization
        // range: init range, then the open-ended media tail.
        let mpd = r#"<MPD><Period><AdaptationSet>
          <Representation id="v" bandwidth="10"><BaseURL>movie.mp4</BaseURL>
          <SegmentBase><Initialization range="0-3"/></SegmentBase>
          </Representation></AdaptationSet></Period></MPD>"#;
        let mut files = HashMap::new();
        files.insert("/m.mpd".into(), Resp::ok(mpd.as_bytes().to_vec()));
        files.insert("/movie.mp4".into(), Resp::ok(b"INITDATA".to_vec()));
        let (base, _) = serve(files);
        let d = dest("sbtail");
        let out = download_dash(&format!("{base}/m.mpd"), &d, &opts, |_, _, _| {}).unwrap();
        assert_eq!(out.segments_used, 1);
        assert_eq!(std::fs::read(&d).unwrap(), b"INITDATA");

        // Corrupt sidx box fetched successfully: parse error surfaces.
        let mpd = format!(
            r#"<MPD><Period><AdaptationSet>
            <Representation id="v" bandwidth="10"><BaseURL>movie.mp4</BaseURL>
            <SegmentBase indexRange="0-{index_end}"/>
            </Representation></AdaptationSet></Period></MPD>"#
        );
        let mut files = HashMap::new();
        files.insert("/m.mpd".into(), Resp::ok(mpd.into_bytes()));
        files.insert("/movie.mp4".into(), Resp::ok(vec![0u8; 300]));
        let (base, _) = serve(files);
        let err = download_dash(
            &format!("{base}/m.mpd"),
            &dest("sidxbad"),
            &opts,
            |_, _, _| {},
        )
        .unwrap_err();
        assert!(format!("{err:?}").contains("sidx"), "{err:?}");
    }
}

/// HLS download with the segmented-progress callback shape the UI
/// uses for direct downloads (segments stay empty for media).
pub fn download_hls_ex<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(ProgressInfo),
{
    download_hls(url, dest, opts, |downloaded, total, speed| {
        on_progress(ProgressInfo {
            downloaded,
            total,
            speed,
            segments: Vec::new(),
        })
    })
}

/// DASH download with the segmented-progress callback shape.
pub fn download_dash_ex<F>(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(ProgressInfo),
{
    download_dash(url, dest, opts, |downloaded, total, speed| {
        on_progress(ProgressInfo {
            downloaded,
            total,
            speed,
            segments: Vec::new(),
        })
    })
}
