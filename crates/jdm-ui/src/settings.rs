//! Pure UI settings model (no Win32): defaults, validation, key/value
//! (de)serialisation for the store, scheduler settings, registration
//! format checks, and the light/dark palettes. Kept cross-platform so
//! the logic is unit-tested on Linux; `win.rs` only binds controls.

use jdm_core::{Schedule, DEFAULT_CONNECTIONS, MAX_CONNECTIONS};

/// Colour palette as 0xRRGGBB values (DESIGN.md tokens: deep-green
/// accent, white/dark-grey surface, near-black/near-white text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub edit_bg: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub danger: u32,
    /// Table header strip (custom-drawn; native header stays white).
    pub header_bg: u32,
    /// Dim table grid lines (native gridlines are bright system colour).
    pub grid: u32,
    /// Custom menu strip background (native menu bar stays white).
    pub menu_bg: u32,
    /// Table/tree body (measured from owner references, see
    /// docs/jdm-ui-measurements-v0.6.2.md).
    pub body_bg: u32,
}

pub const LIGHT: Palette = Palette {
    bg: 0xF0F0F0,
    surface: 0xECEDEC, // light toolbar strip, owner reference
    edit_bg: 0xFFFFFF,
    text: 0x1A1A1A,
    muted: 0x5A5A5A,
    accent: 0x2E7FC2, // blue accent, demo variant 1
    danger: 0xC0392B,
    header_bg: 0xFFFFFF,
    grid: 0xF0F0F0,
    menu_bg: 0xFFFFFF,
    body_bg: 0xFFFFFF,
};

pub const DARK: Palette = Palette {
    bg: 0x202020,
    surface: 0x393939,
    edit_bg: 0x2B2B2B,
    text: 0xF2F2F2,
    muted: 0xB0B0B0,
    accent: 0x2FA85C,
    danger: 0xE57373,
    header_bg: 0x202020,
    // Measured: reference grid #555555 on #393939 body; v0.6.1 grid
    // #3A3A3A disappeared in the owner screenshot.
    grid: 0x555555,
    menu_bg: 0x202020,
    body_bg: 0x393939,
};

/// Five selectable theme variants (owner-approved demo variants,
/// 2026-12-29): same layout, different palette/accent.
pub const THEME_NAMES: [&str; 5] = [
    "Dark Blue",
    "Light Green",
    "Dark Purple",
    "Light Orange",
    "Dark Teal",
];

pub const DARK_BLUE: Palette = Palette {
    bg: 0x16202E,
    surface: 0x22344A,
    edit_bg: 0x1A2838,
    text: 0xF2F6FA,
    muted: 0xA9BCD2,
    accent: 0x4DA3FF,
    danger: 0xE57373,
    header_bg: 0x121C28,
    grid: 0x3D5875,
    menu_bg: 0x121C28,
    body_bg: 0x1E2E42,
};
pub const LIGHT_GREEN: Palette = Palette {
    bg: 0xF2F7F0,
    surface: 0xE4F0E2,
    edit_bg: 0xFFFFFF,
    text: 0x1A1A1A,
    muted: 0x5A6B5A,
    accent: 0x2FA85C,
    danger: 0xC0392B,
    header_bg: 0xFFFFFF,
    grid: 0xDCEBDA,
    menu_bg: 0xFFFFFF,
    body_bg: 0xFFFFFF,
};
pub const DARK_PURPLE: Palette = Palette {
    bg: 0x221A2E,
    surface: 0x352A47,
    edit_bg: 0x2A2038,
    text: 0xF5F0FA,
    muted: 0xBBA9D2,
    accent: 0xB07FE8,
    danger: 0xE57373,
    header_bg: 0x1B1426,
    grid: 0x54456E,
    menu_bg: 0x1B1426,
    body_bg: 0x2C213D,
};

