//! Native Win32 main window for JDM (own clean-room code).
//! Menu + toolbar buttons + category list (left) + download ListView
//! table (right) + status bar + tray icon/menu. Add URL dialog starts
//! a real engine download on a worker thread; a 500 ms timer refreshes
//! progress, checks the scheduler window, and posts tray balloons.
//! Phase 2 dialogs live in `dialogs.rs`; settings logic in
//! `crate::settings`. Main table/list are native controls (GDI/comctl,
//! recoloured for dark mode); Direct2D draws the Progress bar.

mod dialogs;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};

use jdm_core::{format_eta, format_size, format_speed, DownloadItem, DownloadStatus};
use jdm_store::Store;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, BeginPaint, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection,
    CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetStockObject, InvalidateRect, LineTo, MoveToEx, Polygon, ReleaseDC, SelectObject, SetBkColor,
    SetBkMode, SetTextColor, UpdateWindow, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, COLOR_BTNFACE, DEFAULT_GUI_FONT, DIB_RGB_COLORS, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBITMAP, HBRUSH, HDC, PAINTSTRUCT,
    PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Controls::{
    ImageList_Add, ImageList_Create, ImageList_Destroy, InitCommonControlsEx, SetWindowTheme,
    HIMAGELIST, ICC_LISTVIEW_CLASSES, ICC_TAB_CLASSES, ILC_COLOR32, INITCOMMONCONTROLSEX,
    LVCFMT_LEFT, LVCOLUMNW, LVITEMW, LVM_DELETEALLITEMS, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW,
    LVM_INSERTITEMW, LVM_SETBKCOLOR, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMTEXTW,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVNI_SELECTED, LVS_EX_FULLROWSELECT, LVS_REPORT,
    LVS_SHOWSELALWAYS, NMHDR, NM_DBLCLK, SB_SETBKCOLOR, SB_SETTEXTW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, SetFocus, VK_CONTROL, VK_DELETE,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::catalog::{self, GenericField};
use crate::dialog_logic::{self, MoveDir, QueueDrainTracker, SortSpec, StatusFilter};
use crate::engine_adapter::{Credentials, EngineAdapterOptions};
use crate::props::{
    category_for_file, CategoryProperties, QueueCompleteAction, QueueProperties,
    CATEGORY_NAMES as PROP_CATEGORIES,
};
use crate::settings::{Palette, SchedulerSettings, UiSettings, THEME_NAMES};

pub(crate) const ID_ADD: usize = 101;
pub(crate) const ID_RESUME: usize = 102;
pub(crate) const ID_STOP: usize = 103;
pub(crate) const ID_STOP_ALL: usize = 104;
pub(crate) const ID_DELETE: usize = 105;
pub(crate) const ID_SCHEDULER: usize = 106;
pub(crate) const ID_GRABBER: usize = 107;
pub(crate) const ID_OPTIONS: usize = 108;
pub(crate) const ID_EXIT: usize = 109;
pub(crate) const ID_ABOUT: usize = 110;
pub(crate) const ID_REGISTRATION: usize = 111;
pub(crate) const ID_DARK_MODE: usize = 112;
pub(crate) const ID_PROGRESS: usize = 113;
pub(crate) const ID_RESUME_ALL: usize = 114;
pub(crate) const ID_TRAY_SHOW: usize = 115;
pub(crate) const ID_QUEUE_PROPS: usize = 116;
pub(crate) const ID_CATEGORY_PROPS: usize = 117;
pub(crate) const ID_PROPERTIES: usize = 118;
pub(crate) const ID_CLEAR_COMPLETED: usize = 119;
pub(crate) const ID_TIPS: usize = 120;
// Phase 4 menu commands (catalog dialogs).
pub(crate) const ID_ADD_ADVANCED: usize = 121;
pub(crate) const ID_ADD_BATCH: usize = 122;
pub(crate) const ID_IMPORT_LIST: usize = 123;
pub(crate) const ID_EXPORT_IMPORT: usize = 124;
pub(crate) const ID_MOVE_DOWNLOAD: usize = 125;
pub(crate) const ID_CATEGORY_PICKER: usize = 126;
pub(crate) const ID_START_LATER: usize = 127;
pub(crate) const ID_SESSION_REFRESH: usize = 128;
pub(crate) const ID_SEGMENT_DETAIL: usize = 129;
pub(crate) const ID_SPEED_LIMIT: usize = 130;
pub(crate) const ID_COMPLETE_ACTIONS: usize = 131;
pub(crate) const ID_NEW_CATEGORY: usize = 132;
pub(crate) const ID_RENAME_CATEGORY: usize = 133;
pub(crate) const ID_NEW_QUEUE: usize = 134;
pub(crate) const ID_QUEUE_ORDER: usize = 135;
pub(crate) const ID_SITE_LOGINS: usize = 136;
pub(crate) const ID_SOUNDS: usize = 137;
pub(crate) const ID_LANGUAGE: usize = 138;
pub(crate) const ID_HOTKEYS: usize = 139;
pub(crate) const ID_CLIPBOARD_SETTINGS: usize = 140;
pub(crate) const ID_VIDEO_SETTINGS: usize = 141;
pub(crate) const ID_VIDEO_PANEL: usize = 142;
pub(crate) const ID_SAVE_PATH: usize = 143;
pub(crate) const ID_TIMED_LIMIT: usize = 144;
pub(crate) const ID_COLUMN_CHOOSER: usize = 145;
pub(crate) const ID_TELL_FRIEND: usize = 149;
pub(crate) const ID_SEARCH: usize = 146;
pub(crate) const ID_STATUS_FILTER: usize = 147;
pub(crate) const ID_SORT_OPTIONS: usize = 148;
/// Distinct from ID_STOP_ALL: sharing one ID made the owner-drawn
/// toolbar label lookup find "Stop All" for both buttons (v0.6.0
/// owner screenshot duplicate label).
pub(crate) const ID_STOP_QUEUE: usize = 150;
pub(crate) const ID_TOGGLE_CATEGORIES: usize = 151;
const ID_CAT_CLOSE: usize = 152;
/// View > Theme submenu items (5 variants, radio-checked).
const ID_THEME_BASE: usize = 160;
/// Custom menu strip buttons (native menu bar stays white in dark
/// mode): Tasks/File/Downloads/View/Help/Registration.
const ID_MENU_BASE: usize = 401;
const MENU_LABELS: [(&str, i32); 6] = [
    ("Tasks", 54),
    ("File", 38),
    ("Downloads", 84),
    ("View", 48),
    ("Help", 46),
    ("Registration", 92),
];
const MENU_H: i32 = 24;
const TOOLBAR_H: i32 = 84;
const ROW_H: i32 = 17; // measured reference row pitch
const ID_CATEGORIES: usize = 201;
const ID_TABLE: usize = 202;
const ID_STATUS: usize = 203;
const ID_URL_EDIT: usize = 301;
const ID_URL_OK: usize = 302;
const ID_URL_CANCEL: usize = 303;
const TIMER_ID: usize = 1;
const TRAY_ICON_ID: u32 = 1;
const WM_TRAYICON: u32 = WM_APP + 1;

const COLUMNS: [(&str, i32); 8] = [
    ("File Name", 180),
    ("Q", 24),
    ("Size", 84),
    // Wide enough for "Complete (100.0%)" without truncation
    // (v0.6.0 owner screenshot clipped it at 82px).
    ("Status", 132),
    ("Time left", 82),
    ("Transfer rate", 104),
    ("Last Try", 84),
    ("Description", 180),
];

#[derive(Clone, Default)]
pub(crate) struct LiveProgress {
    pub(crate) downloaded: u64,
    pub(crate) total: Option<u64>,
    pub(crate) speed: f64,
    pub(crate) status: String,
    pub(crate) segments: Vec<(u64, u64, u64)>,
}

pub(crate) struct AppState {
    pub(crate) store: Mutex<Store>,
    pub(crate) items: Mutex<Vec<DownloadItem>>,
    pub(crate) live: Mutex<HashMap<i64, LiveProgress>>,
    pub(crate) cancels: Mutex<HashMap<i64, Arc<AtomicBool>>>,
    pub(crate) category_filter: Mutex<String>,
    pub(crate) settings: Mutex<UiSettings>,
    pub(crate) scheduler: Mutex<SchedulerSettings>,
    /// Last seen live status per download, for completion balloons.
    pub(crate) prev_status: Mutex<HashMap<i64, String>>,
    /// True while inside the scheduler's active window (edge trigger).
    pub(crate) scheduler_was_active: Mutex<bool>,
    /// Session-only logins by host ("proxy" for the proxy login).
    /// Passwords are never written to the store.
    pub(crate) session_auth: Mutex<HashMap<String, Credentials>>,
    /// (download id, url, is_proxy) waiting for an auth prompt on
    /// the UI thread after an HTTP 401/407.
    pub(crate) pending_auth: Mutex<VecDeque<(i64, String, bool)>>,
    /// Downloads already prompted once, so a still-failing login
    /// (engine sends no Authorization yet) cannot loop dialogs.
    pub(crate) auth_prompted: Mutex<HashSet<i64>>,
    // Phase 4 list state (#2-#5, #7, #8, #31, #87).
    pub(crate) search_query: Mutex<String>,
    pub(crate) status_filter: Mutex<StatusFilter>,
    pub(crate) sort_spec: Mutex<SortSpec>,
    pub(crate) custom_categories: Mutex<Vec<String>>,
    pub(crate) queue_order: Mutex<Vec<i64>>,
    pub(crate) column_mask: Mutex<Vec<bool>>,
    pub(crate) scheduled_starts: Mutex<Vec<(i64, i64)>>,
    /// Queue-drain detector for on-complete actions; fires once.
    pub(crate) drain: Mutex<QueueDrainTracker>,
    /// Last clipboard text seen, so a copied link prompts once.
    pub(crate) last_clipboard: Mutex<String>,
}
impl AppState {
    fn refresh_items(&self) {
        if let Ok(store) = self.store.lock() {
            if let Ok(mut list) = store.list_downloads() {
                // Phase 4 per-download overrides (Move #16, Category
                // Picker #30, Session Refresh #34): the store has no
                // update API for these fields, so the UI persists
                // them as dl.<field>.<id> settings and overlays them
                // on every refresh. Single-writer UI crate only.
                for item in &mut list {
                    if let Ok(Some(v)) = store.get_setting(&format!("dl.category.{}", item.id.0)) {
                        if !v.trim().is_empty() {
                            item.category = v;
                        }
                    }
                    if let Ok(Some(v)) = store.get_setting(&format!("dl.folder.{}", item.id.0)) {
                        if !v.trim().is_empty() {
                            item.folder = v;
                        }
                    }
                    if let Ok(Some(v)) = store.get_setting(&format!("dl.url.{}", item.id.0)) {
                        if !v.trim().is_empty() {
                            item.url = v;
                        }
                    }
                }
                if let Ok(mut items) = self.items.lock() {
                    *items = list;
                }
            }
        }
    }

    fn set_setting(&self, key: &str, value: &str) {
        if let Ok(store) = self.store.lock() {
            let _ = store.set_setting(key, value);
        }
    }
}

static STATE: OnceLock<Arc<AppState>> = OnceLock::new();
static MAIN_HWND_RAW: AtomicUsize = AtomicUsize::new(0);
static TABLE_HWND_RAW: AtomicUsize = AtomicUsize::new(0);
static STATUS_HWND_RAW: AtomicUsize = AtomicUsize::new(0);
static CATEGORY_HWND_RAW: AtomicUsize = AtomicUsize::new(0);
static BG_BRUSH_RAW: AtomicUsize = AtomicUsize::new(0);
static EDIT_BRUSH_RAW: AtomicUsize = AtomicUsize::new(0);
static TRAY_ADDED: AtomicBool = AtomicBool::new(false);
static TOOLBAR_HWNDS: [AtomicUsize; 11] = [const { AtomicUsize::new(0) }; 11];
static MENU_HWNDS: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
static MENU_ROOT_RAW: AtomicUsize = AtomicUsize::new(0);
static HEADER_HWND_RAW: AtomicUsize = AtomicUsize::new(0);
static HEADER_OLD_PROC: AtomicUsize = AtomicUsize::new(0);
static TABLE_OLD_PROC: AtomicUsize = AtomicUsize::new(0);
static TREE_IMAGES_RAW: AtomicUsize = AtomicUsize::new(0);
static TABLE_IMAGES_RAW: AtomicUsize = AtomicUsize::new(0);
static TREE_FILTERS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CATEGORIES_LABEL_RAW: AtomicUsize = AtomicUsize::new(0);
static CATEGORIES_CLOSE_RAW: AtomicUsize = AtomicUsize::new(0);
static CATEGORIES_VISIBLE: AtomicBool = AtomicBool::new(true);

pub(crate) fn state() -> Arc<AppState> {
    STATE.get().expect("state initialized").clone()
}
fn hwnd_of(raw: &AtomicUsize) -> HWND {
    HWND(raw.load(Ordering::Relaxed) as *mut _)
}
pub(crate) fn set_hwnd(raw: &AtomicUsize, hwnd: HWND) {
    raw.store(hwnd.0 as usize, Ordering::Relaxed);
}
#[allow(non_snake_case)]
pub(crate) fn MAIN_HWND() -> HWND {
    hwnd_of(&MAIN_HWND_RAW)
}
#[allow(non_snake_case)]
fn TABLE_HWND() -> HWND {
    hwnd_of(&TABLE_HWND_RAW)
}
#[allow(non_snake_case)]
fn STATUS_HWND() -> HWND {
    hwnd_of(&STATUS_HWND_RAW)
}
#[allow(non_snake_case)]
fn CATEGORY_HWND() -> HWND {
    hwnd_of(&CATEGORY_HWND_RAW)
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// windows 0.58 takes plain handles (no Option); these wrappers keep call sites readable.
pub(crate) unsafe fn send_msg(
    hwnd: HWND,
    msg: u32,
    w: Option<WPARAM>,
    l: Option<LPARAM>,
) -> LRESULT {
    SendMessageW(hwnd, msg, w.unwrap_or(WPARAM(0)), l.unwrap_or(LPARAM(0)))
}
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn create_window_ex(
    ex: WINDOW_EX_STYLE,
    class: PCWSTR,
    title: PCWSTR,
    style: WINDOW_STYLE,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: Option<HWND>,
    menu: Option<HMENU>,
    inst: Option<HINSTANCE>,
    param: Option<*const core::ffi::c_void>,
) -> windows::core::Result<HWND> {
    CreateWindowExW(
        ex,
        class,
        title,
        style,
        x,
        y,
        w,
        h,
        parent.unwrap_or_default(),
        menu.unwrap_or_default(),
        inst.unwrap_or_default(),
        param,
    )
}

/// Register a dialog window class (repeat registration is a no-op).
pub(crate) unsafe fn register_dialog_class(
    name: PCWSTR,
    proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
) {
    let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let wc = WNDCLASSW {
        lpfnWndProc: proc,
        hInstance: hinstance,
        hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
        hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as *mut _),
        lpszClassName: name,
        ..Default::default()
    };
    RegisterClassW(&wc);
}

pub(crate) fn settings() -> UiSettings {
    state()
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}
pub(crate) fn scheduler_settings() -> SchedulerSettings {
    state().scheduler.lock().map(|s| *s).unwrap_or_default()
}
pub(crate) fn palette() -> Palette {
    Palette::for_theme(settings().theme)
}

pub(crate) fn save_ui_settings(new: UiSettings) -> Result<(), String> {
    let app = state();
    if let Ok(store) = app.store.lock() {
        for (key, value) in new.to_pairs() {
            let _ = store.set_setting(key, &value);
        }
    }
    let start_with_windows = new.start_with_windows;
    if let Ok(mut slot) = app.settings.lock() {
        *slot = new;
    }
    // The Options toggle really sets/removes the HKCU Run entry.
    apply_autostart(start_with_windows)
}

/// Set or remove JDM's `HKCU\...\CurrentVersion\Run` autostart
/// entry (current user only, no admin needed). The value is the
/// quoted exe path; JDM takes no startup arguments yet.
pub(crate) fn apply_autostart(enabled: bool) -> Result<(), String> {
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    unsafe {
        let subkey = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let value_name = wide("Jubayer Download Manager");
        let mut key = HKEY::default();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        );
        if status.0 != 0 {
            return Err(format!(
                "opening the Run registry key failed (error {})",
                status.0
            ));
        }
        let result = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("finding the JDM exe path failed: {e}"))?;
            let command = wide(&format!("\"{}\"", exe.to_string_lossy()));
            let bytes: Vec<u8> = command.iter().flat_map(|u| u.to_le_bytes()).collect();
            let status = RegSetValueExW(key, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(&bytes));
            if status.0 == 0 {
                Ok(())
            } else {
                Err(format!(
                    "writing the autostart entry failed (error {})",
                    status.0
                ))
            }
        } else {
            let status = RegDeleteValueW(key, PCWSTR(value_name.as_ptr()));
            // 2 = ERROR_FILE_NOT_FOUND: already removed, that is fine.
            if status.0 == 0 || status.0 == 2 {
                Ok(())
            } else {
                Err(format!(
                    "removing the autostart entry failed (error {})",
                    status.0
                ))
            }
        };
        let _ = RegCloseKey(key);
        result
    }
}
pub(crate) fn save_scheduler(new: SchedulerSettings) {
    let app = state();
    if let Ok(store) = app.store.lock() {
        for (key, value) in new.to_pairs() {
            let _ = store.set_setting(key, &value);
        }
    }
    if let Ok(mut slot) = app.scheduler.lock() {
        *slot = new;
    }
    // Re-arm the edge trigger so a newly enabled schedule can fire.
    if let Ok(mut was) = app.scheduler_was_active.lock() {
        *was = false;
    };
}

fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("JDM")
    } else {
        PathBuf::from(".").join("JDM-data")
    }
}
fn download_dir() -> PathBuf {
    let configured = settings().download_folder;
    if !configured.trim().is_empty() {
        return PathBuf::from(configured);
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile).join("Downloads").join("JDM")
    } else {
        PathBuf::from("Downloads")
    }
}

pub(crate) const EXTENSION_ID: &str = "agalliiflpkaalbonbmklgdkgihbnbgf";
fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
/// First-run/portable native-messaging registration (HKCU, no admin):
/// writes host manifests pointing at the msghost beside JDM.exe and
/// registers Chrome/Edge/Firefox. Fixes portable "app not reachable".
pub(crate) fn register_native_host() -> Result<(), String> {
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no exe dir")?.to_path_buf();
    let host = ["jdm-msghost.exe", "JDMMsgHost.exe"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.exists())
        .ok_or("jdm-msghost.exe not found beside JDM.exe")?;
    let out = data_dir().join("native-host");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let host_s = json_escape(&host.to_string_lossy());
    let chrome = format!("{{\"name\":\"com.jubayerhossain.jdm\",\"description\":\"Jubayer Download Manager native messaging host\",\"path\":\"{host_s}\",\"type\":\"stdio\",\"allowed_origins\":[\"chrome-extension://{EXTENSION_ID}/\"]}}");
    let firefox = format!("{{\"name\":\"com.jubayerhossain.jdm\",\"description\":\"Jubayer Download Manager native messaging host\",\"path\":\"{host_s}\",\"type\":\"stdio\",\"allowed_extensions\":[\"jdm@jubayerhossain.dev\"]}}");
    let chrome_path = out.join("com.jubayerhossain.jdm.chrome.json");
    let firefox_path = out.join("com.jubayerhossain.jdm.firefox.json");
    std::fs::write(&chrome_path, chrome).map_err(|e| e.to_string())?;
    std::fs::write(&firefox_path, firefox).map_err(|e| e.to_string())?;
    let entries = [
        (
            r"Software\Google\Chrome\NativeMessagingHosts\com.jubayerhossain.jdm",
            &chrome_path,
        ),
        (
            r"Software\Microsoft\Edge\NativeMessagingHosts\com.jubayerhossain.jdm",
            &chrome_path,
        ),
        (
            r"Software\Mozilla\NativeMessagingHosts\com.jubayerhossain.jdm",
            &firefox_path,
        ),
    ];
    for (subkey, manifest) in entries {
        unsafe {
            let sub = wide(subkey);
            let mut key = HKEY::default();
            let st = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            );
            if st.0 != 0 {
                return Err(format!("registry {subkey} error {}", st.0));
            }
            let val = wide(&manifest.to_string_lossy());
            let bytes: Vec<u8> = val.iter().flat_map(|u| u.to_le_bytes()).collect();
            let st = RegSetValueExW(key, PCWSTR::null(), 0, REG_SZ, Some(&bytes));
            let _ = RegCloseKey(key);
            if st.0 != 0 {
                return Err(format!("registry value {subkey} error {}", st.0));
            }
        }
    }
    Ok(())
}
pub fn run() -> Result<(), String> {
    unsafe {
        let store = Store::open(&data_dir().join("jdm.db")).map_err(|e| e.to_string())?;
        let ui_settings = UiSettings::from_lookup(|k| store.get_setting(k).ok().flatten());
        let start_with_windows = ui_settings.start_with_windows;
        let scheduler = SchedulerSettings::from_lookup(|k| store.get_setting(k).ok().flatten());
        // Phase 4 persisted list state, read before the store moves.
        let saved = |key: &str| store.get_setting(key).ok().flatten().unwrap_or_default();
        let (saved_custom, saved_order, saved_columns, saved_starts) = (
            saved("cat.custom"),
            saved("queue.order"),
            saved("ui.columns"),
            saved("dl.start_later"),
        );
        let app = Arc::new(AppState {
            store: Mutex::new(store),
            items: Mutex::new(Vec::new()),
            live: Mutex::new(HashMap::new()),
            cancels: Mutex::new(HashMap::new()),
            category_filter: Mutex::new("All Downloads".to_string()),
            settings: Mutex::new(ui_settings),
            scheduler: Mutex::new(scheduler),
            prev_status: Mutex::new(HashMap::new()),
            scheduler_was_active: Mutex::new(false),
            session_auth: Mutex::new(HashMap::new()),
            pending_auth: Mutex::new(VecDeque::new()),
            auth_prompted: Mutex::new(HashSet::new()),
            search_query: Mutex::new(String::new()),
            status_filter: Mutex::new(StatusFilter::All),
            sort_spec: Mutex::new(SortSpec::default()),
            custom_categories: Mutex::new(dialog_logic::parse_custom_categories(&saved_custom)),
            queue_order: Mutex::new(dialog_logic::parse_id_list(&saved_order)),
            column_mask: Mutex::new(dialog_logic::parse_column_mask(&saved_columns)),
            scheduled_starts: Mutex::new(dialog_logic::parse_scheduled_starts(&saved_starts)),
            drain: Mutex::new(QueueDrainTracker::new()),
            last_clipboard: Mutex::new(CLIPBOARD_SEED.to_string()),
        });
        // Reconcile the HKCU Run entry with the saved toggle (the exe
        // may have moved since it was set). Best effort at startup.
        let _ = apply_autostart(start_with_windows);
        let _ = register_native_host();
        app.refresh_items();
        let _ = STATE.set(app);

        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_TAB_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let hinstance: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.to_string())?.into();
        let class_name = w!("JDMMainWindow");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as *mut _),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err("RegisterClassW failed".into());
        }
        let hwnd = create_window_ex(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("Jubayer Download Manager"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            980,
            620,
            None,
            None,
            Some(hinstance),
            None,
        )
        .map_err(|e| e.to_string())?;
        set_hwnd(&MAIN_HWND_RAW, hwnd);
        tray_add();
        apply_theme();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

pub(crate) unsafe fn create_child(
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    id: usize,
    parent: HWND,
    hinstance: HINSTANCE,
) -> HWND {
    let text_w = wide(text);
    create_window_ex(
        WINDOW_EX_STYLE(0),
        class,
        PCWSTR(text_w.as_ptr()),
        WS_CHILD | WS_VISIBLE | style,
        0,
        0,
        10,
        10,
        Some(parent),
        Some(HMENU(id as *mut _)),
        Some(hinstance),
        None,
    )
    .unwrap_or_default()
}

pub(crate) unsafe fn set_font(hwnd: HWND) {
    let font = GetStockObject(DEFAULT_GUI_FONT);
    send_msg(
        hwnd,
        WM_SETFONT,
        Some(WPARAM(font.0 as usize)),
        Some(LPARAM(1)),
    );
}

pub(crate) unsafe fn message(parent: HWND, title: &str, text: &str) {
    let t = wide(title);
    let b = wide(text);
    MessageBoxW(
        parent,
        PCWSTR(b.as_ptr()),
        PCWSTR(t.as_ptr()),
        MB_OK | MB_ICONINFORMATION,
    );
}

// ---------------------------------------------------------------------
// Theme (dark mode)
// ---------------------------------------------------------------------

unsafe fn theme_brush(slot: &AtomicUsize, rgb: u32) -> HBRUSH {
    let old = slot.load(Ordering::Relaxed);
    if old != 0 {
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(old as *mut _));
    }
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(rgb)));
    slot.store(brush.0 as usize, Ordering::Relaxed);
    brush
}

/// WM_CTLCOLOR* handler shared by the main window and every dialog.
pub(crate) unsafe fn ctl_color(msg: u32, wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    let pal = palette();
    let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
    SetTextColor(hdc, COLORREF(Palette::colorref(pal.text)));
    let is_edit = msg == WM_CTLCOLOREDIT;
    SetBkColor(
        hdc,
        COLORREF(Palette::colorref(if is_edit {
            pal.edit_bg
        } else {
            pal.bg
        })),
    );
    let brush = if is_edit {
        hwnd_of(&EDIT_BRUSH_RAW).0
    } else {
        hwnd_of(&BG_BRUSH_RAW).0
    };
    LRESULT(brush as isize)
}

/// Apply the current palette to the main window and its controls.
/// Honest scope: native toolbar buttons keep the Windows theme; the
/// table, category list, status bar, title bar and dialogs recolour.
pub(crate) unsafe fn apply_theme() {
    let pal = palette();
    let dark = Palette::theme_is_dark(settings().theme);
    theme_brush(&BG_BRUSH_RAW, pal.bg);
    theme_brush(&EDIT_BRUSH_RAW, pal.edit_bg);
    let main = MAIN_HWND();
    if main.is_invalid() {
        return;
    }
    // Immersive dark title bar (Windows 10 1809+; ignored elsewhere).
    let flag: i32 = if dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        main,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &flag as *const _ as *const core::ffi::c_void,
        std::mem::size_of::<i32>() as u32,
    );
    let bg = Palette::colorref(pal.body_bg) as isize;
    let text = Palette::colorref(pal.text) as isize;
    send_msg(TABLE_HWND(), LVM_SETBKCOLOR, None, Some(LPARAM(bg)));
    send_msg(TABLE_HWND(), LVM_SETTEXTBKCOLOR, None, Some(LPARAM(bg)));
    send_msg(TABLE_HWND(), LVM_SETTEXTCOLOR, None, Some(LPARAM(text)));
    let _ = SetWindowTheme(
        TABLE_HWND(),
        if dark {
            w!("DarkMode_Explorer")
        } else {
            w!("Explorer")
        },
        PCWSTR::null(),
    );
    send_msg(CATEGORY_HWND(), 0x111D, None, Some(LPARAM(bg)));
    send_msg(CATEGORY_HWND(), 0x111E, None, Some(LPARAM(text)));
    let _ = SetWindowTheme(
        CATEGORY_HWND(),
        if dark {
            w!("DarkMode_Explorer")
        } else {
            w!("Explorer")
        },
        PCWSTR::null(),
    );
    send_msg(
        STATUS_HWND(),
        SB_SETBKCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.bg) as isize)),
    );
    // Dark check mark in the View menu (popup root is kept, the strip
    // itself is custom-drawn buttons).
    let menu = HMENU(MENU_ROOT_RAW.load(Ordering::Relaxed) as *mut _);
    if !menu.is_invalid() {
        let _ = CheckMenuItem(
            menu,
            ID_DARK_MODE as u32,
            MF_BYCOMMAND.0 | if dark { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
        let _ = CheckMenuRadioItem(
            menu,
            ID_THEME_BASE as u32,
            (ID_THEME_BASE + 4) as u32,
            (ID_THEME_BASE + settings().theme.min(4) as usize) as u32,
            MF_BYCOMMAND.0,
        );
    }
    install_tree_icons();
    for raw in MENU_HWNDS.iter().chain(TOOLBAR_HWNDS.iter()) {
        let h = hwnd_of(raw);
        if !h.is_invalid() {
            let _ = InvalidateRect(h, None, true);
        }
    }
    for raw in [&CATEGORIES_LABEL_RAW, &CATEGORIES_CLOSE_RAW] {
        let h = hwnd_of(raw);
        if !h.is_invalid() {
            let _ = InvalidateRect(h, None, true);
        }
    }
    let header = hwnd_of(&HEADER_HWND_RAW);
    if !header.is_invalid() {
        let _ = InvalidateRect(header, None, true);
    }
    let _ = InvalidateRect(main, None, true);
    refresh_table();
}

// ---------------------------------------------------------------------
// Custom menu strip / table header / dim grid / tree icons
// (v0.6.0 owner screenshot: native menu bar and table header stayed
// white in dark mode, native gridlines were bright white, and the
// Categories tree had no icons. All drawing below is our own.)
// ---------------------------------------------------------------------

fn old_proc(raw: &AtomicUsize) -> WNDPROC {
    let v = raw.load(Ordering::Relaxed);
    if v == 0 {
        None
    } else {
        Some(unsafe {
            std::mem::transmute::<
                usize,
                unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            >(v)
        })
    }
}

unsafe fn subclass(hwnd: HWND, proc: WNDPROC, slot: &AtomicUsize) {
    if hwnd.is_invalid() || slot.load(Ordering::Relaxed) != 0 {
        return;
    }
    let old = SetWindowLongPtrW(
        hwnd,
        GWLP_WNDPROC,
        proc.map(|f| f as usize).unwrap_or(0) as isize,
    );
    slot.store(old as usize, Ordering::Relaxed);
}

/// Owner-drawn menu strip button: palette menu background in both
/// themes, label left-aligned like the reference.
unsafe fn draw_menu_button(ctl_id: usize, hdc: HDC, rc: RECT, pressed: bool) -> LRESULT {
    let pal = palette();
    let bg_rgb = if pressed { pal.surface } else { pal.menu_bg };
    let bg = CreateSolidBrush(COLORREF(Palette::colorref(bg_rgb)));
    let _ = FillRect(hdc, &rc, bg);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
    let label = MENU_LABELS
        .get(ctl_id - ID_MENU_BASE)
        .map(|(l, _)| *l)
        .unwrap_or("");
    let mut text = wide(label);
    let n = text.len().saturating_sub(1);
    SetTextColor(hdc, COLORREF(Palette::colorref(pal.text)));
    SetBkMode(hdc, TRANSPARENT);
    let mut trc = RECT {
        left: rc.left + 8,
        top: rc.top,
        right: rc.right,
        bottom: rc.bottom,
    };
    let _ = DrawTextW(
        hdc,
        &mut text[..n],
        &mut trc,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
    LRESULT(1)
}

/// Custom table header paint: dark strip + light text in dark mode,
/// light strip + dark text in light mode, dim separators.
unsafe fn paint_header(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let pal = palette();
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let bg = CreateSolidBrush(COLORREF(Palette::colorref(pal.header_bg)));
    let _ = FillRect(hdc, &client, bg);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
    let font = GetStockObject(DEFAULT_GUI_FONT);
    let old_font = SelectObject(hdc, font);
    SetTextColor(hdc, COLORREF(Palette::colorref(pal.text)));
    SetBkMode(hdc, TRANSPARENT);
    let pen = CreatePen(PS_SOLID, 1, COLORREF(Palette::colorref(pal.grid)));
    let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
    // HDM_GETITEMCOUNT=0x1200, HDM_GETITEMRECT=0x1207, HDM_GETITEMW=0x120B
    let count = send_msg(hwnd, 0x1200, None, None).0;
    for i in 0..count {
        let mut rc = RECT::default();
        if send_msg(
            hwnd,
            0x1207,
            Some(WPARAM(i as usize)),
            Some(LPARAM(&mut rc as *mut _ as isize)),
        )
        .0 == 0
        {
            continue;
        }
        let mut buf = [0u16; 64];
        #[repr(C)]
        struct HdItem {
            mask: u32,
            cxy: i32,
            psz_text: *mut u16,
            hbm: isize,
            cch_text_max: i32,
            fmt: i32,
            l_param: isize,
            i_image: i32,
            i_order: i32,
            type_: u32,
            pv_filter: *mut core::ffi::c_void,
            state: u32,
        }
        let mut item = HdItem {
            mask: 0x0002, // HDI_TEXT
            cxy: 0,
            psz_text: buf.as_mut_ptr(),
            hbm: 0,
            cch_text_max: buf.len() as i32,
            fmt: 0,
            l_param: 0,
            i_image: 0,
            i_order: 0,
            type_: 0,
            pv_filter: std::ptr::null_mut(),
            state: 0,
        };
        if send_msg(
            hwnd,
            0x120B,
            Some(WPARAM(i as usize)),
            Some(LPARAM(&mut item as *mut _ as isize)),
        )
        .0 != 0
        {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let mut trc = RECT {
                left: rc.left + 5,
                top: rc.top,
                right: rc.right - 2,
                bottom: rc.bottom,
            };
            let _ = DrawTextW(
                hdc,
                &mut buf[..len],
                &mut trc,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        let _ = MoveToEx(hdc, rc.right - 1, rc.top, None);
        let _ = LineTo(hdc, rc.right - 1, rc.bottom);
    }
    let _ = MoveToEx(hdc, client.left, client.bottom - 1, None);
    let _ = LineTo(hdc, client.right, client.bottom - 1);
    let _ = MoveToEx(hdc, client.left, client.top, None);
    let _ = LineTo(hdc, client.right, client.top);
    let _ = SelectObject(hdc, old_pen);
    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
    let _ = EndPaint(hwnd, &ps);
}

unsafe extern "system" fn header_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_header(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let r = CallWindowProcW(old_proc(&HEADER_OLD_PROC), hwnd, msg, wparam, lparam);
            // Column drag/resize: repaint our custom header.
            let _ = InvalidateRect(hwnd, None, false);
            r
        }
        _ => CallWindowProcW(old_proc(&HEADER_OLD_PROC), hwnd, msg, wparam, lparam),
    }
}

/// Dim grid over the table body (native LVS_EX_GRIDLINES is bright
/// system colour and cannot be recoloured, so it is off and we draw
/// palette.grid lines at ROW_H spacing like the reference).
unsafe fn draw_table_grid(hwnd: HWND) {
    let pal = palette();
    let hdc = GetDC(hwnd);
    if hdc.is_invalid() {
        return;
    }
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    let header = hwnd_of(&HEADER_HWND_RAW);
    let mut hrc = RECT::default();
    let _ = GetClientRect(header, &mut hrc);
    let header_h = hrc.bottom;
    let pen = CreatePen(PS_SOLID, 1, COLORREF(Palette::colorref(pal.grid)));
    let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
    // Horizontal lines aligned to the first row when scrolled.
    // LVM_GETITEMRECT=0x100E (LVIR_BOUNDS=0), LVM_GETITEMCOUNT=0x1004
    let mut start_y = header_h + ROW_H;
    if send_msg(hwnd, 0x1004, None, None).0 > 0 {
        let mut rc = RECT::default();
        if send_msg(
            hwnd,
            0x100E,
            Some(WPARAM(0)),
            Some(LPARAM(&mut rc as *mut _ as isize)),
        )
        .0 != 0
        {
            start_y = rc.bottom;
            while start_y > header_h + ROW_H {
                start_y -= ROW_H;
            }
        }
    }
    let mut y = start_y;
    while y < client.bottom {
        if y > header_h {
            let _ = MoveToEx(hdc, client.left, y, None);
            let _ = LineTo(hdc, client.right, y);
        }
        y += ROW_H;
    }
    // Vertical lines at column boundaries (LVM_GETCOLUMNWIDTH=0x101D).
    let mut x = -GetScrollPos(hwnd, SB_HORZ);
    for i in 0..COLUMNS.len() {
        let w = send_msg(hwnd, 0x101D, Some(WPARAM(i)), None).0 as i32;
        if w <= 0 {
            continue;
        }
        x += w;
        if x > client.left && x < client.right {
            let _ = MoveToEx(hdc, x - 1, header_h, None);
            let _ = LineTo(hdc, x - 1, client.bottom);
        }
    }
    let _ = SelectObject(hdc, old_pen);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
    let _ = ReleaseDC(hwnd, hdc);
}

unsafe extern "system" fn table_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let r = CallWindowProcW(old_proc(&TABLE_OLD_PROC), hwnd, msg, wparam, lparam);
    if msg == WM_PAINT {
        draw_table_grid(hwnd);
    }
    r
}

/// One own SVG category icon (16x16 rendered) on the tree background.
unsafe fn tree_icon_bitmap(kind: usize, bg_rgb: u32) -> HBITMAP {
    bgra_dib(16, TREE_ICONS[kind.min(9)], false, Some(bg_rgb))
}

fn tree_icon_index(label: &str) -> i32 {
    match label {
        "Compressed" => 1,
        "Documents" => 2,
        "Music" => 3,
        "Programs" => 4,
        "Video" => 5,
        "Unfinished" => 6,
        "Finished" => 7,
        "Grabber projects" => 8,
        "Queues" | "Main download queue" | "Synchronization" => 9,
        _ => 0,
    }
}

/// (Re)build the category image list for the current theme and
/// attach it (TVM_SETIMAGELIST=0x1109, TVSIL_NORMAL=0).
unsafe fn install_tree_icons() {
    let tree = CATEGORY_HWND();
    if tree.is_invalid() {
        return;
    }
    let pal = palette();
    let images = ImageList_Create(16, 16, ILC_COLOR32, 10, 0);
    if images.is_invalid() {
        return;
    }
    for kind in 0..10 {
        let bmp = tree_icon_bitmap(kind, pal.body_bg);
        let _ = ImageList_Add(images, bmp, HBITMAP::default());
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bmp.0));
    }
    send_msg(
        tree,
        0x1109,
        Some(WPARAM(0)),
        Some(LPARAM(images.0 as isize)),
    );
    let old = TREE_IMAGES_RAW.swap(images.0 as usize, Ordering::Relaxed);
    if old != 0 {
        let _ = ImageList_Destroy(HIMAGELIST(old as isize));
    }
    let _ = InvalidateRect(tree, None, true);
}

