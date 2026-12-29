//! Real, minimal component API shipped under the install-layout DLL names.
//! Every DLL copy exports this same tested surface (category/file-type,
//! URL/media detection, proxy/schedule/version helpers, COM registration
//! stubs that honestly report no in-proc server) so no file is an empty
//! placeholder. The main app remains the full implementation.

use std::ffi::{c_char, CStr};
use std::sync::atomic::{AtomicI32, Ordering};

static LOCK_COUNT: AtomicI32 = AtomicI32::new(0);

pub fn category_for(name: &str) -> &'static str {
    jdm_core::category_for_filename(name)
}

pub fn is_downloadable(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    (u.starts_with("http://") || u.starts_with("https://") || u.starts_with("ftp://"))
        && u.len() > 10
        && !u.contains(char::is_whitespace)
}

pub fn is_media_url(url: &str) -> bool {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    [
        ".mp4", ".mkv", ".webm", ".mp3", ".m3u8", ".mpd", ".ts", ".m4s",
    ]
    .iter()
    .any(|e| path.ends_with(e))
}

pub fn extract_links(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(i) = rest.find("href=") {
        rest = &rest[i + 5..];
        let rest2 = rest.trim_start_matches(['"', '\'']);
        let end = rest2.find(['"', '\'', ' ', '>']).unwrap_or(rest2.len());
        let link = &rest2[..end];
        if is_downloadable(link) && !out.iter().any(|x: &String| x == link) {
            out.push(link.to_string());
        }
        rest = &rest2[end.min(rest2.len())..];
    }
    out
}

pub fn parse_proxy(spec: &str) -> Option<(String, u16)> {
    let s = spec
        .trim()
        .trim_start_matches("socks5://")
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    let (host, port) = s.rsplit_once(':')?;
    if host.is_empty() {
        return None;
    }
    Some((host.to_string(), port.parse().ok()?))
}

pub fn version_newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| {
        v.trim_start_matches('v')
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    parse(candidate) > parse(current)
}

pub fn fnv1a(data: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in data {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn next_daily_delay_secs(now_secs_of_day: u32, target_secs_of_day: u32) -> u32 {
    (target_secs_of_day + 86_400 - now_secs_of_day % 86_400) % 86_400
}

unsafe fn cstr<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        None
    } else {
        unsafe { CStr::from_ptr(p) }.to_str().ok()
    }
}

#[no_mangle]
pub extern "C" fn JdmComponentVersion() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}
#[no_mangle]
pub extern "C" fn JdmComponentAbiVersion() -> i32 {
    1
}
/// # Safety
/// Pointer must be null or a valid NUL-terminated C string / buffer.
#[no_mangle]
pub unsafe extern "C" fn JdmIsDownloadableUrl(url: *const c_char) -> i32 {
    unsafe { cstr(url) }.map_or(0, |u| i32::from(is_downloadable(u)))
}
/// # Safety
/// Pointer must be null or a valid NUL-terminated C string / buffer.
#[no_mangle]
pub unsafe extern "C" fn JdmIsMediaUrl(url: *const c_char) -> i32 {
    unsafe { cstr(url) }.map_or(0, |u| i32::from(is_media_url(u)))
}
/// # Safety
/// Pointer must be null or a valid NUL-terminated C string / buffer.
#[no_mangle]
pub unsafe extern "C" fn JdmCategoryCode(name: *const c_char) -> i32 {
    match unsafe { cstr(name) }.map(category_for) {
        Some("Compressed") => 2,
        Some("Documents") => 3,
        Some("Music") => 4,
        Some("Programs") => 5,
        Some("Video") => 6,
        _ => 1,
    }
}
/// # Safety
/// Pointer must be null or a valid NUL-terminated C string / buffer.
#[no_mangle]
pub unsafe extern "C" fn JdmFnv1a(data: *const u8, len: usize) -> u64 {
    if data.is_null() {
        0
    } else {
        fnv1a(unsafe { std::slice::from_raw_parts(data, len) })
    }
}
#[no_mangle]
pub extern "C" fn JdmNextDailyDelaySecs(now: u32, target: u32) -> u32 {
    next_daily_delay_secs(now, target)
}
// COM in-proc server surface: honestly no class factory in these helpers.
#[no_mangle]
pub extern "C" fn DllCanUnloadNow() -> i32 {
    i32::from(LOCK_COUNT.load(Ordering::SeqCst) != 0)
}
#[no_mangle]
pub extern "C" fn DllRegisterServer() -> i32 {
    0
}
#[no_mangle]
pub extern "C" fn DllUnregisterServer() -> i32 {
    0
}
#[no_mangle]
pub extern "C" fn DllGetClassObject(_a: *const u8, _b: *const u8, _c: *mut *mut u8) -> i32 {
    -2_147_221_361 // CLASS_E_CLASSNOTAVAILABLE (0x80040111)
}
#[no_mangle]
pub extern "C" fn DllLockServer(lock: i32) -> i32 {
    if lock != 0 {
        LOCK_COUNT.fetch_add(1, Ordering::SeqCst);
    } else {
        LOCK_COUNT.fetch_sub(1, Ordering::SeqCst);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers_work() {
        assert_eq!(category_for("a.mp4"), "Video");
        assert!(is_downloadable("https://example.com/a.zip"));
        assert!(!is_downloadable("javascript:alert(1)"));
        assert!(is_media_url("https://x.test/v.m3u8?t=1"));
        assert_eq!(
            extract_links("<a href=\"https://a.test/f.zip\">x</a>").len(),
            1
        );
        assert_eq!(
            parse_proxy("socks5://127.0.0.1:1080"),
            Some(("127.0.0.1".into(), 1080))
        );
        assert!(version_newer("0.6.6", "0.6.5"));
        assert_eq!(next_daily_delay_secs(3600, 7200), 3600);
        assert_ne!(fnv1a(b"jdm"), 0);
    }
}