pub const LIGHT_ORANGE: Palette = Palette {
    bg: 0xF7F2EC,
    surface: 0xF3E6D8,
    edit_bg: 0xFFFFFF,
    text: 0x1A1A1A,
    muted: 0x6B5A4A,
    accent: 0xE8762D,
    danger: 0xC0392B,
    header_bg: 0xFFFFFF,
    grid: 0xF0E2D2,
    menu_bg: 0xFFFFFF,
    body_bg: 0xFFFFFF,
};
pub const DARK_TEAL: Palette = Palette {
    bg: 0x12262B,
    surface: 0x1E3A40,
    edit_bg: 0x183036,
    text: 0xF0FAFA,
    muted: 0xA9CBD2,
    accent: 0x1B9AAA,
    danger: 0xE57373,
    header_bg: 0x0E1E22,
    grid: 0x35616B,
    menu_bg: 0x0E1E22,
    body_bg: 0x1A333A,
};

impl Palette {
    pub fn for_theme(theme: u32) -> Self {
        match theme {
            1 => LIGHT_GREEN,
            2 => DARK_PURPLE,
            3 => LIGHT_ORANGE,
            4 => DARK_TEAL,
            _ => DARK_BLUE,
        }
    }
    pub fn theme_is_dark(theme: u32) -> bool {
        matches!(theme, 0 | 2 | 4)
    }
    pub fn for_dark(dark: bool) -> Self {
        if dark {
            DARK
        } else {
            LIGHT
        }
    }
    /// Win32 COLORREF layout (0x00BBGGRR) for an 0xRRGGBB token.
    pub fn colorref(rgb: u32) -> u32 {
        let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
        r | (g << 8) | (b << 16)
    }
    /// Direct2D float colour (r, g, b, a) for an 0xRRGGBB token.
    pub fn rgba_f32(rgb: u32) -> (f32, f32, f32, f32) {
        (
            ((rgb >> 16) & 0xFF) as f32 / 255.0,
            ((rgb >> 8) & 0xFF) as f32 / 255.0,
            (rgb & 0xFF) as f32 / 255.0,
            1.0,
        )
    }
}

/// Everything the Options dialog edits. Persisted as `ui.*` keys in the
/// store settings table; unknown/missing keys fall back to defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct UiSettings {
    // General
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub confirm_delete: bool,
    pub play_sounds: bool,
    pub capture_clipboard: bool,
    // Downloads
    pub connections: u32,
    pub speed_limit_kbps: u32, // 0 = unlimited (passed to engine speed_limit_bps)
    pub retry_count: u32,
    pub timeout_secs: u32,
    pub download_folder: String, // empty = Downloads\JDM default
    pub file_types: String,
    pub excluded_types: String,
    // Connection / Proxy
    pub proxy_mode: u32, // 0 none, 1 system, 2 manual
    pub proxy_host: String,
    pub proxy_port: u32,
    pub user_agent: String,
    pub connection_type: u32, // 0 LAN/broadband, 1 metered, 2 dial-up/VPN
    // Browser integration (persisted; extension wiring is its own unit)
    pub capture_safari: bool,
    pub capture_chrome: bool,
    pub capture_ie: bool,
    pub capture_edge: bool,
    pub capture_edge_legacy: bool,
    pub capture_firefox: bool,
    pub capture_opera: bool,
    /// Extra browsers added from Configuration > General, separated
    /// by ';'. Only checked entries are kept.
    pub custom_browsers: String,
    pub advanced_browser_integration: bool,
    pub browser_context_menu: bool,
    pub browser_download_panel: bool,
    // Notifications / Appearance / Advanced
    pub toast_on_complete: bool,
    pub toast_on_error: bool,
    pub dark_mode: bool,
    /// Selected theme variant 0..=4 (see THEME_NAMES); dark_mode is
    /// kept in sync for the Options toggle.
    pub theme: u32,
    pub language: String,
    pub check_updates: bool,
    pub show_tips: bool,
    // Phase 4 (#71 sounds, #75 hotkeys, #77 video, #89 timed limit).
    // Edited via their catalog dialogs, not the Options tabs yet;
    // read_options preserves them.
    pub sound_on_complete: bool,
    pub sound_on_error: bool,
    pub hotkey_add: String, // one letter, used as Ctrl+<letter>
    pub hotkey_delete: bool,
    pub video_capture: bool,
    pub video_min_mb: u32,
    pub video_formats: String,
    pub timed_limit_enabled: bool,
    pub timed_limit_start: u16, // minute of day
    pub timed_limit_stop: u16,
    pub timed_limit_kbps: u32,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            start_with_windows: false,
            minimize_to_tray: true,
            close_to_tray: false,
            confirm_delete: true,
            play_sounds: false,
            capture_clipboard: true,
            connections: DEFAULT_CONNECTIONS,
            speed_limit_kbps: 0,
            retry_count: 5,
            timeout_secs: 30,
            download_folder: String::new(),
            file_types: "zip rar 7z exe msi pdf mp3 mp4 mkv iso".into(),
            excluded_types: String::new(),
            proxy_mode: 0,
            proxy_host: String::new(),
            proxy_port: 8080,
            user_agent: String::new(),
            connection_type: 0,
            capture_safari: true,
            capture_chrome: true,
            capture_ie: true,
            capture_edge: true,
            capture_edge_legacy: true,
            capture_firefox: true,
            capture_opera: true,
            custom_browsers: String::new(),
            advanced_browser_integration: true,
            browser_context_menu: true,
            browser_download_panel: true,
            toast_on_complete: true,
            toast_on_error: true,
            dark_mode: true, // dark default, matches owner reference
            theme: 0,
            language: "English".into(),
            check_updates: true,
            show_tips: true,
            sound_on_complete: true,
            sound_on_error: true,
            hotkey_add: "N".into(),
            hotkey_delete: true,
            video_capture: true,
            video_min_mb: 1,
            video_formats: "mp4 mkv webm mov".into(),
            timed_limit_enabled: false,
            timed_limit_start: 23 * 60,
            timed_limit_stop: 6 * 60,
            timed_limit_kbps: 256,
        }
    }
}