/// Force ROW_H table rows via a 1xROW_H small image list; items keep
/// iImage=-1 so no icon column appears.
unsafe fn install_table_row_height() {
    if TABLE_IMAGES_RAW.load(Ordering::Relaxed) != 0 {
        return;
    }
    let images = ImageList_Create(1, ROW_H, ILC_COLOR32, 1, 0);
    if images.is_invalid() {
        return;
    }
    let screen = GetDC(HWND::default());
    let bmp = CreateCompatibleBitmap(screen, 1, ROW_H);
    let _ = ReleaseDC(HWND::default(), screen);
    let _ = ImageList_Add(images, bmp, HBITMAP::default());
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bmp.0));
    // LVM_SETIMAGELIST=0x1003, LVSIL_SMALL=1
    send_msg(
        TABLE_HWND(),
        0x1003,
        Some(WPARAM(1)),
        Some(LPARAM(images.0 as isize)),
    );
    TABLE_IMAGES_RAW.store(images.0 as usize, Ordering::Relaxed);
}

// ---------------------------------------------------------------------
// Tray icon + menu
// ---------------------------------------------------------------------

unsafe fn tray_data() -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: MAIN_HWND(),
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAYICON,
        // Stock icon until JDM ships its own .ico in resources.
        hIcon: LoadIconW(HINSTANCE::default(), IDI_APPLICATION).unwrap_or_default(),
        ..Default::default()
    };
    let tip = wide("Jubayer Download Manager");
    let n = tip.len().min(data.szTip.len());
    data.szTip[..n].copy_from_slice(&tip[..n]);
    data
}

unsafe fn tray_add() {
    if TRAY_ADDED.load(Ordering::Relaxed) {
        return;
    }
    let data = tray_data();
    if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        TRAY_ADDED.store(true, Ordering::Relaxed);
    }
}