impl UiSettings {
    /// Clamp every numeric field into its supported range.
    pub fn sanitized(mut self) -> Self {
        self.connections = self.connections.clamp(1, MAX_CONNECTIONS);
        self.speed_limit_kbps = self.speed_limit_kbps.min(1_000_000);
        self.retry_count = self.retry_count.min(100);
        self.timeout_secs = self.timeout_secs.clamp(1, 3600);
        self.theme = self.theme.min(4);
        self.dark_mode = Palette::theme_is_dark(self.theme);
        self.proxy_mode = self.proxy_mode.min(2);
        self.connection_type = self.connection_type.min(2);
        self.proxy_port = self.proxy_port.clamp(1, 65535);
        self.custom_browsers = self
            .custom_browsers
            .split(';')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .take(32)
            .collect::<Vec<_>>()
            .join(";");
        let hotkey = self.hotkey_add.trim().to_ascii_uppercase();
        self.hotkey_add = if hotkey.len() == 1
            && hotkey
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            hotkey
        } else {
            "N".into()
        };
        self.video_min_mb = self.video_min_mb.min(100_000);
        self.timed_limit_start %= 1440;
        self.timed_limit_stop %= 1440;
        self.timed_limit_kbps = self.timed_limit_kbps.min(1_000_000);
        self
    }

    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        let b = |v: bool| if v { "1".into() } else { "0".into() };
        vec![
            ("ui.start_with_windows", b(self.start_with_windows)),
            ("ui.minimize_to_tray", b(self.minimize_to_tray)),
            ("ui.close_to_tray", b(self.close_to_tray)),
            ("ui.confirm_delete", b(self.confirm_delete)),
            ("ui.play_sounds", b(self.play_sounds)),
            ("ui.capture_clipboard", b(self.capture_clipboard)),
            ("ui.connections", self.connections.to_string()),
            ("ui.speed_limit_kbps", self.speed_limit_kbps.to_string()),
            ("ui.retry_count", self.retry_count.to_string()),
            ("ui.timeout_secs", self.timeout_secs.to_string()),
            ("ui.download_folder", self.download_folder.clone()),
            ("ui.file_types", self.file_types.clone()),
            ("ui.excluded_types", self.excluded_types.clone()),
            ("ui.proxy_mode", self.proxy_mode.to_string()),
            ("ui.proxy_host", self.proxy_host.clone()),
            ("ui.proxy_port", self.proxy_port.to_string()),
            ("ui.user_agent", self.user_agent.clone()),
            ("ui.connection_type", self.connection_type.to_string()),
            ("ui.capture_safari", b(self.capture_safari)),
            ("ui.capture_chrome", b(self.capture_chrome)),
            ("ui.capture_ie", b(self.capture_ie)),
            ("ui.capture_edge", b(self.capture_edge)),
            ("ui.capture_edge_legacy", b(self.capture_edge_legacy)),
            ("ui.capture_firefox", b(self.capture_firefox)),
            ("ui.capture_opera", b(self.capture_opera)),
            ("ui.custom_browsers", self.custom_browsers.clone()),
            (
                "ui.advanced_browser_integration",
                b(self.advanced_browser_integration),
            ),
            ("ui.browser_context_menu", b(self.browser_context_menu)),
            ("ui.browser_download_panel", b(self.browser_download_panel)),
            ("ui.toast_on_complete", b(self.toast_on_complete)),
            ("ui.toast_on_error", b(self.toast_on_error)),
            ("ui.dark_mode", b(self.dark_mode)),
            ("ui.theme", self.theme.to_string()),
            ("ui.language", self.language.clone()),
            ("ui.check_updates", b(self.check_updates)),
            ("ui.show_tips", b(self.show_tips)),
            ("ui.sound_on_complete", b(self.sound_on_complete)),
            ("ui.sound_on_error", b(self.sound_on_error)),
            ("ui.hotkey_add", self.hotkey_add.clone()),
            ("ui.hotkey_delete", b(self.hotkey_delete)),
            ("ui.video_capture", b(self.video_capture)),
            ("ui.video_min_mb", self.video_min_mb.to_string()),
            ("ui.video_formats", self.video_formats.clone()),
            ("ui.timed_limit_enabled", b(self.timed_limit_enabled)),
            ("ui.timed_limit_start", self.timed_limit_start.to_string()),
            ("ui.timed_limit_stop", self.timed_limit_stop.to_string()),
            ("ui.timed_limit_kbps", self.timed_limit_kbps.to_string()),
        ]
    }

    pub fn from_lookup<F: Fn(&str) -> Option<String>>(get: F) -> Self {
        let d = Self::default();
        let b = |k: &str, dv: bool| match get(k).as_deref() {
            Some("1") => true,
            Some("0") => false,
            _ => dv,
        };
        let n = |k: &str, dv: u32| get(k).and_then(|v| v.parse().ok()).unwrap_or(dv);
        let s = |k: &str, dv: &str| get(k).unwrap_or_else(|| dv.to_string());
        Self {
            start_with_windows: b("ui.start_with_windows", d.start_with_windows),
            minimize_to_tray: b("ui.minimize_to_tray", d.minimize_to_tray),
            close_to_tray: b("ui.close_to_tray", d.close_to_tray),
            confirm_delete: b("ui.confirm_delete", d.confirm_delete),
            play_sounds: b("ui.play_sounds", d.play_sounds),
            capture_clipboard: b("ui.capture_clipboard", d.capture_clipboard),
            connections: n("ui.connections", d.connections),
            speed_limit_kbps: n("ui.speed_limit_kbps", d.speed_limit_kbps),
            retry_count: n("ui.retry_count", d.retry_count),
            timeout_secs: n("ui.timeout_secs", d.timeout_secs),
            download_folder: s("ui.download_folder", &d.download_folder),
            file_types: s("ui.file_types", &d.file_types),
            excluded_types: s("ui.excluded_types", &d.excluded_types),
            proxy_mode: n("ui.proxy_mode", d.proxy_mode),
            proxy_host: s("ui.proxy_host", &d.proxy_host),
            proxy_port: n("ui.proxy_port", d.proxy_port),
            user_agent: s("ui.user_agent", &d.user_agent),
            connection_type: n("ui.connection_type", d.connection_type),
            capture_safari: b("ui.capture_safari", d.capture_safari),
            capture_chrome: b("ui.capture_chrome", d.capture_chrome),
            capture_ie: b("ui.capture_ie", d.capture_ie),
            capture_edge: b("ui.capture_edge", d.capture_edge),
            capture_edge_legacy: b("ui.capture_edge_legacy", d.capture_edge_legacy),
            capture_firefox: b("ui.capture_firefox", d.capture_firefox),
            capture_opera: b("ui.capture_opera", d.capture_opera),
            custom_browsers: s("ui.custom_browsers", &d.custom_browsers),
            advanced_browser_integration: b(
                "ui.advanced_browser_integration",
                d.advanced_browser_integration,
            ),
            browser_context_menu: b("ui.browser_context_menu", d.browser_context_menu),
            browser_download_panel: b("ui.browser_download_panel", d.browser_download_panel),
            toast_on_complete: b("ui.toast_on_complete", d.toast_on_complete),
            toast_on_error: b("ui.toast_on_error", d.toast_on_error),
            dark_mode: b("ui.dark_mode", d.dark_mode),
            theme: n(
                "ui.theme",
                if b("ui.dark_mode", d.dark_mode) { 0 } else { 1 },
            ),
            language: s("ui.language", &d.language),
            check_updates: b("ui.check_updates", d.check_updates),
            show_tips: b("ui.show_tips", d.show_tips),
            sound_on_complete: b("ui.sound_on_complete", d.sound_on_complete),
            sound_on_error: b("ui.sound_on_error", d.sound_on_error),
            hotkey_add: s("ui.hotkey_add", &d.hotkey_add),
            hotkey_delete: b("ui.hotkey_delete", d.hotkey_delete),
            video_capture: b("ui.video_capture", d.video_capture),
            video_min_mb: n("ui.video_min_mb", d.video_min_mb),
            video_formats: s("ui.video_formats", &d.video_formats),
            timed_limit_enabled: b("ui.timed_limit_enabled", d.timed_limit_enabled),
            timed_limit_start: n("ui.timed_limit_start", u32::from(d.timed_limit_start)) as u16,
            timed_limit_stop: n("ui.timed_limit_stop", u32::from(d.timed_limit_stop)) as u16,
            timed_limit_kbps: n("ui.timed_limit_kbps", d.timed_limit_kbps),
        }
        .sanitized()
    }
}

/// Scheduler dialog model. `days_mask` bit0=Sunday .. bit6=Saturday,
/// matching `jdm_core::Schedule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedulerSettings {
    pub enabled: bool,
    pub start_minute: u16,
    pub stop_minute: Option<u16>,
    pub days_mask: u8,
    pub max_parallel: u32,
    /// Honoured when the queue drains, but only through the
    /// cancellable countdown dialog (#51) — never silently.
    pub shutdown_after_queue: bool,
}

impl Default for SchedulerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            start_minute: 2 * 60,
            stop_minute: Some(6 * 60),
            days_mask: 0x7F,
            max_parallel: 3,
            shutdown_after_queue: false,
        }
    }
}

impl SchedulerSettings {
    pub fn sanitized(mut self) -> Self {
        self.start_minute %= 1440;
        self.stop_minute = self.stop_minute.map(|m| m % 1440);
        self.days_mask &= 0x7F;
        self.max_parallel = self.max_parallel.clamp(1, 32);
        self
    }
    pub fn schedule(&self) -> Schedule {
        Schedule {
            start_minute_of_day: self.start_minute,
            stop_minute_of_day: self.stop_minute,
            days_mask: self.days_mask,
        }
    }
    /// Should the queue be running at this local time?
    pub fn is_active(&self, weekday_sunday0: u8, minute_of_day: u16) -> bool {
        self.enabled && self.schedule().is_active(weekday_sunday0, minute_of_day)
    }
    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("sched.enabled", (self.enabled as u8).to_string()),
            ("sched.start_minute", self.start_minute.to_string()),
            (
                "sched.stop_minute",
                self.stop_minute.map(|m| m.to_string()).unwrap_or_default(),
            ),
            ("sched.days_mask", self.days_mask.to_string()),
            ("sched.max_parallel", self.max_parallel.to_string()),
            (
                "sched.shutdown_after",
                (self.shutdown_after_queue as u8).to_string(),
            ),
        ]
    }
    pub fn from_lookup<F: Fn(&str) -> Option<String>>(get: F) -> Self {
        let d = Self::default();
        Self {
            enabled: get("sched.enabled").as_deref() == Some("1"),
            start_minute: get("sched.start_minute")
                .and_then(|v| v.parse().ok())
                .unwrap_or(d.start_minute),
            stop_minute: match get("sched.stop_minute") {
                Some(v) if !v.is_empty() => v.parse().ok().or(d.stop_minute),
                Some(_) => None,
                None => d.stop_minute,
            },
            days_mask: get("sched.days_mask")
                .and_then(|v| v.parse().ok())
                .unwrap_or(d.days_mask),
            max_parallel: get("sched.max_parallel")
                .and_then(|v| v.parse().ok())
                .unwrap_or(d.max_parallel),
            shutdown_after_queue: get("sched.shutdown_after").as_deref() == Some("1"),
        }
        .sanitized()
    }
}