unsafe fn tray_remove() {
    if TRAY_ADDED.swap(false, Ordering::Relaxed) {
        let data = tray_data();
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

unsafe fn tray_balloon(title: &str, text: &str, error: bool) {
    if !TRAY_ADDED.load(Ordering::Relaxed) {
        return;
    }
    let mut data = tray_data();
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = if error { NIIF_ERROR } else { NIIF_INFO };
    let t = wide(title);
    let n = t.len().min(data.szInfoTitle.len());
    data.szInfoTitle[..n].copy_from_slice(&t[..n]);
    let b = wide(text);
    let n = b.len().min(data.szInfo.len());
    data.szInfo[..n].copy_from_slice(&b[..n]);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
}

unsafe fn show_main_window() {
    let main = MAIN_HWND();
    let _ = ShowWindow(main, SW_RESTORE);
    let _ = SetForegroundWindow(main);
}

unsafe fn tray_menu() {
    let menu = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_SHOW, w!("Show JDM"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, ID_ADD, w!("Add new download"));
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        ID_RESUME_ALL,
        w!("Start queue (resume all)"),
    );
    let _ = AppendMenuW(menu, MF_STRING, ID_STOP_ALL, w!("Stop queue (stop all)"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, ID_SCHEDULER, w!("Scheduler"));
    let _ = AppendMenuW(menu, MF_STRING, ID_OPTIONS, w!("Options"));
    let _ = AppendMenuW(menu, MF_STRING, ID_ABOUT, w!("About JDM"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, w!("Exit"));
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    // Required so the menu dismisses when clicking elsewhere.
    let _ = SetForegroundWindow(MAIN_HWND());
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, MAIN_HWND(), None);
    let _ = DestroyMenu(menu);
}

// ---------------------------------------------------------------------
// Main window construction
// ---------------------------------------------------------------------

unsafe fn build_menu() -> HMENU {
    let menu = CreateMenu().unwrap_or_default();
    let tasks = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(tasks, MF_STRING, ID_ADD, w!("Add new download\tCtrl+N"));
    let _ = AppendMenuW(
        tasks,
        MF_STRING,
        ID_ADD_ADVANCED,
        w!("Add download (advanced)..."),
    );
    let _ = AppendMenuW(tasks, MF_STRING, ID_ADD_BATCH, w!("Add batch download..."));
    let _ = AppendMenuW(tasks, MF_STRING, ID_IMPORT_LIST, w!("Import URL list..."));
    let _ = AppendMenuW(
        tasks,
        MF_STRING,
        ID_EXPORT_IMPORT,
        w!("Export / import list..."),
    );
    let _ = AppendMenuW(tasks, MF_STRING, ID_PROGRESS, w!("Download progress"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_RESUME, w!("Resume"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_STOP, w!("Stop"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_STOP_ALL, w!("Stop All"));
    let _ = AppendMenuW(tasks, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(tasks, MF_STRING, ID_DELETE, w!("Delete\tDel"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_PROPERTIES, w!("Properties"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_CLEAR_COMPLETED, w!("Clear completed"));
    let _ = AppendMenuW(tasks, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(tasks, MF_STRING, ID_MOVE_DOWNLOAD, w!("Move download..."));
    let _ = AppendMenuW(
        tasks,
        MF_STRING,
        ID_CATEGORY_PICKER,
        w!("Category picker..."),
    );
    let _ = AppendMenuW(tasks, MF_STRING, ID_START_LATER, w!("Start later..."));
    let _ = AppendMenuW(
        tasks,
        MF_STRING,
        ID_SESSION_REFRESH,
        w!("Refresh session link..."),
    );
    let _ = AppendMenuW(
        tasks,
        MF_STRING,
        ID_SEGMENT_DETAIL,
        w!("Segment progress..."),
    );
    let _ = AppendMenuW(tasks, MF_STRING, ID_SPEED_LIMIT, w!("Speed limit..."));
    let _ = AppendMenuW(
        tasks,
        MF_STRING,
        ID_COMPLETE_ACTIONS,
        w!("Complete actions..."),
    );
    let _ = AppendMenuW(tasks, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(tasks, MF_STRING, ID_EXIT, w!("Exit"));
    let _ = AppendMenuW(menu, MF_POPUP, tasks.0 as usize, w!("Tasks"));

    let file = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(file, MF_STRING, ID_IMPORT_LIST, w!("Import URL list..."));
    let _ = AppendMenuW(file, MF_STRING, ID_EXPORT_IMPORT, w!("Export / Import..."));
    let _ = AppendMenuW(file, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(file, MF_STRING, ID_EXIT, w!("Exit"));
    let _ = AppendMenuW(menu, MF_POPUP, file.0 as usize, w!("File"));

    let downloads = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(downloads, MF_STRING, ID_SCHEDULER, w!("Scheduler"));
    let _ = AppendMenuW(downloads, MF_STRING, ID_GRABBER, w!("Site Grabber"));
    let _ = AppendMenuW(downloads, MF_STRING, ID_QUEUE_PROPS, w!("Queue Properties"));
    let _ = AppendMenuW(
        downloads,
        MF_STRING,
        ID_CATEGORY_PROPS,
        w!("Category Properties"),
    );
    let _ = AppendMenuW(downloads, MF_STRING, ID_NEW_CATEGORY, w!("New category..."));
    let _ = AppendMenuW(
        downloads,
        MF_STRING,
        ID_RENAME_CATEGORY,
        w!("Rename category..."),
    );
    let _ = AppendMenuW(downloads, MF_STRING, ID_NEW_QUEUE, w!("New queue..."));
    let _ = AppendMenuW(downloads, MF_STRING, ID_QUEUE_ORDER, w!("Queue order..."));
    let _ = AppendMenuW(downloads, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(downloads, MF_STRING, ID_SAVE_PATH, w!("Save path..."));
    let _ = AppendMenuW(
        downloads,
        MF_STRING,
        ID_TIMED_LIMIT,
        w!("Timed speed limit..."),
    );
    let _ = AppendMenuW(downloads, MF_STRING, ID_SITE_LOGINS, w!("Site logins..."));
    let _ = AppendMenuW(downloads, MF_STRING, ID_SOUNDS, w!("Sounds and events..."));
    let _ = AppendMenuW(downloads, MF_STRING, ID_LANGUAGE, w!("Language..."));
    let _ = AppendMenuW(downloads, MF_STRING, ID_HOTKEYS, w!("Hotkey settings..."));
    let _ = AppendMenuW(
        downloads,
        MF_STRING,
        ID_CLIPBOARD_SETTINGS,
        w!("Clipboard monitoring..."),
    );
    let _ = AppendMenuW(
        downloads,
        MF_STRING,
        ID_VIDEO_SETTINGS,
        w!("Video capture settings..."),
    );
    let _ = AppendMenuW(
        downloads,
        MF_STRING,
        ID_VIDEO_PANEL,
        w!("Video download panel..."),
    );
    let _ = AppendMenuW(downloads, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(downloads, MF_STRING, ID_OPTIONS, w!("Options"));
    let _ = AppendMenuW(menu, MF_POPUP, downloads.0 as usize, w!("Downloads"));

    let view = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(view, MF_STRING, ID_DARK_MODE, w!("Dark Mode"));
    let theme_menu = CreatePopupMenu().unwrap_or_default();
    for (i, label) in [
        w!("Dark Classic"),
        w!("Light Classic"),
        w!("Dark Blue"),
        w!("Light Green"),
        w!("Dark Purple"),
    ]
    .into_iter()
    .enumerate()
    {
        debug_assert_eq!(THEME_NAMES[i].len() > 0, true);
        let _ = AppendMenuW(theme_menu, MF_STRING, ID_THEME_BASE + i, label);
    }
    let _ = AppendMenuW(view, MF_POPUP, theme_menu.0 as usize, w!("Theme"));
    let _ = AppendMenuW(view, MF_STRING, ID_TOGGLE_CATEGORIES, w!("Categories"));
    let _ = AppendMenuW(view, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(view, MF_STRING, ID_SEARCH, w!("Search downloads..."));
    let _ = AppendMenuW(view, MF_STRING, ID_STATUS_FILTER, w!("Status filter..."));
    let _ = AppendMenuW(view, MF_STRING, ID_SORT_OPTIONS, w!("Sort options..."));
    let _ = AppendMenuW(view, MF_STRING, ID_COLUMN_CHOOSER, w!("Column chooser..."));
    let _ = AppendMenuW(menu, MF_POPUP, view.0 as usize, w!("View"));

    let help = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(help, MF_STRING, ID_TIPS, w!("Tips"));
    let _ = AppendMenuW(help, MF_STRING, ID_ABOUT, w!("About JDM"));
    let _ = AppendMenuW(menu, MF_POPUP, help.0 as usize, w!("Help"));
    let _ = AppendMenuW(menu, MF_STRING, ID_REGISTRATION, w!("Registration"));
    menu
}

/// (label, command id, button width). Widths fit the full label —
/// "Delete Completed" must not ellipsise (owner v0.6.1 screenshot).
const TOOLBAR: [(&str, usize, i32); 11] = [
    ("Add URL", ID_ADD, 72),
    ("Resume", ID_RESUME, 72),
    ("Stop", ID_STOP, 64),
    ("Stop All", ID_STOP_ALL, 76),
    ("Delete", ID_DELETE, 68),
    ("Delete Completed", ID_CLEAR_COMPLETED, 118),
    ("Options", ID_OPTIONS, 72),
    ("Scheduler", ID_SCHEDULER, 84),
    ("Start Queue", ID_RESUME_ALL, 98),
    ("Stop Queue", ID_STOP_QUEUE, 98),
    ("Tell a Friend", ID_TELL_FRIEND, 94),
];

// ---------------------------------------------------------------------
// Own SVG icons (resources/icons/*.svg, owner-confirmed vector source;
// scripts/render-icons.py renders them to premultiplied BGRA embedded
// here — no BMP, no third-party assets).
// ---------------------------------------------------------------------

const TOOLBAR_ICONS: [[&[u8]; 11]; 5] = [
    [
        include_bytes!("../../../resources/icons/rendered/toolbar-add-url-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-resume-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-all-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-completed-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-options-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-scheduler-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-start-queue-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-queue-38-t0.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-tell-friend-38-t0.bgra"),
    ],
    [
        include_bytes!("../../../resources/icons/rendered/toolbar-add-url-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-resume-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-all-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-completed-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-options-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-scheduler-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-start-queue-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-queue-38-t1.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-tell-friend-38-t1.bgra"),
    ],
    [
        include_bytes!("../../../resources/icons/rendered/toolbar-add-url-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-resume-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-all-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-completed-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-options-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-scheduler-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-start-queue-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-queue-38-t2.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-tell-friend-38-t2.bgra"),
    ],
    [
        include_bytes!("../../../resources/icons/rendered/toolbar-add-url-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-resume-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-all-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-completed-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-options-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-scheduler-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-start-queue-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-queue-38-t3.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-tell-friend-38-t3.bgra"),
    ],
    [
        include_bytes!("../../../resources/icons/rendered/toolbar-add-url-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-resume-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-all-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-delete-completed-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-options-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-scheduler-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-start-queue-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-stop-queue-38-t4.bgra"),
        include_bytes!("../../../resources/icons/rendered/toolbar-tell-friend-38-t4.bgra"),
    ],
];

const TREE_ICONS: [&[u8]; 10] = [
    include_bytes!("../../../resources/icons/rendered/tree-general-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-compressed-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-documents-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-music-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-programs-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-video-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-unfinished-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-finished-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-grabber-16.bgra"),
    include_bytes!("../../../resources/icons/rendered/tree-queues-16.bgra"),
];

/// Build a 32bpp top-down DIB from premultiplied BGRA bytes, optionally
/// greyed (disabled) and/or composited over a solid background.
unsafe fn bgra_dib(size: i32, bytes: &[u8], grey: bool, bg: Option<u32>) -> HBITMAP {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(HDC::default(), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        .unwrap_or_default();
    if bmp.is_invalid() || bits.is_null() {
        return bmp;
    }
    let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
    let (br, bgc, bb) = bg
        .map(|v| ((v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF))
        .unwrap_or((0, 0, 0));
    for (d, src) in dst.chunks_exact_mut(4).zip(bytes.chunks_exact(4)) {
        let (mut b, mut g, mut r, a) = (
            u32::from(src[0]),
            u32::from(src[1]),
            u32::from(src[2]),
            u32::from(src[3]),
        );
        if grey {
            let lum = (r * 3 + g * 6 + b) / 10;
            let v = (lum + 0x9A * a / 255) / 2;
            r = v;
            g = v;
            b = v;
        }
        if bg.is_some() {
            let inv = 255 - a;
            r += br * inv / 255;
            g += bgc * inv / 255;
            b += bb * inv / 255;
        }
        d[0] = b.min(255) as u8;
        d[1] = g.min(255) as u8;
        d[2] = r.min(255) as u8;
        d[3] = a as u8;
    }
    bmp
}

/// Alpha-blend an embedded SVG-rendered icon centred at (cx, cy).
unsafe fn draw_svg_icon(hdc: HDC, cx: i32, cy: i32, size: i32, bytes: &[u8], grey: bool) {
    let bmp = bgra_dib(size, bytes, grey, None);
    if bmp.is_invalid() {
        return;
    }
    let dc = CreateCompatibleDC(hdc);
    let old = SelectObject(dc, windows::Win32::Graphics::Gdi::HGDIOBJ(bmp.0));
    let _ = AlphaBlend(
        hdc,
        cx - size / 2,
        cy - size / 2,
        size,
        size,
        dc,
        0,
        0,
        size,
        size,
        BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        },
    );
    let _ = SelectObject(dc, old);
    let _ = DeleteDC(dc);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bmp.0));
}

/// Owner-drawn toolbar button: own thin-outline SVG icon recoloured
/// per theme accent (blue/green/purple/orange/teal, demo variants)
/// (~38px, no IDM assets) + full label below. Disabled buttons are
/// greyed like the owner light reference; Start/Stop Queue carry a
/// small dropdown triangle at the right.
unsafe fn draw_toolbar_button(lparam: LPARAM) -> LRESULT {
    // DRAWITEMSTRUCT x64: CtlType4 CtlID4 itemID4 itemAction4 itemState4
    // pad4 hwndItem8 hDC8 rcItem16 itemData8
    let base = lparam.0 as *const u8;
    let ctl_id = *(base.add(4) as *const u32) as usize;
    let state_bits = *(base.add(16) as *const u32);
    let hdc = windows::Win32::Graphics::Gdi::HDC(*(base.add(32) as *const isize) as *mut _);
    let rc = *(base.add(40) as *const RECT);
    let pal = palette();
    let bg = CreateSolidBrush(COLORREF(Palette::colorref(pal.surface)));
    let _ = FillRect(hdc, &rc, bg);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
    let pressed = state_bits & 0x0001 != 0; // ODS_SELECTED
    let disabled = state_bits & 0x0004 != 0; // ODS_DISABLED
    let o = if pressed { 1 } else { 0 };
    let is_queue = ctl_id == ID_RESUME_ALL || ctl_id == ID_STOP_QUEUE;
    let cx = (rc.left + rc.right) / 2 - if is_queue { 9 } else { 0 } + o;
    let cy = rc.top + 27 + o;
    // Own SVG icon, rendered (greyed when disabled), centred; queue
    // buttons keep the small dropdown triangle at the right.
    if let Some(idx) = TOOLBAR.iter().position(|(_, id, _)| *id == ctl_id) {
        draw_svg_icon(
            hdc,
            cx,
            cy,
            38,
            TOOLBAR_ICONS[settings().theme.min(4) as usize][idx],
            disabled,
        );
    }
    if is_queue {
        let brush = CreateSolidBrush(COLORREF(Palette::colorref(if disabled {
            pal.muted
        } else {
            pal.text
        })));
        let pen = CreatePen(PS_SOLID, 1, COLORREF(Palette::colorref(pal.text)));
        let ob = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
        let op = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
        let tri = [
            POINT {
                x: rc.right - 16,
                y: cy - 2,
            },
            POINT {
                x: rc.right - 6,
                y: cy - 2,
            },
            POINT {
                x: rc.right - 11,
                y: cy + 4,
            },
        ];
        let _ = Polygon(hdc, &tri);
        let _ = SelectObject(hdc, ob);
        let _ = SelectObject(hdc, op);
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
    }
    // Full label below icon — no ellipsis; widths fit (see TOOLBAR).
    let label = TOOLBAR
        .iter()
        .find(|(_, id, _)| *id == ctl_id)
        .map(|(l, _, _)| *l)
        .unwrap_or("");
    let mut text = wide(label);
    let text_len = text.len().saturating_sub(1);
    SetTextColor(
        hdc,
        COLORREF(Palette::colorref(if disabled {
            pal.muted
        } else {
            pal.text
        })),
    );
    SetBkMode(hdc, TRANSPARENT);
    let mut lrc = RECT {
        left: rc.left + 1,
        top: rc.bottom - 24,
        right: rc.right - 1,
        bottom: rc.bottom - 4,
    };
    let _ = DrawTextW(
        hdc,
        &mut text[..text_len],
        &mut lrc,
        DT_CENTER | DT_SINGLELINE,
    );
    LRESULT(1)
}

fn show_tip_of_day() {
    let mut day = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as usize)
        .unwrap_or(0);
    loop {
        let r = unsafe { dialogs::show_generic(catalog::tip_of_day(day)) };
        if r.button == Some(0) {
            day += 1;
        } else {
            break;
        }
    }
}

unsafe fn on_create(hwnd: HWND) {
    let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    // Custom menu strip: native menu bar cannot be recoloured and
    // stayed white in dark mode (owner screenshot). Popup menus are
    // still the build_menu() tree, opened from the strip buttons.
    MENU_ROOT_RAW.store(build_menu().0 as usize, Ordering::Relaxed);
    for (i, (label, _)) in MENU_LABELS.iter().enumerate() {
        let btn = create_child(
            w!("BUTTON"),
            label,
            WINDOW_STYLE(BS_OWNERDRAW as u32),
            ID_MENU_BASE + i,
            hwnd,
            hinstance,
        );
        set_font(btn);
        set_hwnd(&MENU_HWNDS[i], btn);
    }

    for (i, (label, id, _)) in TOOLBAR.iter().enumerate() {
        let (label, id) = (*label, *id);
        let btn = create_child(
            w!("BUTTON"),
            label,
            WINDOW_STYLE(BS_OWNERDRAW as u32),
            id,
            hwnd,
            hinstance,
        );
        set_font(btn);
        set_hwnd(&TOOLBAR_HWNDS[i], btn);
    }
    // "Categories" header strip with X close, like the reference.
    let cat_label = create_child(
        w!("STATIC"),
        "Categories",
        WINDOW_STYLE(0),
        0,
        hwnd,
        hinstance,
    );
    set_font(cat_label);
    set_hwnd(&CATEGORIES_LABEL_RAW, cat_label);
    let cat_close = create_child(
        w!("BUTTON"),
        "x",
        WINDOW_STYLE(BS_OWNERDRAW as u32),
        ID_CAT_CLOSE,
        hwnd,
        hinstance,
    );
    set_hwnd(&CATEGORIES_CLOSE_RAW, cat_close);
    set_hwnd(
        &CATEGORY_HWND_RAW,
        create_child(
            w!("SysTreeView32"),
            "",
            // TVS_HASBUTTONS|HASLINES|LINESATROOT|SHOWSELALWAYS
            WINDOW_STYLE(0x0001 | 0x0002 | 0x0004 | 0x0020) | WS_VSCROLL | WS_BORDER,
            ID_CATEGORIES,
            hwnd,
            hinstance,
        ),
    );
    set_font(CATEGORY_HWND());
    rebuild_category_list();

    set_hwnd(
        &TABLE_HWND_RAW,
        create_child(
            w!("SysListView32"),
            "",
            WINDOW_STYLE(LVS_REPORT | LVS_SHOWSELALWAYS) | WS_BORDER,
            ID_TABLE,
            hwnd,
            hinstance,
        ),
    );
    set_font(TABLE_HWND());
    // No LVS_EX_GRIDLINES: native lines are bright system colour;
    // draw_table_grid paints dim palette lines instead.
    send_msg(
        TABLE_HWND(),
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        None,
        Some(LPARAM(LVS_EX_FULLROWSELECT as isize)),
    );
    install_table_row_height();
    // LVM_GETHEADER=0x101F
    let header = HWND(send_msg(TABLE_HWND(), 0x101F, None, None).0 as *mut _);
    set_hwnd(&HEADER_HWND_RAW, header);
    subclass(header, Some(header_proc), &HEADER_OLD_PROC);
    subclass(TABLE_HWND(), Some(table_proc), &TABLE_OLD_PROC);
    for (i, (title, width)) in COLUMNS.iter().enumerate() {
        let mut text = wide(title);
        let col = LVCOLUMNW {
            mask: windows::Win32::UI::Controls::LVCF_TEXT
                | windows::Win32::UI::Controls::LVCF_WIDTH
                | windows::Win32::UI::Controls::LVCF_FMT,
            fmt: LVCFMT_LEFT,
            cx: *width,
            pszText: windows::core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        send_msg(
            TABLE_HWND(),
            LVM_INSERTCOLUMNW,
            Some(WPARAM(i)),
            Some(LPARAM(&col as *const _ as isize)),
        );
    }

    set_hwnd(
        &STATUS_HWND_RAW,
        create_child(
            w!("msctls_statusbar32"),
            "",
            WINDOW_STYLE(0),
            ID_STATUS,
            hwnd,
            hinstance,
        ),
    );
    set_font(STATUS_HWND());
    apply_column_mask();
    SetTimer(hwnd, TIMER_ID, 500, None);
    if settings().show_tips {
        // Post so the main window paints first.
        let _ = PostMessageW(hwnd, WM_COMMAND, WPARAM(ID_TIPS), LPARAM(0));
    }
    layout(hwnd);
    refresh_table();
}

unsafe fn layout(hwnd: HWND) {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let (w, h) = (rect.right, rect.bottom);
    let toolbar_h = MENU_H + TOOLBAR_H;
    let status_h = 24;
    // Wide enough for "Main download queue" fully (v0.6.1 truncated
    // it at 152px); header strip sits above the tree.
    let tree_w = if CATEGORIES_VISIBLE.load(Ordering::Relaxed) {
        196
    } else {
        0
    };
    // Custom menu strip across the very top.
    let mut menu_x = 2;
    for (i, raw) in MENU_HWNDS.iter().enumerate() {
        let btn = hwnd_of(raw);
        let bw = MENU_LABELS[i].1;
        if !btn.is_invalid() {
            let _ = MoveWindow(btn, menu_x, 0, bw, MENU_H, true);
        }
        menu_x += bw;
    }
    // Toolbar buttons below the menu strip (per-button widths so
    // "Delete Completed" fits in full).
    let mut btn_x = 2;
    for (i, raw) in TOOLBAR_HWNDS.iter().enumerate() {
        let btn = hwnd_of(raw);
        let btn_w = TOOLBAR[i].2;
        if !btn.is_invalid() {
            let _ = MoveWindow(btn, btn_x, MENU_H + 2, btn_w, TOOLBAR_H - 4, true);
        }
        btn_x += btn_w;
    }
    let body_y = toolbar_h;
    let body_h = (h - toolbar_h - status_h).max(50);
    let cat_show = if tree_w > 0 { SW_SHOW } else { SW_HIDE };
    for raw in [&CATEGORIES_LABEL_RAW, &CATEGORIES_CLOSE_RAW] {
        let _ = ShowWindow(hwnd_of(raw), cat_show);
    }
    let _ = ShowWindow(CATEGORY_HWND(), cat_show);
    if tree_w > 0 {
        let _ = MoveWindow(
            hwnd_of(&CATEGORIES_LABEL_RAW),
            6,
            body_y + 3,
            tree_w - 30,
            18,
            true,
        );
        let _ = MoveWindow(
            hwnd_of(&CATEGORIES_CLOSE_RAW),
            tree_w - 22,
            body_y + 2,
            18,
            18,
            true,
        );
        let _ = MoveWindow(
            CATEGORY_HWND(),
            2,
            body_y + 22,
            tree_w - 4,
            body_h - 24,
            true,
        );
    }
    let _ = MoveWindow(
        TABLE_HWND(),
        tree_w + 2,
        body_y + 2,
        (w - tree_w - 4).max(100),
        body_h - 4,
        true,
    );
    let _ = MoveWindow(STATUS_HWND(), 0, h - status_h, w, status_h, true);
}

unsafe fn set_status(text: &str) {
    let t = wide(text);
    send_msg(
        STATUS_HWND(),
        SB_SETTEXTW,
        Some(WPARAM(0)),
        Some(LPARAM(t.as_ptr() as isize)),
    );
}

fn visible_items() -> Vec<DownloadItem> {
    let app = state();
    let filter = app
        .category_filter
        .lock()
        .map(|f| f.clone())
        .unwrap_or_default();
    let query = app
        .search_query
        .lock()
        .map(|q| q.clone())
        .unwrap_or_default();
    let status = app.status_filter.lock().map(|f| *f).unwrap_or_default();
    let sort = app.sort_spec.lock().map(|s| *s).unwrap_or_default();
    let order = app
        .queue_order
        .lock()
        .map(|o| o.clone())
        .unwrap_or_default();
    let items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
    let mut items: Vec<DownloadItem> = items
        .into_iter()
        .filter(|it| match filter.as_str() {
            "All Downloads" => true,
            "Unfinished" => it.status != DownloadStatus::Complete,
            "Finished" => it.status == DownloadStatus::Complete,
            other => it.category == other,
        })
        .filter(|it| status.matches(it.status))
        .filter(|it| dialog_logic::matches_search(it, &query))
        .collect();
    dialog_logic::apply_queue_order(&mut items, &order);
    dialog_logic::sort_items(&mut items, sort);
    items
}

/// All downloads in manual queue order (Resume All / Scheduler start
/// order, #87), regardless of the current list filter/sort.
fn queue_ordered_items() -> Vec<DownloadItem> {
    let app = state();
    let order = app
        .queue_order
        .lock()
        .map(|o| o.clone())
        .unwrap_or_default();
    let mut items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
    dialog_logic::apply_queue_order(&mut items, &order);
    items
}

/// Built-in + custom category names (#7/#30).
fn all_category_names() -> Vec<String> {
    let mut names: Vec<String> = PROP_CATEGORIES.iter().map(|n| n.to_string()).collect();
    if let Ok(customs) = state().custom_categories.lock() {
        names.extend(customs.iter().cloned());
    }
    names
}

/// Nested Categories tree matching the owner reference:
/// All Downloads / Unfinished / Finished (each with subcategories),
/// Grabber projects, Queues (Main download queue, Synchronization).
unsafe fn rebuild_category_list() {
    // TVM_DELETEITEM=0x1101 (TVI_ROOT=-0x10000), TVM_INSERTITEMW=0x1132,
    // TVM_EXPAND=0x1102 (TVE_EXPAND=2), TVM_SELECTITEM=0x110B (TVGN_CARET=9)
    send_msg(CATEGORY_HWND(), 0x1101, None, Some(LPARAM(-65536)));
    let subs = ["Compressed", "Documents", "Music", "Programs", "Video"];
    let customs: Vec<String> = state()
        .custom_categories
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let mut filters: Vec<String> = Vec::new();
    let mut insert = |parent: isize, label: &str, filter: &str| -> isize {
        let idx = filters.len();
        filters.push(filter.to_string());
        let mut text = wide(label);
        // TVITEMW layout via raw struct mirror (mask, hItem, state,
        // stateMask, pszText, cchTextMax, iImage, iSelectedImage,
        // cChildren, lParam)
        #[repr(C)]
        struct TvItem {
            mask: u32,
            h_item: isize,
            state: u32,
            state_mask: u32,
            psz_text: *mut u16,
            cch_text_max: i32,
            i_image: i32,
            i_selected_image: i32,
            c_children: i32,
            l_param: isize,
        }
        #[repr(C)]
        struct TvInsert {
            h_parent: isize,
            h_insert_after: isize,
            item: TvItem,
        }
        let ins = TvInsert {
            h_parent: parent,
            h_insert_after: -65534, // TVI_LAST
            item: TvItem {
                // TVIF_TEXT | TVIF_PARAM | TVIF_IMAGE | TVIF_SELECTEDIMAGE
                mask: 0x0001 | 0x0004 | 0x0002 | 0x0020,
                h_item: 0,
                state: 0,
                state_mask: 0,
                psz_text: text.as_mut_ptr(),
                cch_text_max: 0,
                i_image: tree_icon_index(label),
                i_selected_image: tree_icon_index(label),
                c_children: 0,
                l_param: idx as isize,
            },
        };
        send_msg(
            CATEGORY_HWND(),
            0x1132,
            None,
            Some(LPARAM(&ins as *const _ as isize)),
        )
        .0
    };
    let filter = state()
        .category_filter
        .lock()
        .map(|f| f.clone())
        .unwrap_or_default();
    let mut selected: isize = 0;
    for root in ["All Downloads", "Unfinished", "Finished"] {
        let h = insert(0, root, root);
        if filter == root {
            selected = h;
        }
        for sub in subs {
            let f = if root == "All Downloads" { sub } else { root };
            let hc = insert(h, sub, f);
            if root == "All Downloads" && filter == sub {
                selected = hc;
            }
        }
        if root == "All Downloads" {
            for c in &customs {
                let hc = insert(h, c, c);
                if &filter == c {
                    selected = hc;
                }
            }
        }
        // Reference: only All Downloads starts expanded;
        // Unfinished / Finished stay collapsed.
        if root == "All Downloads" {
            send_msg(CATEGORY_HWND(), 0x1102, Some(WPARAM(2)), Some(LPARAM(h)));
        }
    }
    let g = insert(0, "Grabber projects", "All Downloads");
    let _ = g;
    let q = insert(0, "Queues", "All Downloads");
    insert(q, "Main download queue", "All Downloads");
    insert(q, "Synchronization", "All Downloads");
    // Grabber projects / Queues start collapsed (reference).
    if let Ok(mut f) = TREE_FILTERS.lock() {
        *f = filters;
    }
    if selected != 0 {
        send_msg(
            CATEGORY_HWND(),
            0x110B,
            Some(WPARAM(9)),
            Some(LPARAM(selected)),
        );
    }
}

/// #2: hide columns by zero width, restore defaults for shown ones.
unsafe fn apply_column_mask() {
    use windows::Win32::UI::Controls::LVM_SETCOLUMNWIDTH;
    let mask = state()
        .column_mask
        .lock()
        .map(|m| m.clone())
        .unwrap_or_default();
    for (i, (_, width)) in COLUMNS.iter().enumerate() {
        let visible = mask.get(i).copied().unwrap_or(true);
        send_msg(
            TABLE_HWND(),
            LVM_SETCOLUMNWIDTH,
            Some(WPARAM(i)),
            Some(LPARAM(if visible { *width as isize } else { 0 })),
        );
    }
}

unsafe fn refresh_table() {
    let app = state();
    let items = visible_items();
    let live = app.live.lock().map(|l| l.clone()).unwrap_or_default();
    send_msg(TABLE_HWND(), LVM_DELETEALLITEMS, None, None);
    let mut total_speed = 0.0f64;
    for (row, item) in items.iter().enumerate() {
        let lp = live.get(&item.id.0);
        let downloaded = lp.map(|l| l.downloaded).unwrap_or(item.downloaded);
        let raw_total = lp.and_then(|l| l.total).or(item.size);
        let speed = lp.map(|l| l.speed).unwrap_or(0.0);
        total_speed += speed;
        let status = lp
            .map(|l| l.status.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| item.status.as_str().to_string());
        let st = if status == "Complete" {
            DownloadStatus::Complete
        } else {
            item.status
        };
        let total = jdm_core::effective_total(downloaded, raw_total, st);
        let percent = if st == DownloadStatus::Complete {
            format!("{status} (100.0%)")
        } else {
            match total {
                Some(t) if t > 0 => {
                    format!("{status} ({:.1}%)", downloaded as f64 / t as f64 * 100.0)
                }
                _ => status,
            }
        };
        let eta = match total {
            Some(t) if t > downloaded => format_eta(t - downloaded, speed),
            _ => "--:--".to_string(),
        };
        let cells: [String; 8] = [
            item.file_name.clone(),
            String::new(),
            total.map(format_size).unwrap_or_else(|| "-".into()),
            percent,
            eta,
            if speed > 0.0 {
                format_speed(speed)
            } else {
                "-".into()
            },
            if item.last_try_unix > 0 {
                item.last_try_unix.to_string()
            } else {
                "-".into()
            },
            item.description.clone(),
        ];
        let mut first = wide(&cells[0]);
        let lv = LVITEMW {
            mask: windows::Win32::UI::Controls::LVIF_TEXT
                | windows::Win32::UI::Controls::LVIF_IMAGE,
            iItem: row as i32,
            iSubItem: 0,
            iImage: -1,
            pszText: windows::core::PWSTR(first.as_mut_ptr()),
            lParam: LPARAM(item.id.0 as isize),
            ..Default::default()
        };
        send_msg(
            TABLE_HWND(),
            LVM_INSERTITEMW,
            None,
            Some(LPARAM(&lv as *const _ as isize)),
        );
        for (col, cell) in cells.iter().enumerate().skip(1) {
            let mut text = wide(cell);
            let sub = LVITEMW {
                iItem: row as i32,
                iSubItem: col as i32,
                pszText: windows::core::PWSTR(text.as_mut_ptr()),
                ..Default::default()
            };
            send_msg(
                TABLE_HWND(),
                LVM_SETITEMTEXTW,
                Some(WPARAM(row)),
                Some(LPARAM(&sub as *const _ as isize)),
            );
        }
    }
    update_toolbar_state();
    // Owner rejected count/total/speed/Ready status elements
    // (2026-12-29); only the version stays.
    let _ = total_speed;
    set_status(&format!("JDM v{}", jdm_core::VERSION));
}

/// Grey out toolbar buttons with nothing to act on, like the
/// reference (Resume/Stop/Stop All/Delete grey on an empty list).
unsafe fn update_toolbar_state() {
    let items = state().items.lock().map(|i| i.clone()).unwrap_or_default();
    let resumable = items.iter().any(|i| {
        matches!(
            i.status,
            DownloadStatus::Paused
                | DownloadStatus::Stopped
                | DownloadStatus::Error
                | DownloadStatus::Queued
        )
    });
    let active = items.iter().any(|i| {
        matches!(
            i.status,
            DownloadStatus::Downloading | DownloadStatus::Probing
        )
    });
    for (i, (_, id, _)) in TOOLBAR.iter().enumerate() {
        let enabled = match *id {
            ID_RESUME => resumable,
            ID_STOP | ID_STOP_ALL => active,
            ID_DELETE => !items.is_empty(),
            _ => true,
        };
        let btn = hwnd_of(&TOOLBAR_HWNDS[i]);
        if !btn.is_invalid() {
            let _ = EnableWindow(btn, enabled);
            let _ = InvalidateRect(btn, None, true);
        }
    }
}

unsafe fn selected_download_id() -> Option<i64> {
    let idx = send_msg(
        TABLE_HWND(),
        LVM_GETNEXTITEM,
        Some(WPARAM(usize::MAX)),
        Some(LPARAM(LVNI_SELECTED as isize)),
    )
    .0;
    if idx < 0 {
        return None;
    }
    visible_items().get(idx as usize).map(|it| it.id.0)
}

/// Snapshot for the Progress dialog: stored item + live progress.
pub(crate) fn download_snapshot(id: i64) -> Option<(DownloadItem, Option<LiveProgress>)> {
    let app = state();
    let item = app
        .items
        .lock()
        .ok()?
        .iter()
        .find(|i| i.id.0 == id)
        .cloned()?;
    let live = app.live.lock().ok().and_then(|l| l.get(&id).cloned());
    Some((item, live))
}

pub(crate) fn stop_download(id: i64) {
    let app = state();
    if let Ok(cancels) = app.cancels.lock() {
        if let Some(c) = cancels.get(&id) {
            c.store(true, Ordering::Relaxed);
        }
    };
}

pub(crate) fn resume_download(id: i64) {
    let app = state();
    let item = app
        .items
        .lock()
        .ok()
        .and_then(|items| items.iter().find(|i| i.id.0 == id).cloned());
    if let Some(item) = item {
        start_download(item);
    }
}

/// Queue an auth prompt (catalog #32/#33) for the UI thread after
/// HTTP 401/407. Prompted once per download so it cannot loop while
/// the engine still sends no Authorization header.
fn queue_auth_prompt(id: i64, url: &str, proxy: bool) {
    let app = state();
    if let Ok(mut prompted) = app.auth_prompted.lock() {
        if !prompted.insert(id) {
            return;
        }
    }
    if let Ok(mut pending) = app.pending_auth.lock() {
        pending.push_back((id, url.to_string(), proxy));
    };
}

fn start_download(item: DownloadItem) {
    let app = state();
    let id = item.id.0;
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut cancels) = app.cancels.lock() {
        cancels.insert(id, Arc::clone(&cancel));
    }
    std::thread::spawn(move || {
        let app = state();
        let dest = PathBuf::from(&item.folder).join(&item.file_name);
        let set_live = |downloaded: u64, total: Option<u64>, speed: f64, status: &str| {
            if let Ok(mut live) = app.live.lock() {
                live.insert(
                    id,
                    LiveProgress {
                        downloaded,
                        total,
                        speed,
                        status: status.to_string(),
                        segments: Vec::new(),
                    },
                );
            }
        };
        // Speed limit / proxy / auth from Options via the local
        // adapter (crate::engine_adapter), converted into the
        // engine's DownloadOptions fields. Built before probing so
        // proxy/auth apply to the probe too.
        let mut ui = settings();
        // #89 timed speed limit: stricter cap inside its window,
        // applied to downloads starting now.
        {
            let now = unsafe { GetLocalTime() };
            ui.speed_limit_kbps = dialog_logic::effective_speed_limit_kbps(
                ui.speed_limit_kbps,
                ui.timed_limit_enabled,
                ui.timed_limit_start,
                ui.timed_limit_stop,
                ui.timed_limit_kbps,
                now.wHour * 60 + now.wMinute,
            );
        }
        let host = crate::grabber::host_of(&item.url).unwrap_or_default();
        let (auth, proxy_auth) = app
            .session_auth
            .lock()
            .map(|map| (map.get(&host).cloned(), map.get("proxy").cloned()))
            .unwrap_or((None, None));
        let adapter = EngineAdapterOptions::from_settings(&ui, item.connections, auth, proxy_auth);
        let warnings = adapter.unenforced_warnings(&ui);
        if !warnings.is_empty() {
            unsafe { set_status(&format!("Note: {}", warnings.join("; "))) };
        }
        let opts = jdm_engine::DownloadOptions {
            connections: adapter.connections,
            cancel: Arc::clone(&cancel),
            proxy: match &adapter.proxy {
                crate::engine_adapter::ProxyConfig::Manual { host, port, auth } => {
                    Some(jdm_engine::ProxyConfig {
                        kind: jdm_engine::ProxyKind::Http,
                        host: host.clone(),
                        port: *port,
                        username: auth.as_ref().map(|c| c.username.clone()),
                        password: auth.as_ref().map(|c| c.password.clone()),
                    })
                }
                _ => None,
            },
            use_system_proxy: matches!(adapter.proxy, crate::engine_adapter::ProxyConfig::System),
            username: adapter.auth.as_ref().map(|c| c.username.clone()),
            password: adapter.auth.as_ref().map(|c| c.password.clone()),
            speed_limit_bps: adapter.speed_limit_bps,
            ..Default::default()
        };
        set_live(item.downloaded, item.size, 0.0, "Probing");
        match jdm_engine::probe_with_options(&item.url, &opts) {
            Ok(p) => {
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_probe(item.id, p.content_length, p.resumable);
                    if let Some(name) = &p.file_name {
                        let clean = jdm_core::sanitize_file_name(name);
                        if clean != item.file_name {
                            let _ = store.update_file_name(item.id, &clean);
                        }
                    }
                }
                app.refresh_items();
            }
            Err(jdm_engine::EngineError::Http { status, .. }) if status == 401 || status == 407 => {
                set_live(item.downloaded, item.size, 0.0, "Authentication required");
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_progress(item.id, item.downloaded, DownloadStatus::Error);
                }
                app.refresh_items();
                queue_auth_prompt(id, &item.url, status == 407);
                return;
            }
            Err(e) => {
                set_live(item.downloaded, item.size, 0.0, &format!("Error: {e}"));
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_progress(item.id, item.downloaded, DownloadStatus::Error);
                }
                app.refresh_items();
                return;
            }
        }
        let app2 = Arc::clone(&app);
        let result = jdm_engine::download_ex(&item.url, &dest, &opts, |info| {
            if let Ok(mut live) = app2.live.lock() {
                live.insert(
                    id,
                    LiveProgress {
                        downloaded: info.downloaded,
                        total: info.total,
                        speed: info.speed,
                        status: "Downloading".into(),
                        segments: info.segments,
                    },
                );
            }
        });
        match result {
            Ok(out) => {
                let total = out.total.or(Some(out.downloaded));
                if let Ok(mut live) = app.live.lock() {
                    let segs = live
                        .get(&id)
                        .map(|l| l.segments.clone())
                        .unwrap_or_default();
                    live.insert(
                        id,
                        LiveProgress {
                            downloaded: out.downloaded,
                            total,
                            speed: 0.0,
                            status: "Complete".into(),
                            segments: segs,
                        },
                    );
                }
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_probe(item.id, total, out.resumable);
                    let _ =
                        store.update_progress(item.id, out.downloaded, DownloadStatus::Complete);
                }
            }
            Err(jdm_engine::EngineError::Http { status, .. }) if status == 401 || status == 407 => {
                let done = app
                    .live
                    .lock()
                    .ok()
                    .and_then(|l| l.get(&id).map(|p| p.downloaded))
                    .unwrap_or(0);
                set_live(done, item.size, 0.0, "Authentication required");
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_progress(item.id, done, DownloadStatus::Error);
                }
                queue_auth_prompt(id, &item.url, status == 407);
            }
            Err(jdm_engine::EngineError::Cancelled) => {
                let done = app
                    .live
                    .lock()
                    .ok()
                    .and_then(|l| l.get(&id).map(|p| p.downloaded))
                    .unwrap_or(0);
                set_live(done, item.size, 0.0, "Paused");
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_progress(item.id, done, DownloadStatus::Paused);
                }
            }
            Err(e) => {
                let done = app
                    .live
                    .lock()
                    .ok()
                    .and_then(|l| l.get(&id).map(|p| p.downloaded))
                    .unwrap_or(0);
                set_live(done, item.size, 0.0, &format!("Error: {e}"));
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_progress(item.id, done, DownloadStatus::Error);
                }
            }
        }
        app.refresh_items();
    });
}

/// Timer work besides the table refresh: completion/error balloons and
/// the scheduler start/stop edge trigger.
unsafe fn on_timer() {
    refresh_table();
    let app = state();
    let s = settings();
    // Balloons + sounds (#71) on transitions into Complete / Error.
    if s.toast_on_complete || s.toast_on_error || s.play_sounds {
        let live = app.live.lock().map(|l| l.clone()).unwrap_or_default();
        let names: HashMap<i64, String> = app
            .items
            .lock()
            .map(|items| {
                items
                    .iter()
                    .map(|i| (i.id.0, i.file_name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        if let Ok(mut prev) = app.prev_status.lock() {
            for (id, lp) in &live {
                let before = prev.get(id).cloned().unwrap_or_default();
                if before != lp.status {
                    let name = names.get(id).cloned().unwrap_or_default();
                    if lp.status == "Complete" && !before.is_empty() {
                        if s.toast_on_complete {
                            tray_balloon("Download complete", &name, false);
                        }
                        if dialog_logic::should_play_sound(
                            s.play_sounds,
                            s.sound_on_complete,
                            s.sound_on_error,
                            dialog_logic::SoundEvent::Complete,
                        ) {
                            play_event_sound(false);
                        }
                    } else if lp.status.starts_with("Error") && !before.is_empty() {
                        if s.toast_on_error {
                            tray_balloon(
                                "Download failed",
                                &format!("{name}\n{}", lp.status),
                                true,
                            );
                        }
                        if dialog_logic::should_play_sound(
                            s.play_sounds,
                            s.sound_on_complete,
                            s.sound_on_error,
                            dialog_logic::SoundEvent::Error,
                        ) {
                            play_event_sound(true);
                        }
                    }
                    prev.insert(*id, lp.status.clone());
                }
            }
        }
    }
    // Scheduler edge trigger using local time.
    let sched = scheduler_settings();
    if sched.enabled {
        let now = GetLocalTime();
        let minute = now.wHour * 60 + now.wMinute;
        let active = sched.is_active(now.wDayOfWeek as u8, minute);
        let was = app.scheduler_was_active.lock().map(|w| *w).unwrap_or(false);
        if active && !was {
            // Resume queued/paused/error downloads up to the limit,
            // in manual queue order (#87).
            let items = queue_ordered_items();
            let mut started = 0u32;
            for item in items {
                if started >= sched.max_parallel {
                    break;
                }
                if item.status != DownloadStatus::Complete
                    && item.status != DownloadStatus::Downloading
                {
                    start_download(item);
                    started += 1;
                }
            }
            set_status(&format!("Scheduler: started {started} download(s)"));
        } else if !active && was {
            if let Ok(cancels) = app.cancels.lock() {
                for c in cancels.values() {
                    c.store(true, Ordering::Relaxed);
                }
            }
            set_status("Scheduler: stop time reached, downloads paused");
        }
        if let Ok(mut slot) = app.scheduler_was_active.lock() {
            *slot = active;
        }
    }
    // Auth prompts queued by worker threads (401/407). One at a
    // time, and never while another generic dialog is open.
    if !dialogs::generic_open() {
        let next = app.pending_auth.lock().ok().and_then(|mut q| q.pop_front());
        if let Some((id, url, proxy)) = next {
            let host = if proxy {
                let h = s.proxy_host.trim().to_string();
                if h.is_empty() {
                    "the proxy".to_string()
                } else {
                    h
                }
            } else {
                crate::grabber::host_of(&url).unwrap_or_else(|| "the site".into())
            };
            let answer = dialogs::show_generic(catalog::auth_prompt(&host, proxy));
            if answer.button == Some(0) && answer.fields.len() == 2 {
                let cred = Credentials {
                    username: answer.fields[0].clone(),
                    password: answer.fields[1].clone(),
                };
                if !cred.username.is_empty() {
                    let key = if proxy {
                        "proxy".to_string()
                    } else {
                        crate::grabber::host_of(&url).unwrap_or_default()
                    };
                    if let Ok(mut map) = app.session_auth.lock() {
                        map.insert(key, cred);
                    }
                    resume_download(id);
                }
            }
        }
    }
    // Phase 4 timer work. Skipped while a modal dialog is open (its
    // message loop still dispatches WM_TIMER): the checks simply run
    // on the next tick after it closes, so nothing is lost and
    // dialogs never stack.
    if !dialogs::generic_open() && !dialogs::countdown_open() {
        check_scheduled_starts();
        check_clipboard();
        check_queue_drain();
    }
}

/// Save folder for a category: Category Properties folder if set,
/// else the default download folder.
fn download_dir_for(category: &str) -> PathBuf {
    let app = state();
    if let Ok(store) = app.store.lock() {
        if let Ok(Some(folder)) = store.get_setting(&format!("cat.folder.{category}")) {
            if !folder.trim().is_empty() {
                return PathBuf::from(folder.trim());
            }
        }
    }
    download_dir()
}

fn unique_file_name(folder: &Path, file_name: &str) -> String {
    if !folder.join(file_name).exists() {
        return file_name.to_string();
    }
    let (stem, ext) = match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
        _ => (file_name.to_string(), String::new()),
    };
    for n in 1..1000 {
        let candidate = format!("{stem} ({n}){ext}");
        if !folder.join(&candidate).exists() {
            return candidate;
        }
    }
    file_name.to_string()
}

/// Add one URL to the list and start it, with the duplicate-URL
/// (#29) and file-exists (#28) generic dialogs. Used by the Add
/// dialog and the Site Grabber. Returns true when added.
pub(crate) unsafe fn add_download_url(url: &str) -> bool {
    add_download_with(url, &AddOptions::default())
}

/// Per-add choices (#20 advanced, #21 batch, #23 import). Defaults
/// reproduce the plain Add dialog: auto category/folder, Options
/// connections, start now, prompt on duplicate/file-exists.
struct AddOptions {
    folder: Option<String>,
    category: Option<String>,
    connections: u32, // 0 = Options default
    description: String,
    start_now: bool,
    prompt: bool,
}

impl Default for AddOptions {
    fn default() -> Self {
        Self {
            folder: None,
            category: None,
            connections: 0,
            description: String::new(),
            start_now: true,
            prompt: true,
        }
    }
}

impl AddOptions {
    fn queued() -> Self {
        Self {
            start_now: false,
            prompt: false,
            ..Default::default()
        }
    }
}

unsafe fn add_download_with(url: &str, opts: &AddOptions) -> bool {
    let url = url.trim();
    if url.is_empty() {
        return false;
    }
    let app = state();
    let duplicate = app
        .items
        .lock()
        .map(|items| items.iter().any(|i| i.url == url))
        .unwrap_or(false);
    if duplicate {
        if !opts.prompt {
            return false; // batch/import: skip duplicates quietly
        }
        let answer = dialogs::show_generic(catalog::duplicate_url(url));
        if answer.button != Some(0) {
            return false;
        }
    }
    let mut file_name = jdm_core::file_name_from_url(url);
    // Category from the user's (possibly edited) extension lists,
    // unless #20 picked one explicitly.
    let category = match &opts.category {
        Some(category) => category.clone(),
        None => {
            let cats: Vec<CategoryProperties> = PROP_CATEGORIES
                .iter()
                .map(|name| match app.store.lock() {
                    Ok(store) => CategoryProperties::from_lookup(name, |k| {
                        store.get_setting(k).ok().flatten()
                    }),
                    Err(_) => CategoryProperties::defaults_for(name),
                })
                .collect();
            category_for_file(&file_name, &cats)
                .unwrap_or("General")
                .to_string()
        }
    };
    let folder = match &opts.folder {
        Some(folder) => PathBuf::from(folder),
        None => download_dir_for(&category),
    };
    let _ = std::fs::create_dir_all(&folder);
    let dest = folder.join(&file_name);
    if dest.exists() {
        if !opts.prompt {
            // Batch/import never overwrites: rename automatically.
            file_name = unique_file_name(&folder, &file_name);
        } else {
            let answer = dialogs::show_generic(catalog::file_exists(&file_name));
            match answer.button {
                Some(0) => {
                    // Overwrite: remove the old file and its resume state.
                    let _ = std::fs::remove_file(&dest);
                    let _ = std::fs::remove_file(jdm_engine::state_path_for(&dest));
                }
                Some(1) => file_name = unique_file_name(&folder, &file_name),
                Some(2) => {} // Resume: keep file + state, engine continues
                _ => return false,
            }
        }
    }
    let mut item = DownloadItem::new(
        url.to_string(),
        file_name,
        folder.to_string_lossy().into_owned(),
    );
    item.category = category;
    item.connections = if opts.connections == 0 {
        settings().connections
    } else {
        opts.connections.clamp(1, 32)
    };
    item.description = opts.description.clone();
    if let Ok(store) = app.store.lock() {
        if let Ok(new_id) = store.insert_download(&item) {
            item.id = new_id;
        }
    }
    app.refresh_items();
    if item.id.0 > 0 {
        if opts.start_now {
            start_download(item);
        }
        refresh_table();
        true
    } else {
        false
    }
}

unsafe fn add_url_dialog(parent: HWND) {
    register_dialog_class(w!("JDMAddUrlDialog"), Some(add_url_proc));
    let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    if let Ok(hwnd) = create_window_ex(
        WINDOW_EX_STYLE(0),
        w!("JDMAddUrlDialog"),
        w!("Add new download"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        560,
        170,
        Some(parent),
        None,
        Some(hinstance),
        None,
    ) {
        let label = create_child(w!("STATIC"), "URL:", WINDOW_STYLE(0), 0, hwnd, hinstance);
        let _ = MoveWindow(label, 14, 14, 520, 20, true);
        set_font(label);
        let edit = create_child(
            w!("EDIT"),
            "",
            WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            ID_URL_EDIT,
            hwnd,
            hinstance,
        );
        let _ = MoveWindow(edit, 14, 40, 520, 26, true);
        set_font(edit);
        let _ = SetFocus(edit);
        let ok = create_child(
            w!("BUTTON"),
            "Download Now",
            WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
            ID_URL_OK,
            hwnd,
            hinstance,
        );
        let _ = MoveWindow(ok, 330, 86, 130, 30, true);
        set_font(ok);
        let cancel = create_child(
            w!("BUTTON"),
            "Cancel",
            WINDOW_STYLE(BS_OWNERDRAW as u32),
            ID_URL_CANCEL,
            hwnd,
            hinstance,
        );
        let _ = MoveWindow(cancel, 470, 86, 80, 30, true);
        set_font(cancel);
    }
}

unsafe extern "system" fn add_url_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            if id == ID_URL_OK {
                if let Ok(edit) = GetDlgItem(hwnd, ID_URL_EDIT as i32) {
                    let mut buf = [0u16; 2048];
                    let len = GetWindowTextW(edit, &mut buf);
                    let url = String::from_utf16_lossy(&buf[..len.max(0) as usize])
                        .trim()
                        .to_string();
                    if !url.is_empty() {
                        add_download_url(&url);
                    }
                }
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            } else if id == ID_URL_CANCEL {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => ctl_color(msg, wparam, lparam),
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Phase 4 dialog handlers (catalog #2-#5, #7, #8, #11, #16, #20-#24,
// #27, #30, #31, #34, #36, #37, #41, #50, #68, #71, #74-#77, #87,
// #89, #91) + queue on-complete execution. Pure decisions live in
// crate::dialog_logic; these only bind Win32 + store + engine.
// ---------------------------------------------------------------------

unsafe fn play_event_sound(error: bool) {
    // MessageBeep: system sound, no audio file needed (#71).
    let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(if error {
        MB_ICONHAND
    } else {
        MB_ICONASTERISK
    });
}

fn update_settings(edit: impl FnOnce(&mut UiSettings)) {
    let mut s = settings();
    edit(&mut s);
    let _ = save_ui_settings(s.sanitized());
}

fn parse_yes_no(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "y" | "on" | "true" | "1" => Some(true),
        "no" | "n" | "off" | "false" | "0" => Some(false),
        _ => None,
    }
}

unsafe fn selected_item_or_message(hwnd: HWND, title: &str) -> Option<DownloadItem> {
    match selected_download_id().and_then(download_snapshot) {
        Some((item, _)) => Some(item),
        None => {
            message(hwnd, title, "Select a download first.");
            None
        }
    }
}

fn is_running(id: i64) -> bool {
    state()
        .live
        .lock()
        .map(|live| {
            live.get(&id)
                .map(|l| l.status == "Downloading" || l.status == "Probing")
                .unwrap_or(false)
        })
        .unwrap_or(false)
}

unsafe fn dlg_column_chooser(hwnd: HWND) {
    let app = state();
    let current = app
        .column_mask
        .lock()
        .map(|m| dialog_logic::column_visibility_text(&m))
        .unwrap_or_default();
    let answer = dialogs::show_generic(catalog::column_chooser(&current));
    let mask = match answer.button {
        Some(0) => match dialog_logic::parse_column_visibility(
            answer
                .fields
                .first()
                .map(|s| s.as_str())
                .unwrap_or_default(),
        ) {
            Ok(mask) => mask,
            Err(e) => {
                message(hwnd, "Column Chooser", &e);
                return;
            }
        },
        Some(1) => vec![true; dialog_logic::COLUMN_NAMES.len()],
        _ => return,
    };
    app.set_setting("ui.columns", &dialog_logic::serialize_column_mask(&mask));
    if let Ok(mut slot) = app.column_mask.lock() {
        *slot = mask;
    }
    apply_column_mask();
}

unsafe fn dlg_search(hwnd: HWND) {
    let app = state();
    let current = app
        .search_query
        .lock()
        .map(|q| q.clone())
        .unwrap_or_default();
    let answer = dialogs::show_generic(catalog::search_downloads(&current));
    match answer.button {
        Some(0) => {
            if let Ok(mut slot) = app.search_query.lock() {
                *slot = answer.fields.first().cloned().unwrap_or_default();
            }
        }
        Some(1) => {
            if let Ok(mut slot) = app.search_query.lock() {
                slot.clear();
            }
        }
        _ => return,
    }
    let _ = hwnd;
    refresh_table();
}

unsafe fn dlg_status_filter(hwnd: HWND) {
    let app = state();
    let current = app
        .status_filter
        .lock()
        .map(|f| f.label())
        .unwrap_or_else(|_| "All".into());
    let answer = dialogs::show_generic(catalog::status_filter(&current));
    let filter = match answer.button {
        Some(0) => match dialog_logic::parse_status_filter(
            answer
                .fields
                .first()
                .map(|s| s.as_str())
                .unwrap_or_default(),
        ) {
            Ok(f) => f,
            Err(e) => {
                message(hwnd, "Status Filter", &e);
                return;
            }
        },
        Some(1) => StatusFilter::All,
        _ => return,
    };
    if let Ok(mut slot) = app.status_filter.lock() {
        *slot = filter;
    }
    refresh_table();
}

unsafe fn dlg_sort_options(hwnd: HWND) {
    let app = state();
    let (key, dir) = app
        .sort_spec
        .lock()
        .map(|s| s.label())
        .unwrap_or_else(|_| ("queue".into(), "asc".into()));
    let answer = dialogs::show_generic(catalog::sort_options(&key, &dir));
    if answer.button != Some(0) {
        return;
    }
    match dialog_logic::parse_sort_spec(
        answer
            .fields
            .first()
            .map(|s| s.as_str())
            .unwrap_or_default(),
        answer.fields.get(1).map(|s| s.as_str()).unwrap_or_default(),
    ) {
        Ok(spec) => {
            if let Ok(mut slot) = app.sort_spec.lock() {
                *slot = spec;
            }
            refresh_table();
        }
        Err(e) => message(hwnd, "Sort Options", &e),
    }
}

unsafe fn dlg_new_category(hwnd: HWND) {
    let app = state();
    let answer = dialogs::show_generic(catalog::new_category());
    if answer.button != Some(0) {
        return;
    }
    let name = match dialog_logic::validate_category_name(
        answer
            .fields
            .first()
            .map(|s| s.as_str())
            .unwrap_or_default(),
        &all_category_names(),
    ) {
        Ok(name) => name,
        Err(e) => {
            message(hwnd, "New Category", &e);
            return;
        }
    };
    if let Ok(mut customs) = app.custom_categories.lock() {
        customs.push(name.clone());
        app.set_setting(
            "cat.custom",
            &dialog_logic::serialize_custom_categories(&customs),
        );
    }
    rebuild_category_list();
    set_status(&format!("Category \"{name}\" created"));
}

unsafe fn dlg_rename_category(hwnd: HWND) {
    let app = state();
    let customs = app
        .custom_categories
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let filter = app
        .category_filter
        .lock()
        .map(|f| f.clone())
        .unwrap_or_default();
    let current = if customs.iter().any(|c| c == &filter) {
        filter.clone()
    } else {
        customs.first().cloned().unwrap_or_default()
    };
    let answer = dialogs::show_generic(catalog::rename_category(&current, &customs));
    if answer.button != Some(0) {
        return;
    }
    let old = answer.fields.first().cloned().unwrap_or_default();
    let new_text = answer.fields.get(1).cloned().unwrap_or_default();
    match dialog_logic::rename_custom_category(&customs, &old, &new_text) {
        Ok(renamed) => {
            let new_name = renamed
                .iter()
                .find(|n| !customs.contains(n))
                .cloned()
                .unwrap_or_else(|| new_text.trim().to_string());
            // Downloads filed under the old name follow the rename.
            let items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
            for item in items
                .iter()
                .filter(|i| i.category.eq_ignore_ascii_case(&old))
            {
                app.set_setting(&format!("dl.category.{}", item.id.0), &new_name);
            }
            if let Ok(mut slot) = app.custom_categories.lock() {
                *slot = renamed.clone();
            }
            app.set_setting(
                "cat.custom",
                &dialog_logic::serialize_custom_categories(&renamed),
            );
            if filter.eq_ignore_ascii_case(&old) {
                if let Ok(mut slot) = app.category_filter.lock() {
                    *slot = new_name.clone();
                }
            }
            app.refresh_items();
            rebuild_category_list();
            refresh_table();
            set_status(&format!("Category renamed to \"{new_name}\""));
        }
        Err(e) => message(hwnd, "Rename Category", &e),
    }
}

unsafe fn dlg_new_queue() {
    let answer = dialogs::show_generic(catalog::new_queue());
    if answer.button == Some(0) {
        dialogs::show_queue_properties();
    }
}

unsafe fn dlg_move_download(hwnd: HWND) {
    let Some(item) = selected_item_or_message(hwnd, "Move Download") else {
        return;
    };
    if is_running(item.id.0) {
        message(
            hwnd,
            "Move Download",
            "Stop this download first, then move it. Resume will continue it from the new folder.",
        );
        return;
    }
    let answer = dialogs::show_generic(catalog::move_download(&item.file_name, &item.folder));
    if answer.button != Some(0) {
        return;
    }
    let folder = match dialog_logic::validate_folder_path(
        answer
            .fields
            .first()
            .map(|s| s.as_str())
            .unwrap_or_default(),
    ) {
        Ok(folder) => folder,
        Err(e) => {
            message(hwnd, "Move Download", &e);
            return;
        }
    };
    let dest_dir = PathBuf::from(&folder);
    if let Err(e) = std::fs::create_dir_all(&dest_dir) {
        message(
            hwnd,
            "Move Download",
            &format!("Could not create folder {folder}:\n{e}"),
        );
        return;
    }
    let from = PathBuf::from(&item.folder).join(&item.file_name);
    let to = dest_dir.join(&item.file_name);
    if from != to {
        if to.exists() {
            message(
                hwnd,
                "Move Download",
                &format!("\"{}\" already exists in {folder}.", item.file_name),
            );
            return;
        }
        if from.exists() {
            // rename first (same drive), copy+delete across drives.
            if std::fs::rename(&from, &to).is_err() {
                match std::fs::copy(&from, &to) {
                    Ok(_) => {
                        let _ = std::fs::remove_file(&from);
                    }
                    Err(e) => {
                        message(
                            hwnd,
                            "Move Download",
                            &format!("Moving the file failed:\n{e}"),
                        );
                        return;
                    }
                }
            }
            // Resume state travels with the file.
            let state_from = jdm_engine::state_path_for(&from);
            if state_from.exists() {
                let state_to = jdm_engine::state_path_for(&to);
                if std::fs::rename(&state_from, &state_to).is_err()
                    && std::fs::copy(&state_from, &state_to).is_ok()
                {
                    let _ = std::fs::remove_file(&state_from);
                }
            }
        }
    }
    let app = state();
    app.set_setting(&format!("dl.folder.{}", item.id.0), &folder);
    app.refresh_items();
    refresh_table();
    set_status(&format!("Moved {} to {folder}", item.file_name));
}

unsafe fn dlg_add_advanced(hwnd: HWND) {
    let answer = dialogs::show_generic(catalog::add_download_advanced());
    let start_now = match answer.button {
        Some(0) => true,
        Some(1) => false,
        _ => return,
    };
    let field = |i: usize| answer.fields.get(i).cloned().unwrap_or_default();
    let (url, folder, connections) =
        match dialog_logic::validate_add_advanced(&field(0), &field(1), &field(3)) {
            Ok(v) => v,
            Err(e) => {
                message(hwnd, "Add Download (Advanced)", &e);
                return;
            }
        };
    let category = if field(2).trim().is_empty() {
        None
    } else {
        match dialog_logic::resolve_category_name(&field(2), &all_category_names()) {
            Ok(c) => Some(c),
            Err(e) => {
                message(hwnd, "Add Download (Advanced)", &e);
                return;
            }
        }
    };
    if let Some(folder) = &folder {
        if let Err(e) = std::fs::create_dir_all(folder) {
            message(
                hwnd,
                "Add Download (Advanced)",
                &format!("Could not create folder {folder}:\n{e}"),
            );
            return;
        }
    }
    let added = add_download_with(
        &url,
        &AddOptions {
            folder,
            category,
            connections,
            description: field(4).trim().to_string(),
            start_now,
            prompt: true,
        },
    );
    if added && !start_now {
        set_status("Added to queue (not started)");
    }
}

unsafe fn dlg_add_batch(hwnd: HWND) {
    let answer = dialogs::show_generic(catalog::batch_pattern());
    if answer.button != Some(0) {
        return;
    }
    let urls = match dialog_logic::expand_batch_pattern(
        answer
            .fields
            .first()
            .map(|s| s.as_str())
            .unwrap_or_default(),
    ) {
        Ok(urls) => urls,
        Err(e) => {
            message(hwnd, "Batch Download", &e);
            return;
        }
    };
    // #22 preview before anything is added.
    let preview = dialogs::show_generic(catalog::batch_preview(&urls));
    let start_now = match preview.button {
        Some(0) => true,
        Some(1) => false,
        _ => return,
    };
    let opts = AddOptions {
        start_now,
        prompt: false,
        ..Default::default()
    };
    let added = urls
        .iter()
        .filter(|url| add_download_with(url, &opts))
        .count();
    message(
        hwnd,
        "Batch Download",
        &format!(
            "Added {added} of {} address(es){}.",
            urls.len(),
            if added < urls.len() {
                " (duplicates were skipped)"
            } else {
                ""
            }
        ),
    );
}

/// Read + parse a URL-list file and queue its addresses (#23/#24).
unsafe fn import_url_list_file(hwnd: HWND, path: &str) {
    let text = match std::fs::read_to_string(path.trim().trim_matches('"')) {
        Ok(text) => text,
        Err(e) => {
            message(
                hwnd,
                "Import URL List",
                &format!("Could not read {path}:\n{e}"),
            );
            return;
        }
    };
    let (urls, skipped) = dialog_logic::parse_url_list(&text);
    if urls.is_empty() {
        message(
            hwnd,
            "Import URL List",
            "No download addresses found in that file (one http/https/ftp address per line).",
        );
        return;
    }
    let opts = AddOptions::queued();
    let added = urls
        .iter()
        .filter(|url| add_download_with(url, &opts))
        .count();
    message(
        hwnd,
        "Import URL List",
        &format!(
            "Imported {added} of {} address(es) into the queue{}.{}",
            urls.len(),
            if added < urls.len() {
                " (duplicates skipped)"
            } else {
                ""
            },
            if skipped.is_empty() {
                String::new()
            } else {
                format!(
                    "\n{} line(s) were not addresses and were skipped.",
                    skipped.len()
                )
            }
        ),
    );
}

unsafe fn dlg_import_list(hwnd: HWND) {
    let answer = dialogs::show_generic(catalog::import_url_list());
    if answer.button == Some(0) {
        import_url_list_file(
            hwnd,
            answer
                .fields
                .first()
                .map(|s| s.as_str())
                .unwrap_or_default(),
        );
    }
}

unsafe fn dlg_export_import(hwnd: HWND) {
    let answer = dialogs::show_generic(catalog::import_export_selection());
    let path = answer
        .fields
        .first()
        .map(|s| s.trim().trim_matches('"').to_string())
        .unwrap_or_default();
    match answer.button {
        Some(0) => {
            if path.is_empty() {
                message(hwnd, "Export List", "Type the file path to export to.");
                return;
            }
            let urls: Vec<String> = visible_items().iter().map(|i| i.url.clone()).collect();
            match std::fs::write(&path, dialog_logic::serialize_url_list(&urls)) {
                Ok(()) => message(
                    hwnd,
                    "Export List",
                    &format!("Exported {} address(es) to {path}.", urls.len()),
                ),
                Err(e) => message(hwnd, "Export List", &format!("Writing {path} failed:\n{e}")),
            }
        }
        Some(1) => import_url_list_file(hwnd, &path),
        _ => {}
    }
}

unsafe fn dlg_save_path(hwnd: HWND) {
    let current = settings().download_folder;
    let answer = dialogs::show_generic(catalog::save_path_picker(&current));
    match answer.button {
        Some(0) => {
            let folder = match dialog_logic::validate_folder_path(
                answer
                    .fields
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or_default(),
            ) {
                Ok(folder) => folder,
                Err(e) => {
                    message(hwnd, "Save Path", &e);
                    return;
                }
            };
            if let Err(e) = std::fs::create_dir_all(&folder) {
                message(
                    hwnd,
                    "Save Path",
                    &format!("Could not create folder {folder}:\n{e}"),
                );
                return;
            }
            update_settings(|s| s.download_folder = folder.clone());
            set_status(&format!("Default save folder: {folder}"));
        }
        Some(1) => {
            update_settings(|s| s.download_folder = String::new());
            set_status("Default save folder: Downloads\\JDM");
        }
        _ => {}
    }
}

unsafe fn dlg_category_picker(hwnd: HWND) {
    let Some(item) = selected_item_or_message(hwnd, "Category Picker") else {
        return;
    };
    let available = all_category_names();
    let answer = dialogs::show_generic(catalog::category_picker(
        &item.file_name,
        &item.category,
        &available,
    ));
    if answer.button != Some(0) {
        return;
    }
    match dialog_logic::resolve_category_name(
        answer
            .fields
            .first()
            .map(|s| s.as_str())
            .unwrap_or_default(),
        &available,
    ) {
        Ok(category) => {
            let app = state();
            app.set_setting(&format!("dl.category.{}", item.id.0), &category);
            app.refresh_items();
            refresh_table();
            set_status(&format!("{} filed under {category}", item.file_name));
        }
        Err(e) => message(hwnd, "Category Picker", &e),
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

unsafe fn dlg_start_later(hwnd: HWND) {
    let Some(item) = selected_item_or_message(hwnd, "Start Later") else {
        return;
    };
    if item.status == DownloadStatus::Complete {
        message(hwnd, "Start Later", "This download is already complete.");
        return;
    }
    let answer = dialogs::show_generic(catalog::start_later(&item.file_name));
    if answer.button != Some(0) {
        return;
    }
    let now = GetLocalTime();
    let at = match dialog_logic::parse_start_later(
        answer
            .fields
            .first()
            .map(|s| s.as_str())
            .unwrap_or_default(),
        now_unix(),
        now.wHour * 60 + now.wMinute,
    ) {
        Ok(at) => at,
        Err(e) => {
            message(hwnd, "Start Later", &e);
            return;
        }
    };
    let app = state();
    if let Ok(mut starts) = app.scheduled_starts.lock() {
        starts.retain(|(id, _)| *id != item.id.0);
        starts.push((item.id.0, at));
        app.set_setting(
            "dl.start_later",
            &dialog_logic::serialize_scheduled_starts(&starts),
        );
    }
    let minutes = ((at - now_unix()) / 60).max(1);
    set_status(&format!(
        "{} will start in about {minutes} minute(s)",
        item.file_name
    ));
}

unsafe fn dlg_session_refresh(hwnd: HWND) {
    let Some(item) = selected_item_or_message(hwnd, "Refresh Session Link") else {
        return;
    };
    if is_running(item.id.0) {
        message(
            hwnd,
            "Refresh Session Link",
            "Stop this download first, then paste the fresh link.",
        );
        return;
    }
    let answer = dialogs::show_generic(catalog::session_refresh(&item.file_name, &item.url));
    if answer.button != Some(0) {
        return;
    }
    let new_url = answer
        .fields
        .first()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    match dialog_logic::validate_session_refresh(&item.url, &new_url) {
        Ok(warning) => {
            let app = state();
            app.set_setting(&format!("dl.url.{}", item.id.0), &new_url);
            app.refresh_items();
            if let Some(warning) = warning {
                message(hwnd, "Refresh Session Link", &warning);
            }
            resume_download(item.id.0);
            set_status(&format!("Resuming {} from the fresh link", item.file_name));
        }
        Err(e) => message(hwnd, "Refresh Session Link", &e),
    }
}

unsafe fn dlg_segment_detail(hwnd: HWND) {
    let Some(item) = selected_item_or_message(hwnd, "Segment Progress") else {
        return;
    };
    let (_, live) = download_snapshot(item.id.0).unwrap_or((item.clone(), None));
    let downloaded = live
        .as_ref()
        .map(|l| l.downloaded)
        .unwrap_or(item.downloaded);
    let total = live.as_ref().and_then(|l| l.total).or(item.size);
    let lines: Vec<String> = dialog_logic::segment_estimates(total, downloaded, item.connections)
        .iter()
        .enumerate()
        .map(|(i, (done, seg_total))| {
            format!(
                "Connection {}: {} of {}",
                i + 1,
                format_size(*done),
                seg_total
                    .map(format_size)
                    .unwrap_or_else(|| "unknown".into())
            )
        })
        .collect();
    dialogs::show_generic(catalog::segment_detail(&item.file_name, &lines));
}

unsafe fn dlg_speed_limit(hwnd: HWND) {
    let answer = dialogs::show_generic(catalog::progress_speed_limit(settings().speed_limit_kbps));
    let kbps = match answer.button {
        Some(0) => match dialog_logic::parse_speed_limit_kbps(
            answer
                .fields
                .first()
                .map(|s| s.as_str())
                .unwrap_or_default(),
        ) {
            Ok(v) => v,
            Err(e) => {
                message(hwnd, "Speed Limit", &e);
                return;
            }
        },
        Some(1) => 0,
        _ => return,
    };
    update_settings(|s| s.speed_limit_kbps = kbps);
    set_status(&if kbps == 0 {
        "Speed limit: unlimited".to_string()
    } else {
        format!("Speed limit: {kbps} KB/s for downloads started now")
    });
}

unsafe fn dlg_complete_actions(hwnd: HWND) {
    let Some(item) = selected_item_or_message(hwnd, "Complete Actions") else {
        return;
    };
    let answer = dialogs::show_generic(catalog::complete_actions(&item.file_name));
    match answer.button {
        Some(0) | Some(1) => {
            use windows::Win32::UI::Shell::ShellExecuteW;
            let target = if answer.button == Some(0) {
                PathBuf::from(&item.folder)
                    .join(&item.file_name)
                    .to_string_lossy()
                    .into_owned()
            } else {
                item.folder.clone()
            };
            let target_w = wide(&target);
            ShellExecuteW(
                hwnd,
                w!("open"),
                PCWSTR(target_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
        Some(2) => {
            let app = state();
            if let Ok(store) = app.store.lock() {
                let _ = store.delete_download(item.id);
            }
            app.refresh_items();
            refresh_table();
        }
        _ => {}
    }
}

unsafe fn dlg_site_logins() {
    let app = state();
    let mut logins: Vec<(String, String)> = app
        .session_auth
        .lock()
        .map(|map| {
            map.iter()
                .map(|(host, cred)| (host.clone(), cred.username.clone()))
                .collect()
        })
        .unwrap_or_default();
    logins.sort();
    let answer = dialogs::show_generic(catalog::site_logins(&dialog_logic::format_site_logins(
        &logins,
    )));
    if answer.button == Some(0) {
        if let Ok(mut map) = app.session_auth.lock() {
            map.clear();
        }
        set_status("Session logins cleared");
    }
}

unsafe fn dlg_sounds(hwnd: HWND) {
    loop {
        let s = settings();
        let answer = dialogs::show_generic(catalog::sounds_and_events(
            s.play_sounds,
            s.sound_on_complete,
            s.sound_on_error,
        ));
        match answer.button {
            Some(0) | Some(1) => {
                let on_complete = parse_yes_no(
                    answer
                        .fields
                        .first()
                        .map(|f| f.as_str())
                        .unwrap_or_default(),
                );
                let on_error =
                    parse_yes_no(answer.fields.get(1).map(|f| f.as_str()).unwrap_or_default());
                if on_complete.is_none() || on_error.is_none() {
                    message(
                        hwnd,
                        "Sounds and Events",
                        "Per-event choices must be yes or no.",
                    );
                    continue;
                }
                let master = answer.button == Some(0);
                update_settings(|s| {
                    s.play_sounds = master;
                    s.sound_on_complete = on_complete.unwrap_or(true);
                    s.sound_on_error = on_error.unwrap_or(true);
                });
                set_status(if master { "Sounds on" } else { "Sounds off" });
                return;
            }
            Some(2) => play_event_sound(false),
            _ => return,
        }
    }
}

unsafe fn dlg_language() {
    let answer = dialogs::show_generic(catalog::language_selection(&settings().language));
    let language = match answer.button {
        Some(0) => "English",
        Some(1) => "বাংলা",
        _ => return,
    };
    update_settings(|s| s.language = language.to_string());
    set_status(&format!(
        "Language: {language} (translation arrives with the language pack)"
    ));
}

unsafe fn dlg_hotkeys(hwnd: HWND) {
    let s = settings();
    let answer = dialogs::show_generic(catalog::hotkey_settings(&s.hotkey_add, s.hotkey_delete));
    if answer.button != Some(0) {
        return;
    }
    let letter = match dialog_logic::parse_hotkey_letter(
        answer
            .fields
            .first()
            .map(|f| f.as_str())
            .unwrap_or_default(),
    ) {
        Ok(letter) => letter,
        Err(e) => {
            message(hwnd, "Hotkey Settings", &e);
            return;
        }
    };
    let delete = match parse_yes_no(answer.fields.get(1).map(|f| f.as_str()).unwrap_or_default()) {
        Some(v) => v,
        None => {
            message(
                hwnd,
                "Hotkey Settings",
                "Delete key choice must be yes or no.",
            );
            return;
        }
    };
    update_settings(|s| {
        s.hotkey_add = letter.to_string();
        s.hotkey_delete = delete;
    });
    set_status(&format!("Add-download hotkey: Ctrl+{letter}"));
}

unsafe fn dlg_clipboard_settings() {
    let answer = dialogs::show_generic(catalog::clipboard_settings(settings().capture_clipboard));
    let watching = match answer.button {
        Some(0) => true,
        Some(1) => false,
        _ => return,
    };
    update_settings(|s| s.capture_clipboard = watching);
    // Do not prompt for whatever is already on the clipboard.
    if let Ok(mut last) = state().last_clipboard.lock() {
        *last = CLIPBOARD_SEED.to_string();
    }
    set_status(if watching {
        "Clipboard watching on"
    } else {
        "Clipboard watching off"
    });
}

unsafe fn dlg_video_settings(hwnd: HWND) {
    let s = settings();
    let answer = dialogs::show_generic(catalog::video_capture_settings(
        s.video_capture,
        s.video_min_mb,
        &s.video_formats,
    ));
    if answer.button != Some(0) {
        return;
    }
    let enabled = parse_yes_no(
        answer
            .fields
            .first()
            .map(|f| f.as_str())
            .unwrap_or_default(),
    );
    let min_mb = answer
        .fields
        .get(1)
        .and_then(|f| f.trim().parse::<u32>().ok());
    if enabled.is_none() || min_mb.is_none() {
        message(
            hwnd,
            "Video Capture Settings",
            "Enabled must be yes or no, and min size must be a number of MB.",
        );
        return;
    }
    let formats = dialog_logic::normalize_video_formats(
        answer.fields.get(2).map(|f| f.as_str()).unwrap_or_default(),
    );
    update_settings(|s| {
        s.video_capture = enabled.unwrap_or(true);
        s.video_min_mb = min_mb.unwrap_or(1);
        if !formats.is_empty() {
            s.video_formats = formats;
        }
    });
    set_status("Video capture settings saved");
}

unsafe fn dlg_video_panel(hwnd: HWND) {
    let answer = dialogs::show_generic(catalog::video_download_panel());
    if answer.button == Some(0) {
        dlg_video_settings(hwnd);
    }
}

unsafe fn dlg_queue_order(hwnd: HWND) {
    let Some(item) = selected_item_or_message(hwnd, "Queue Order") else {
        return;
    };
    loop {
        let ordered = queue_ordered_items();
        let total = ordered.len();
        let position = ordered
            .iter()
            .position(|i| i.id.0 == item.id.0)
            .unwrap_or(0);
        let answer = dialogs::show_generic(catalog::queue_order(&item.file_name, position, total));
        let dir = match answer.button {
            Some(0) => MoveDir::Up,
            Some(1) => MoveDir::Down,
            _ => return,
        };
        let app = state();
        let all_ids: Vec<i64> = ordered.iter().map(|i| i.id.0).collect();
        let current = app
            .queue_order
            .lock()
            .map(|o| o.clone())
            .unwrap_or_default();
        let moved = dialog_logic::move_in_order(&current, &all_ids, item.id.0, dir);
        app.set_setting("queue.order", &dialog_logic::serialize_id_list(&moved));
        if let Ok(mut slot) = app.queue_order.lock() {
            *slot = moved;
        }
        refresh_table();
    }
}

unsafe fn dlg_timed_limit(hwnd: HWND) {
    let s = settings();
    let answer = dialogs::show_generic(catalog::timed_speed_limit(
        s.timed_limit_enabled,
        &crate::settings::format_time_hhmm(s.timed_limit_start),
        &crate::settings::format_time_hhmm(s.timed_limit_stop),
        s.timed_limit_kbps,
    ));
    if answer.button != Some(0) {
        return;
    }
    let field = |i: usize| answer.fields.get(i).cloned().unwrap_or_default();
    let enabled = parse_yes_no(&field(0));
    let start = crate::settings::parse_time_hhmm(&field(1));
    let stop = crate::settings::parse_time_hhmm(&field(2));
    let kbps = dialog_logic::parse_speed_limit_kbps(&field(3)).ok();
    if enabled.is_none() || start.is_none() || stop.is_none() || kbps.is_none() {
        message(
            hwnd,
            "Timed Speed Limit",
            "Enabled must be yes or no, times must look like 23:00, and the limit must be KB/s.",
        );
        return;
    }
    update_settings(|s| {
        s.timed_limit_enabled = enabled.unwrap_or(false);
        s.timed_limit_start = start.unwrap_or(0);
        s.timed_limit_stop = stop.unwrap_or(0);
        s.timed_limit_kbps = kbps.unwrap_or(0);
    });
    set_status("Timed speed limit saved");
}

// --- Timer extras: start-later, clipboard watcher, queue drain ----

const CLIPBOARD_SEED: &str = "\u{0}jdm-clipboard-seed";

unsafe fn check_scheduled_starts() {
    let app = state();
    let starts = app
        .scheduled_starts
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    if starts.is_empty() {
        return;
    }
    let items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
    let startable: Vec<i64> = items
        .iter()
        .filter(|i| i.status != DownloadStatus::Complete && !is_running(i.id.0))
        .map(|i| i.id.0)
        .collect();
    let due = dialog_logic::due_scheduled_starts(&starts, now_unix(), &startable);
    // Drop entries that are due but no longer startable (complete /
    // deleted), keep future ones.
    let now = now_unix();
    let remaining: Vec<(i64, i64)> = starts
        .iter()
        .copied()
        .filter(|(id, at)| *at > now && items.iter().any(|i| i.id.0 == *id))
        .collect();
    if remaining.len() != starts.len() {
        app.set_setting(
            "dl.start_later",
            &dialog_logic::serialize_scheduled_starts(&remaining),
        );
        if let Ok(mut slot) = app.scheduled_starts.lock() {
            *slot = remaining;
        }
    }
    for id in due {
        resume_download(id);
    }
}

unsafe fn read_clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    if OpenClipboard(MAIN_HWND()).is_err() {
        return None;
    }
    let text = (|| {
        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        let global = HGLOBAL(handle.0);
        let ptr = GlobalLock(global) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let bytes = GlobalSize(global);
        let units = bytes / 2;
        let slice = std::slice::from_raw_parts(ptr, units);
        let end = slice.iter().position(|u| *u == 0).unwrap_or(units);
        let text = String::from_utf16_lossy(&slice[..end]);
        let _ = GlobalUnlock(global);
        // The clipboard owns the handle; it must not be freed here.
        Some(text)
    })();
    let _ = CloseClipboard();
    text
}

unsafe fn check_clipboard() {
    if !settings().capture_clipboard {
        return;
    }
    let Some(text) = read_clipboard_text() else {
        return;
    };
    let app = state();
    let mut last = match app.last_clipboard.lock() {
        Ok(last) => last,
        Err(_) => return,
    };
    if *last == CLIPBOARD_SEED {
        *last = text; // seed only; never prompt for old clipboard content
        return;
    }
    if *last == text {
        return;
    }
    *last = text.clone();
    drop(last);
    let Some(url) = dialog_logic::extract_clipboard_url(&text) else {
        return;
    };
    let already = app
        .items
        .lock()
        .map(|items| items.iter().any(|i| i.url == url))
        .unwrap_or(false);
    if already {
        return;
    }
    // #25 prompt; nothing downloads without the user's click.
    let answer = dialogs::show_generic(catalog::clipboard_detected(&url));
    if answer.button == Some(0) {
        add_download_url(&url);
    }
}

/// Queue on-complete execution. Called from the timer; the pure
/// tracker decides the single firing tick (queue drained, once).
unsafe fn check_queue_drain() {
    let app = state();
    let items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
    let live = app.live.lock().map(|l| l.clone()).unwrap_or_default();
    let snap = dialog_logic::queue_snapshot(
        items
            .iter()
            .map(|i| (i.status, live.get(&i.id.0).map(|l| l.status.as_str()))),
    );
    let fired = app
        .drain
        .lock()
        .map(|mut tracker| tracker.observe(snap))
        .unwrap_or(false);
    if !fired {
        return;
    }
    let sched = scheduler_settings();
    let queue = match app.store.lock() {
        Ok(store) => QueueProperties::from_lookup(|k| store.get_setting(k).ok().flatten(), &sched),
        Err(_) => QueueProperties::from_lookup(|_| None, &sched),
    };
    let action = dialog_logic::resolve_queue_action(queue.on_complete, sched.shutdown_after_queue);
    let s = settings();
    if s.toast_on_complete {
        tray_balloon(
            "Queue finished",
            "All queued downloads are complete.",
            false,
        );
    }
    if dialog_logic::should_play_sound(
        s.play_sounds,
        s.sound_on_complete,
        s.sound_on_error,
        dialog_logic::SoundEvent::QueueFinished,
    ) {
        play_event_sound(false);
    }
    match action {
        QueueCompleteAction::Nothing => {
            set_status("Queue finished");
        }
        QueueCompleteAction::RunProgram => {
            // #86 launch, #50 result dialog.
            let (ok, detail) = match dialogs::run_program(&queue.run_program) {
                Ok(detail) => (true, detail),
                Err(detail) => (false, detail),
            };
            dialogs::show_generic(catalog::post_process_result(
                "Run program when the queue finishes",
                ok,
                &detail,
            ));
        }
        QueueCompleteAction::ExitJdm => {
            set_status("Queue finished — exiting JDM");
            tray_remove();
            let _ = DestroyWindow(MAIN_HWND());
        }
        QueueCompleteAction::ShutdownPc => {
            // #51 cancellable countdown first, never silent.
            if dialogs::show_shutdown_countdown(30) {
                if let Err(e) = dialogs::shutdown_pc() {
                    message(
                        MAIN_HWND(),
                        "Shutdown",
                        &format!("The PC could not be shut down:\n{e}"),
                    );
                }
            } else {
                set_status("Queue finished — shutdown cancelled");
                if s.toast_on_complete {
                    tray_balloon("Shutdown cancelled", "The PC will stay on.", false);
                }
            }
        }
    }
}

unsafe fn on_command(hwnd: HWND, id: usize) {
    let app = state();
    if (ID_MENU_BASE..ID_MENU_BASE + MENU_LABELS.len()).contains(&id) {
        let idx = id - ID_MENU_BASE;
        if idx == MENU_LABELS.len() - 1 {
            dialogs::show_registration();
            return;
        }
        let root = HMENU(MENU_ROOT_RAW.load(Ordering::Relaxed) as *mut _);
        let sub = GetSubMenu(root, idx as i32);
        let btn = hwnd_of(&MENU_HWNDS[idx]);
        let mut rc = RECT::default();
        let _ = GetWindowRect(btn, &mut rc);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            sub,
            TPM_LEFTALIGN | TPM_TOPALIGN,
            rc.left,
            rc.bottom,
            0,
            hwnd,
            None,
        );
        return;
    }
    match id {
        ID_CAT_CLOSE => {
            CATEGORIES_VISIBLE.store(false, Ordering::Relaxed);
            layout(hwnd);
        }
        ID_TOGGLE_CATEGORIES => {
            let v = !CATEGORIES_VISIBLE.load(Ordering::Relaxed);
            CATEGORIES_VISIBLE.store(v, Ordering::Relaxed);
            layout(hwnd);
        }
        ID_ADD => add_url_dialog(hwnd),
        ID_EXIT => {
            tray_remove();
            let _ = DestroyWindow(hwnd);
        }
        ID_TRAY_SHOW => show_main_window(),
        ID_STOP => {
            if let Some(did) = selected_download_id() {
                stop_download(did);
            }
        }
        ID_STOP_ALL | ID_STOP_QUEUE => {
            if let Ok(cancels) = app.cancels.lock() {
                for c in cancels.values() {
                    c.store(true, Ordering::Relaxed);
                }
            }
        }
        ID_RESUME => {
            if let Some(did) = selected_download_id() {
                resume_download(did);
            }
        }
        ID_RESUME_ALL => {
            let items = queue_ordered_items();
            for item in items {
                if item.status != DownloadStatus::Complete
                    && item.status != DownloadStatus::Downloading
                {
                    start_download(item);
                }
            }
        }
        ID_PROGRESS => {
            if let Some(did) = selected_download_id() {
                dialogs::show_progress(did);
            } else {
                message(
                    hwnd,
                    "Download Progress",
                    "Select a download first (or double-click a row).",
                );
            }
        }
        ID_DELETE => {
            if let Some(did) = selected_download_id() {
                let snapshot = download_snapshot(did);
                let mut delete_file = false;
                if settings().confirm_delete {
                    let name = snapshot
                        .as_ref()
                        .map(|(item, _)| item.file_name.clone())
                        .unwrap_or_default();
                    // Catalog #17: list only / list+file / cancel.
                    let answer = dialogs::show_generic(catalog::delete_download_choice(&name));
                    match answer.button {
                        Some(0) => {}
                        Some(1) => delete_file = true,
                        _ => return,
                    }
                }
                stop_download(did);
                if delete_file {
                    if let Some((item, _)) = snapshot {
                        let dest = PathBuf::from(&item.folder).join(&item.file_name);
                        let _ = std::fs::remove_file(&dest);
                        let _ = std::fs::remove_file(jdm_engine::state_path_for(&dest));
                    }
                }
                if let Ok(store) = app.store.lock() {
                    let _ = store.delete_download(jdm_core::DownloadId(did));
                }
                app.refresh_items();
                refresh_table();
            }
        }
        ID_CLEAR_COMPLETED => {
            let completed: Vec<i64> = app
                .items
                .lock()
                .map(|items| {
                    items
                        .iter()
                        .filter(|i| i.status == DownloadStatus::Complete)
                        .map(|i| i.id.0)
                        .collect()
                })
                .unwrap_or_default();
            if completed.is_empty() {
                message(
                    hwnd,
                    "Clear Completed",
                    "No completed downloads in the list.",
                );
            } else {
                let answer = dialogs::show_generic(catalog::confirm(
                    "Clear Completed",
                    &format!(
                        "Remove {} completed download(s) from the list? Files on disk are kept.",
                        completed.len()
                    ),
                    "Clear completed",
                ));
                if answer.button == Some(0) {
                    if let Ok(store) = app.store.lock() {
                        for did in completed {
                            let _ = store.delete_download(jdm_core::DownloadId(did));
                        }
                    }
                    app.refresh_items();
                    refresh_table();
                }
            }
        }
        ID_PROPERTIES => {
            if let Some(did) = selected_download_id() {
                if let Some((item, live)) = download_snapshot(did) {
                    let downloaded = live
                        .as_ref()
                        .map(|l| l.downloaded)
                        .unwrap_or(item.downloaded);
                    let total = live.as_ref().and_then(|l| l.total).or(item.size);
                    let fields = vec![
                        GenericField::read_only("File name:", &item.file_name),
                        GenericField::read_only("URL:", &item.url),
                        GenericField::read_only("Save folder:", &item.folder),
                        GenericField::read_only("Category:", &item.category),
                        GenericField::read_only("Status:", item.status.as_str()),
                        GenericField::read_only(
                            "Size:",
                            &total.map(format_size).unwrap_or_else(|| "unknown".into()),
                        ),
                        GenericField::read_only("Downloaded:", &format_size(downloaded)),
                        GenericField::read_only("Connections:", &item.connections.to_string()),
                        GenericField::read_only(
                            "Resume supported:",
                            if item.resumable {
                                "yes"
                            } else {
                                "no / unknown"
                            },
                        ),
                        GenericField::read_only("Description:", &item.description),
                    ];
                    dialogs::show_generic(catalog::properties("Download Properties", fields));
                }
            } else {
                message(hwnd, "Download Properties", "Select a download first.");
            }
        }
        ID_ADD_ADVANCED => dlg_add_advanced(hwnd),
        ID_ADD_BATCH => dlg_add_batch(hwnd),
        ID_IMPORT_LIST => dlg_import_list(hwnd),
        ID_EXPORT_IMPORT => dlg_export_import(hwnd),
        ID_MOVE_DOWNLOAD => dlg_move_download(hwnd),
        ID_CATEGORY_PICKER => dlg_category_picker(hwnd),
        ID_START_LATER => dlg_start_later(hwnd),
        ID_SESSION_REFRESH => dlg_session_refresh(hwnd),
        ID_SEGMENT_DETAIL => dlg_segment_detail(hwnd),
        ID_SPEED_LIMIT => dlg_speed_limit(hwnd),
        ID_COMPLETE_ACTIONS => dlg_complete_actions(hwnd),
        ID_NEW_CATEGORY => dlg_new_category(hwnd),
        ID_RENAME_CATEGORY => dlg_rename_category(hwnd),
        ID_NEW_QUEUE => dlg_new_queue(),
        ID_QUEUE_ORDER => dlg_queue_order(hwnd),
        ID_SITE_LOGINS => dlg_site_logins(),
        ID_SOUNDS => dlg_sounds(hwnd),
        ID_LANGUAGE => dlg_language(),
        ID_HOTKEYS => dlg_hotkeys(hwnd),
        ID_CLIPBOARD_SETTINGS => dlg_clipboard_settings(),
        ID_VIDEO_SETTINGS => dlg_video_settings(hwnd),
        ID_VIDEO_PANEL => dlg_video_panel(hwnd),
        ID_SAVE_PATH => dlg_save_path(hwnd),
        ID_TIMED_LIMIT => dlg_timed_limit(hwnd),
        ID_COLUMN_CHOOSER => dlg_column_chooser(hwnd),
        ID_SEARCH => dlg_search(hwnd),
        ID_STATUS_FILTER => dlg_status_filter(hwnd),
        ID_SORT_OPTIONS => dlg_sort_options(hwnd),
        ID_QUEUE_PROPS => dialogs::show_queue_properties(),
        ID_CATEGORY_PROPS => {
            let filter = app
                .category_filter
                .lock()
                .map(|f| f.clone())
                .unwrap_or_default();
            dialogs::show_category_properties(&filter);
        }
        ID_TELL_FRIEND => {
            message(
                hwnd,
                "Tell a Friend",
                "Share Jubayer Download Manager with a friend: send them the installer and this name. Thank you!",
            );
        }
        ID_TIPS => show_tip_of_day(),
        ID_SCHEDULER => dialogs::show_scheduler(),
        ID_GRABBER => dialogs::show_grabber(),
        ID_OPTIONS => dialogs::show_options(),
        ID_REGISTRATION => dialogs::show_registration(),
        ID_ABOUT => dialogs::show_about(),
        ID_DARK_MODE => {
            let mut s = settings();
            s.theme = if Palette::theme_is_dark(s.theme) {
                1
            } else {
                0
            };
            s.dark_mode = Palette::theme_is_dark(s.theme);
            let _ = save_ui_settings(s);
            apply_theme();
        }
        id if (ID_THEME_BASE..ID_THEME_BASE + 5).contains(&id) => {
            let mut s = settings();
            s.theme = (id - ID_THEME_BASE) as u32;
            s.dark_mode = Palette::theme_is_dark(s.theme);
            let _ = save_ui_settings(s);
            apply_theme();
        }
        ID_CATEGORIES => {} // tree selection arrives via WM_NOTIFY
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            on_create(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            if wparam.0 as u32 == SIZE_MINIMIZED && settings().minimize_to_tray {
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else {
                layout(hwnd);
            }
            LRESULT(0)
        }
        WM_DRAWITEM => {
            let ctl_id = *((lparam.0 as *const u8).add(4) as *const u32) as usize;
            if ctl_id == ID_CAT_CLOSE {
                let base = lparam.0 as *const u8;
                let hdc = HDC(*(base.add(32) as *const isize) as *mut _);
                let rc = *(base.add(40) as *const RECT);
                let pal = palette();
                let bg = CreateSolidBrush(COLORREF(Palette::colorref(pal.bg)));
                let _ = FillRect(hdc, &rc, bg);
                let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
                let pen = CreatePen(PS_SOLID, 2, COLORREF(Palette::colorref(pal.text)));
                let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
                let _ = MoveToEx(hdc, rc.left + 5, rc.top + 5, None);
                let _ = LineTo(hdc, rc.right - 5, rc.bottom - 5);
                let _ = MoveToEx(hdc, rc.right - 5, rc.top + 5, None);
                let _ = LineTo(hdc, rc.left + 5, rc.bottom - 5);
                let _ = SelectObject(hdc, old_pen);
                let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
                LRESULT(1)
            } else if (ID_MENU_BASE..ID_MENU_BASE + MENU_LABELS.len()).contains(&ctl_id) {
                let base = lparam.0 as *const u8;
                let state_bits = *(base.add(16) as *const u32);
                let hdc = HDC(*(base.add(32) as *const isize) as *mut _);
                let rc = *(base.add(40) as *const RECT);
                draw_menu_button(ctl_id, hdc, rc, state_bits & 0x0001 != 0)
            } else {
                draw_toolbar_button(lparam)
            }
        }
        WM_ERASEBKGND => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let pal = palette();
            let bg = CreateSolidBrush(COLORREF(Palette::colorref(pal.bg)));
            let _ = FillRect(hdc, &rect, bg);
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
            let menu_strip = CreateSolidBrush(COLORREF(Palette::colorref(pal.menu_bg)));
            let mrc = RECT {
                left: 0,
                top: 0,
                right: rect.right,
                bottom: MENU_H,
            };
            let _ = FillRect(hdc, &mrc, menu_strip);
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(menu_strip.0));
            let strip = CreateSolidBrush(COLORREF(Palette::colorref(pal.surface)));
            let trc = RECT {
                left: 0,
                top: MENU_H,
                right: rect.right,
                bottom: MENU_H + TOOLBAR_H,
            };
            let _ = FillRect(hdc, &trc, strip);
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(strip.0));
            LRESULT(1)
        }
        WM_TIMER => {
            on_timer();
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let notify = (wparam.0 >> 16) & 0xffff;
            // LBN_DBLCLK = 2 on the category list.
            if id == ID_CATEGORIES && notify == 2 {
                on_command(hwnd, ID_CATEGORY_PROPS);
            } else {
                on_command(hwnd, id);
            }
            LRESULT(0)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
            if hdr.idFrom == ID_CATEGORIES && hdr.code as i32 == -402 {
                // TVN_SELCHANGEDW: itemNew TVITEMW follows NMHDR+action;
                // its lParam is the TREE_FILTERS index we stored.
                let base = lparam.0 as *const u8;
                let l_param = *(base.add(24 + 8 + 56 + 48) as *const isize);
                if let Ok(filters) = TREE_FILTERS.lock() {
                    if let Some(cat) = filters.get(l_param as usize) {
                        if let Ok(mut f) = state().category_filter.lock() {
                            *f = cat.clone();
                        }
                    }
                }
                refresh_table();
            }
            if hdr.idFrom == ID_CATEGORIES && hdr.code == NM_DBLCLK {
                on_command(hwnd, ID_CATEGORY_PROPS);
            }
            if hdr.idFrom == ID_TABLE && hdr.code == NM_DBLCLK {
                if let Some(did) = selected_download_id() {
                    dialogs::show_progress(did);
                }
            }
            LRESULT(0)
        }
        WM_TRAYICON => {
            match lparam.0 as u32 {
                WM_LBUTTONDBLCLK => show_main_window(),
                WM_RBUTTONUP => tray_menu(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
            ctl_color(msg, wparam, lparam)
        }
        WM_KEYDOWN => {
            // Ctrl+<letter> = Add (#75, default Ctrl+N),
            // Delete = Delete selected (if enabled in #75).
            let s = settings();
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let add_key = s.hotkey_add.chars().next().unwrap_or('N') as usize;
            if ctrl && wparam.0 == add_key {
                add_url_dialog(hwnd);
                return LRESULT(0);
            }
            if s.hotkey_delete && wparam.0 == VK_DELETE.0 as usize {
                on_command(hwnd, ID_DELETE);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            if settings().close_to_tray {
                let _ = ShowWindow(hwnd, SW_HIDE);
                tray_balloon(
                    "JDM is still running",
                    "JDM was hidden to the tray. Right-click the tray icon and choose Exit to quit.",
                    false,
                );
                LRESULT(0)
            } else {
                tray_remove();
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
        }
        WM_DESTROY => {
            tray_remove();
            let _ = KillTimer(hwnd, TIMER_ID);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