/// "HH:MM" (24-hour) -> minute of day. Accepts "2:05" too.
pub fn parse_time_hhmm(text: &str) -> Option<u16> {
    let (h, m) = text.trim().split_once(':')?;
    let h: u16 = h.trim().parse().ok()?;
    let m: u16 = m.trim().parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some(h * 60 + m)
}

pub fn format_time_hhmm(minute_of_day: u16) -> String {
    format!("{:02}:{:02}", (minute_of_day / 60) % 24, minute_of_day % 60)
}

/// Registration form (our own flow: First name, Last name, Email,
/// Serial key). This validates *format only*; verifying a key against
/// JDM's own licensing algorithm is the licensing unit, not the UI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegistrationForm {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub serial: String,
}

impl RegistrationForm {
    /// Human-readable problems; empty means the form is well-formed.
    pub fn validate(&self) -> Vec<&'static str> {
        let mut problems = Vec::new();
        if self.first_name.trim().is_empty() {
            problems.push("First name is required.");
        }
        if self.last_name.trim().is_empty() {
            problems.push("Last name is required.");
        }
        if !valid_email(&self.email) {
            problems.push("Email address looks invalid.");
        }
        if !valid_serial_format(&self.serial) {
            problems.push("Serial key must look like XXXX-XXXX-XXXX-XXXX.");
        }
        problems
    }
    /// Non-reversible fingerprint so the full serial is never stored.
    pub fn serial_fingerprint(&self) -> String {
        let normalized: String = self
            .serial
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        // FNV-1a 64-bit; an identifier, not a security mechanism.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in normalized.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{hash:016x}")
    }
}

pub fn valid_email(email: &str) -> bool {
    let email = email.trim();
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !local.contains(char::is_whitespace)
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains(char::is_whitespace)
        && domain.split('.').all(|part| !part.is_empty())
}

/// Our serial shape: four groups of four letters/digits, dash separated.
pub fn valid_serial_format(serial: &str) -> bool {
    let groups: Vec<&str> = serial.trim().split('-').collect();
    groups.len() == 4
        && groups
            .iter()
            .all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn settings_round_trip_through_pairs() {
        let mut s = UiSettings {
            dark_mode: true,
            theme: 4,
            connections: 16,
            proxy_mode: 2,
            proxy_host: "127.0.0.1".into(),
            download_folder: "D:\\Downloads".into(),
            capture_safari: false,
            capture_opera: false,
            custom_browsers: "Brave; Vivaldi".into(),
            browser_download_panel: false,
            ..Default::default()
        };
        s = s.sanitized();
        let map: HashMap<String, String> = s
            .to_pairs()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        let back = UiSettings::from_lookup(|k| map.get(k).cloned());
        assert_eq!(s, back);
    }

    #[test]
    fn settings_clamp_and_defaults() {
        let s = UiSettings::from_lookup(|k| match k {
            "ui.connections" => Some("999".into()),
            "ui.proxy_port" => Some("70000".into()),
            "ui.dark_mode" => Some("junk".into()),
            _ => None,
        });
        assert_eq!(s.connections, MAX_CONNECTIONS);
        assert_eq!(s.proxy_port, 65535);
        assert!(s.dark_mode); // junk falls back to dark default
        assert_eq!(s.retry_count, UiSettings::default().retry_count);
    }

    #[test]
    fn scheduler_round_trip_and_active_window() {
        let sched = SchedulerSettings {
            enabled: true,
            start_minute: 23 * 60,
            stop_minute: Some(60),
            days_mask: 0b000_0010, // Monday only
            max_parallel: 99,
            shutdown_after_queue: true,
        }
        .sanitized();
        assert_eq!(sched.max_parallel, 32);
        let map: HashMap<String, String> = sched
            .to_pairs()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        assert_eq!(
            sched,
            SchedulerSettings::from_lookup(|k| map.get(k).cloned())
        );
        assert!(sched.is_active(1, 23 * 60 + 30)); // Mon 23:30, wraps midnight
        assert!(sched.is_active(1, 30)); // Mon 00:30 still inside wrap
        assert!(!sched.is_active(2, 23 * 60 + 30)); // Tuesday not selected
        assert!(!sched.is_active(1, 12 * 60));
        let off = SchedulerSettings {
            enabled: false,
            ..sched
        };
        assert!(!off.is_active(1, 23 * 60 + 30));
    }

    #[test]
    fn time_parse_and_format() {
        assert_eq!(parse_time_hhmm("02:05"), Some(125));
        assert_eq!(parse_time_hhmm("2:5"), Some(125));
        assert_eq!(parse_time_hhmm("24:00"), None);
        assert_eq!(parse_time_hhmm("12:60"), None);
        assert_eq!(parse_time_hhmm("noon"), None);
        assert_eq!(format_time_hhmm(125), "02:05");
        assert_eq!(format_time_hhmm(0), "00:00");
    }

    #[test]
    fn registration_validation_and_fingerprint() {
        let ok = RegistrationForm {
            first_name: "Jubayer".into(),
            last_name: "Hossain".into(),
            email: "jubayer@example.com".into(),
            serial: "AB12-CD34-EF56-GH78".into(),
        };
        assert!(ok.validate().is_empty());
        let fp = ok.serial_fingerprint();
        assert_eq!(fp.len(), 16);
        assert!(!fp.contains("AB12"));
        let bad = RegistrationForm {
            email: "not-an-email".into(),
            serial: "short".into(),
            ..Default::default()
        };
        assert_eq!(bad.validate().len(), 4);
        assert!(!valid_email("a@b"));
        assert!(!valid_email("a b@c.d"));
        assert!(valid_serial_format("abcd-1234-WXYZ-9999"));
        assert!(!valid_serial_format("ABCD1234WXYZ9999"));
    }

    #[test]
    fn palette_conversions() {
        assert_eq!(Palette::colorref(0x1B7A43), 0x437A1B);
        let (r, g, b, a) = Palette::rgba_f32(0xFF8000);
        assert!((r - 1.0).abs() < 0.01 && (g - 0.502).abs() < 0.01 && b == 0.0 && a == 1.0);
        assert_eq!(Palette::for_theme(0), DARK_BLUE);
        assert_eq!(Palette::for_theme(1), LIGHT_GREEN);
        assert_eq!(Palette::for_theme(2), DARK_PURPLE);
        assert_eq!(Palette::for_theme(3), LIGHT_ORANGE);
        assert_eq!(Palette::for_theme(4), DARK_TEAL);
        assert_eq!(Palette::for_theme(99), DARK_BLUE);
        // Demo variant accents (blue/green/purple/orange/teal) recolour
        // the thin-outline toolbar icons; keep in sync with
        // scripts/render-icons.py THEME_ACCENTS.
        assert_eq!(
            (0..5)
                .map(|t| Palette::for_theme(t).accent)
                .collect::<Vec<_>>(),
            vec![0x4DA3FF, 0x2FA85C, 0xB07FE8, 0xE8762D, 0x1B9AAA]
        );
        assert!(
            Palette::theme_is_dark(0) && Palette::theme_is_dark(2) && Palette::theme_is_dark(4)
        );
        assert!(!Palette::theme_is_dark(1) && !Palette::theme_is_dark(3));
        assert_eq!(THEME_NAMES.len(), 5);
        assert_eq!(Palette::for_dark(true), DARK);
        assert_eq!(Palette::for_dark(false), LIGHT);
        // Owner screenshot v0.6.0: dark header/menu must not be white,
        // grid must be dimmer than the text; light stays light.
        const {
            assert!(DARK.header_bg < 0x404040 && DARK.menu_bg < 0x404040);
            assert!(DARK.grid < 0x606060);
            assert!(LIGHT.header_bg > 0xE0E0E0 && LIGHT.menu_bg > 0xE0E0E0);
        }
    }
}
