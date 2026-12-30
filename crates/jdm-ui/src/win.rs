//! Native Win32 main window for JDM (own clean-room code), laid out
//! 1:1 against the owner's IDM dark/light references (pixel
//! measurements in docs/jdm-ui-measurements-v0.6.6.md): menu strip
//! (Segoe UI 9 system menu font, underlined access keys, 3px system
//! edge), 70px toolbar with 36px own icons in 70/86px buttons, 143px
//! Categories pane with 17px tree rows, bordered ListView with the
//! measured columns and 17px grid, no status bar, tray icon/menu.
//! Add URL dialog starts a real engine download on a worker thread; a
//! 500 ms timer refreshes progress, checks the scheduler window, and
//! posts tray balloons. Phase 2 dialogs live in `dialogs.rs`; settings
//! logic in `crate::settings`. Main table/tree are native controls
//! (comctl, recoloured per theme); Direct2D draws the Progress bar.

mod dialogs;
mod flow;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};

use jdm_core::{format_eta, format_size, format_speed, DownloadItem, DownloadStatus};
use jdm_store::Store;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, SetLastError, COLORREF, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HINSTANCE, HWND,
    LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, GetDC,
    GetStockObject, GetTextExtentPoint32W, InvalidateRect, LineTo, MoveToEx, Polygon, ReleaseDC,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, UpdateWindow, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, COLOR_BTNFACE, DEFAULT_GUI_FONT,
    DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    HBITMAP, HBRUSH, HDC, HFONT, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{
    ImageList_Add, ImageList_Create, ImageList_Destroy, ImageList_ReplaceIcon,
    InitCommonControlsEx, SetWindowTheme, HIMAGELIST, ICC_LISTVIEW_CLASSES, ICC_TAB_CLASSES,
    ILC_COLOR32, ILC_MASK, INITCOMMONCONTROLSEX, LIST_VIEW_ITEM_STATE_FLAGS, LVCFMT_LEFT,
    LVCOLUMNW, LVIF_IMAGE, LVIF_PARAM, LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_DELETEITEM,
    LVM_ENSUREVISIBLE, LVM_GETITEMCOUNT, LVM_GETITEMW, LVM_GETNEXTITEM, LVM_GETTOPINDEX,
    LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETBKCOLOR, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVM_SETITEMW, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR,
    LVNI_SELECTED, LVS_EX_FULLROWSELECT, LVS_REPORT, LVS_SHOWSELALWAYS, NMHDR, NM_DBLCLK,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_SYSTEM_AWARE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, VK_CONTROL, VK_DELETE, VK_F3,
};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, SHGetFileInfoW, HDROP, SHFILEINFOW, SHGFI_ICON,
    SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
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
pub(crate) const ID_ADD_BATCH_CLIP: usize = 170;
pub(crate) const ID_REDOWNLOAD: usize = 171;
pub(crate) const ID_FIND_NEXT: usize = 172;
const ID_ARRANGE_BASE: usize = 180; // +0..7 (View > Arrange files)
const ID_LANG_BASE: usize = 210; // +0..1 (View > Language)
const ID_HELP_CONTENTS: usize = 220;
const ID_HELP_TUTOR: usize = 221;
const ID_HELP_SCHED: usize = 222;
const ID_HELP_GRABBER: usize = 223;
const ID_HOMEPAGE: usize = 224;
const ID_CHECK_UPDATES: usize = 225;
const ID_SPEED_ON: usize = 230;
const ID_SPEED_OFF: usize = 231;
const ID_DROP_TARGET: usize = 232;
const ID_CTX_OPEN: usize = 233;
const ID_CTX_OPEN_WITH: usize = 234;
const ID_CTX_FOLDER: usize = 235;
const ID_CONTACT_US: usize = 236;
const ID_ORDER_ONLINE: usize = 237;
const ID_BROWSER_EXT: usize = 238;
const ID_OPEN_EXT_FOLDER: usize = 239;
/// Project page of the owner's repository (own project, public).
pub(crate) const HOMEPAGE_URL: &str =
    "https://github.com/jubayerhossaingalaxy/jdm-download-manager";
static ARRANGE_COL: AtomicUsize = AtomicUsize::new(0);
static SPEED_LIMIT_SAVED: AtomicUsize = AtomicUsize::new(256);
static DROP_HWND: AtomicUsize = AtomicUsize::new(0);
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
/// mode): Tasks/File/Downloads/View/Help/Registration. Labels are
/// measured at runtime in the system menu font; see MENU_PAD.
const ID_MENU_BASE: usize = 401;
const MENU_LABELS: [&str; 6] = ["Tasks", "File", "Downloads", "View", "Help", "Registration"];
/// Menu strip: 19px label rows + a 3px bottom edge measured
/// #F0F0F0/#A0A0A0/#FFFFFF in both owner references (IDM's dark mode
/// leaves it in system colours; `Palette::menu_edge`). In light mode
/// the 19th row is the native 1px #F2F2F2 shadow under the labels.
const MENU_H: i32 = 22;
/// Label padding each side, [dark, light]: IDM's dark strip uses wide
/// items (text at x=13, ~23px gaps), its native light bar narrow ones
/// (text at x=7, ~15px gaps). Measured.
const MENU_PAD: [i32; 2] = [12, 7];
const TOOLBAR_H: i32 = 70; // measured toolbar strip
/// Own toolbar icon box (measured 36px, 7px below the strip top).
const ICON_SIZE: i32 = 38;
const ICON_TOP: i32 = 7;
const ROW_H: i32 = 17; // measured reference row pitch
/// Categories pane (measured): 1px border box at x=6..148 from the
/// toolbar bottom to 5px above the client bottom, 17px header band,
/// tree inset 2px left / 3px right inside the border.
const PANE_X: i32 = 6;
const PANE_W: i32 = 143;
const PANE_HEADER_H: i32 = 17;
const TREE_X: i32 = 8;
const TREE_W: i32 = 138;
const PANE_BOTTOM_MARGIN: i32 = 5;
/// Table: 1px themed border box starting at x=153 (4px after the
/// pane), 6px right margin, 4px below. Measured.
const TABLE_X: i32 = 153;
const TABLE_RIGHT_MARGIN: i32 = 6;
const TABLE_BOTTOM_MARGIN: i32 = 4;
const ID_CATEGORIES: usize = 201;
const ID_TABLE: usize = 202;
const TIMER_ID: usize = 1;
const TRAY_ICON_ID: u32 = 1;
const WM_TRAYICON: u32 = WM_APP + 1;

/// Measured from the owner's light reference (File Name is 1px
/// narrower in the dark one): separators at x=305/325/400/465/540/
/// 635/700/900 from a table client at x=154. "Last Try..." ellipsises
/// in the header exactly like the reference.
const COLUMNS: [(&str, i32); 8] = [
    ("File Name", 152),
    ("Q", 20),
    ("Size", 75),
    ("Status", 65),
    ("Time left", 75),
    ("Transfer rate", 95),
    ("Last Try", 65),
    ("Description", 200),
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
    /// Browser headers by download id (session only; cookie never
    /// persisted to store/logs).
    pub(crate) session_headers: Mutex<HashMap<i64, jdm_msghost::RequestHeaders>>,
    /// Fresh alternate video formats for 403 retry, by download id.
    pub(crate) session_alternates: Mutex<HashMap<i64, Vec<jdm_msghost::VideoFormat>>>,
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
static CATEGORY_HWND_RAW: AtomicUsize = AtomicUsize::new(0);
static BG_BRUSH_RAW: AtomicUsize = AtomicUsize::new(0);
static EDIT_BRUSH_RAW: AtomicUsize = AtomicUsize::new(0);
static TRAY_ADDED: AtomicBool = AtomicBool::new(false);
static TOOLBAR_HWNDS: [AtomicUsize; 11] = [const { AtomicUsize::new(0) }; 11];
static MENU_HWNDS: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
static MENU_ROOT_RAW: AtomicUsize = AtomicUsize::new(0);
/// R4: View menu handle (to relabel Hide/Show categories), the
/// narrow-fold state of the wide columns, and the TaskbarCreated
/// broadcast id for tray re-add after an Explorer restart.
static VIEW_MENU_RAW: AtomicUsize = AtomicUsize::new(0);
static NARROW_FOLD: AtomicBool = AtomicBool::new(false);
static TASKBAR_MSG: AtomicU32 = AtomicU32::new(0);
/// R5 (BUG-FN-09): accelerator table handle (Ctrl+N/Ctrl+F/F3/Del).
static ACC_RAW: AtomicUsize = AtomicUsize::new(0);
/// R7 (BUG-FN-08): true while a started queue keeps feeding new
/// downloads as slots free up (cleared by Stop queue).
static QUEUE_ACTIVE: AtomicBool = AtomicBool::new(false);
static HEADER_HWND_RAW: AtomicUsize = AtomicUsize::new(0);
static HEADER_OLD_PROC: AtomicUsize = AtomicUsize::new(0);
static TABLE_OLD_PROC: AtomicUsize = AtomicUsize::new(0);
static TREE_IMAGES_RAW: AtomicUsize = AtomicUsize::new(0);
static TABLE_IMAGES_RAW: AtomicUsize = AtomicUsize::new(0);
static TREE_FILTERS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CATEGORIES_LABEL_RAW: AtomicUsize = AtomicUsize::new(0);
static CATEGORIES_CLOSE_RAW: AtomicUsize = AtomicUsize::new(0);
static CATEGORIES_VISIBLE: AtomicBool = AtomicBool::new(true);
static UI_FONT_RAW: AtomicUsize = AtomicUsize::new(0);
static APP_ICON_RAW: AtomicUsize = AtomicUsize::new(0);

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
    let hwnd = CreateWindowExW(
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
    )?;
    // Flat dialog borders (v0.6.16): every captioned window (main +
    // all dialogs) gets the flat popup palette on its DWM frame —
    // border/caption/text colours follow Dark/Light, no raised edge.
    if style.0 & WS_CAPTION.0 != 0 {
        apply_flat_frame(hwnd);
    }
    Ok(hwnd)
}

/// DWM frame colours from the flat popup palette. Attribute ids:
/// 34 border, 35 caption, 36 text (Windows 11; ignored on older
/// Windows, where immersive dark mode still applies).
pub(crate) unsafe fn apply_flat_frame(hwnd: HWND) {
    let pal = palette();
    let dark: i32 = if Palette::theme_is_dark(settings().theme) {
        1
    } else {
        0
    };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const _ as *const core::ffi::c_void,
        std::mem::size_of::<i32>() as u32,
    );
    // v0.6.17: border/caption/text colour attributes (34/35/36) are
    // Windows 11 only and are NOT set at startup on the owner's
    // Windows 10 — immersive dark mode above is the safe subset.
    let _ = pal;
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

/// Append one timestamped line to a log in the JDM data folder and,
/// as a fallback the owner can find easily, beside JDM.exe. Own
/// stage names only — never URLs, cookies or download data.
fn append_log(file: &str, line: &str) {
    use std::io::Write as _;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut dirs = vec![data_dir()];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
        }
    }
    for dir in dirs {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(file))
        {
            let _ = writeln!(f, "[unix {stamp}] v{} {line}", env!("CARGO_PKG_VERSION"));
        }
    }
}

/// Startup breadcrumb: the last line in startup.log names the stage
/// the app reached, so an "opens then closes" report is diagnosable
/// from the log alone.
pub fn startup_log(stage: &str) {
    append_log("startup.log", stage);
}

/// Last caller that asked the main window to close/hide. WM_DESTROY
/// and WM_QUIT log it, so an unexpected exit names its origin
/// (stack-ish caller tag) instead of vanishing silently.
static CLOSE_REASON: AtomicUsize = AtomicUsize::new(0);
const CLOSE_REASONS: &[&str] = &[
    "unknown/external (no internal caller tagged)",
    "WM_CLOSE with close_to_tray=false",
    "ID_EXIT command (menu/tray Exit)",
    "queue on-complete ExitJdm",
    "WM_QUERYENDSESSION (Windows shutdown/logoff)",
];
pub(crate) fn tag_close_reason(code: usize) {
    CLOSE_REASON.store(code, Ordering::Relaxed);
    startup_log(&format!(
        "close: tagged reason={}",
        CLOSE_REASONS.get(code).unwrap_or(&"invalid")
    ));
}
pub(crate) fn close_reason() -> &'static str {
    CLOSE_REASONS
        .get(CLOSE_REASON.load(Ordering::Relaxed))
        .copied()
        .unwrap_or("invalid")
}
/// Destroy the main window with a caller tag in the log first.
pub(crate) unsafe fn destroy_main(tag: usize) {
    tag_close_reason(tag);
    tray_remove();
    let _ = DestroyWindow(MAIN_HWND());
}

/// Panic hook: release builds use panic=abort, which used to make
/// the window vanish with no trace. Record the panic (message +
/// location) in crash.log before the abort.
pub fn install_crash_log() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        append_log("crash.log", &format!("PANIC at {location}: {payload}"));
        append_log("startup.log", &format!("PANIC at {location}: {payload}"));
    }));
}

fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("JDM")
    } else {
        PathBuf::from(".").join("JDM-data")
    }
}
/// Seed JDM's own clean-room state-data files in the data folder on
/// first run (never overwriting user edits): capture exclusions,
/// category + file-type tables, pending URL list, folder history,
/// global error log, scheduler queue/schedule state, generated PAC.
/// Formats live in jdm_core::state_data; SQLite stays the live store.
fn seed_state_data_files() {
    use jdm_core::state_data::{
        generate_pac, CategoryData, ExclusionList, FolderHistory, GlobalErrorLog, PendingUrlList,
        ProxyAction, QueueState, ScheduleState,
    };
    let dir = data_dir();
    let _ = std::fs::create_dir_all(dir.join("Scheduler"));
    let _ = std::fs::create_dir_all(dir.join("Grabber").join("Projects"));
    let _ = std::fs::create_dir_all(dir.join("DwnlData"));
    let categories = CategoryData::default();
    let files: Vec<(PathBuf, String)> = vec![
        (
            dir.join("defexclist.txt"),
            ExclusionList::defaults().generate(),
        ),
        (dir.join("jdmfc.dat"), categories.generate_category_file()),
        (
            dir.join("JDMFType.dat"),
            categories.generate_filetype_file(),
        ),
        (
            dir.join("pending-urls.txt"),
            PendingUrlList::default().generate(),
        ),
        (
            dir.join("folder-history.txt"),
            FolderHistory::default().generate(),
        ),
        (
            dir.join("global-errors.log"),
            GlobalErrorLog::default().generate(),
        ),
        (
            dir.join("Scheduler").join("queue-1.jdmstate"),
            QueueState::default().generate(),
        ),
        (
            dir.join("Scheduler").join("schedule-1.jdmstate"),
            ScheduleState::default().generate(),
        ),
        (
            dir.join("browser-integration.txt"),
            crate::browser_detect::BrowserIntegrationState::default().generate(),
        ),
        (
            dir.join("jdm_proxy.pac"),
            generate_pac(&[], &ProxyAction::Direct),
        ),
    ];
    for (path, body) in files {
        if !path.exists() {
            let _ = std::fs::write(path, body);
        }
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
        (
            r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.jubayerhossain.jdm",
            &chrome_path,
        ),
        (
            r"Software\Opera Software\Opera Stable\NativeMessagingHosts\com.jubayerhossain.jdm",
            &chrome_path,
        ),
        (
            r"Software\Opera Software\NativeMessagingHosts\com.jubayerhossain.jdm",
            &chrome_path,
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

/// Read an App Paths registry value (HKCU first, then HKLM):
/// `Software\Microsoft\Windows\CurrentVersion\App Paths\<exe>`.
fn registry_app_path(exe_name: &str) -> Option<PathBuf> {
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ, REG_VALUE_TYPE,
    };
    let subkey = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        unsafe {
            let sub = wide(&subkey);
            let mut key = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut key).0 != 0 {
                continue;
            }
            let mut buf = [0u16; 1024];
            let mut len = (buf.len() * 2) as u32;
            let mut ty = REG_VALUE_TYPE::default();
            let st = RegQueryValueExW(
                key,
                PCWSTR::null(),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut len),
            );
            let _ = RegCloseKey(key);
            if st.0 == 0 && len >= 2 {
                let units = &buf[..(len as usize / 2)];
                let text = String::from_utf16_lossy(units)
                    .trim_end_matches('\0')
                    .trim_matches('"')
                    .to_string();
                if !text.is_empty() {
                    return Some(PathBuf::from(text));
                }
            }
        }
    }
    None
}

/// Auto-detect installed browsers (registry App Paths + known
/// install folders under Program Files / LOCALAPPDATA).
pub(crate) fn detect_browsers() -> Vec<crate::browser_detect::DetectedBrowser> {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .map(PathBuf::from)
        .collect();
    crate::browser_detect::detect(&roots, registry_app_path, |p| p.exists())
}

fn browser_state_path() -> PathBuf {
    data_dir().join("browser-integration.txt")
}

fn load_browser_state() -> crate::browser_detect::BrowserIntegrationState {
    std::fs::read_to_string(browser_state_path())
        .map(|t| crate::browser_detect::BrowserIntegrationState::parse(&t))
        .unwrap_or_default()
}

fn save_browser_state(state: &crate::browser_detect::BrowserIntegrationState) {
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(browser_state_path(), state.generate());
}

/// Help > Open extension folder: open <exe_dir>/extension in
/// Explorer. The unpacked chrome-edge/firefox folders ship in the
/// install layout (v0.6.19) because the owner could not find the
/// extension inside the installed folder.
unsafe fn open_extension_folder(hwnd: HWND) {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("extension")))
        .unwrap_or_default();
    if folder.exists() {
        let w = wide(&folder.to_string_lossy());
        let _ = windows::Win32::UI::Shell::ShellExecuteW(
            hwnd,
            w!("open"),
            PCWSTR(w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        startup_log("help: extension folder opened");
    } else {
        message_error(
            hwnd,
            "JDM browser extension",
            &format!(
                "Extension folder not found:\n{}\nReinstall JDM v0.6.19 or newer.",
                folder.display()
            ),
        );
    }
}

/// Manual only (Help > Browser extension, v0.6.17): detect browsers, register the native host
/// (already done at startup for Chrome/Edge/Firefox/Brave/Opera),
/// and ask the user to install the extension in each detected
/// browser. Guarded like the old Tip dialog: any failure marks the
/// prompt done and the app carries on — never a startup hang.
/// Silent force-install is NOT possible outside enterprise policy;
/// the dialog says so and opens each browser's own extensions page.
fn maybe_browser_install_prompt(force: bool) {
    if !force && settings().browser_prompt_done {
        return;
    }
    let detected = detect_browsers();
    startup_log(&format!(
        "browser prompt: {} browser(s) detected",
        detected.len()
    ));
    let mut state = load_browser_state();
    state.prompted = true;
    if !detected.is_empty() {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.to_path_buf()))
            .unwrap_or_default();
        let result =
            std::panic::catch_unwind(|| unsafe { flow::show_browser_install(&detected, &exe_dir) });
        match result {
            Ok(clicked) => {
                for name in clicked {
                    state.mark_clicked(&name);
                }
            }
            Err(_) => startup_log("browser prompt: dialog failed, marking done"),
        }
    }
    save_browser_state(&state);
    let mut s = settings();
    s.browser_prompt_done = true;
    let _ = save_ui_settings(s);
    startup_log("browser prompt: done");
}

/// R5 (BUG-FN-09): keyboard shortcuts used to work only while the
/// main window itself had focus; an accelerator table reaches the
/// table and the menu buttons too. Del deliberately skips edit boxes
/// (checked at use time) so typing is never interrupted.
unsafe fn build_accelerators() -> HACCEL {
    let entries = [
        ACCEL {
            fVirt: FVIRTKEY | FCONTROL,
            key: u16::from(b'N'),
            cmd: ID_ADD as u16,
        },
        ACCEL {
            fVirt: FVIRTKEY | FCONTROL,
            key: u16::from(b'F'),
            cmd: ID_SEARCH as u16,
        },
        ACCEL {
            fVirt: FVIRTKEY,
            key: VK_F3.0,
            cmd: ID_FIND_NEXT as u16,
        },
        ACCEL {
            fVirt: FVIRTKEY,
            key: VK_DELETE.0,
            cmd: ID_DELETE as u16,
        },
    ];
    CreateAcceleratorTableW(&entries).unwrap_or_default()
}

pub fn run() -> Result<(), String> {
    startup_log("run: enter");
    unsafe {
        // R3 (BUG-UI-01, stage 1): declare system DPI awareness. The
        // process used to render at 96 DPI and be bitmap-stretched by
        // Windows at 125-200% (blurry text, oversized window). System
        // awareness renders in real device pixels at the login DPI:
        // crisp text, no clipping — every coordinate and every font
        // is already device-pixel based. Per-monitor scaling of the
        // dialog layouts (dragging across monitors with different
        // DPI) is stage 2 and stays recorded as open in the audit.
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE).is_err() {
            let _ = SetProcessDPIAware();
        }
        // R2 (BUG-FN-05): one process at a time. A second launch just
        // brings the existing window up and exits; the mutex handle is
        // intentionally kept for the process lifetime (dropping the
        // Rust HANDLE value would not close it, and CloseHandle is not
        // needed before exit).
        // HANDLE has no Drop in these bindings: the object stays open
        // for the process lifetime without mem::forget.
        // OWNER BUG REPORT ("app does not open", 2026-12-29): the
        // previous Win32 call leaves a stale last-error, so
        // ERROR_ALREADY_EXISTS from an unrelated call made the app
        // believe another instance was running and exit silently
        // before creating any window. Clear it first, and only treat
        // it as "already running" when the main window really exists.
        SetLastError(ERROR_SUCCESS);
        let _instance = CreateMutexW(
            None,
            false,
            PCWSTR(w!("Local\\JDM.SingleInstance").as_ptr()),
        )
        .map_err(|e| format!("single-instance mutex: {e}"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Another JDM holds the mutex. It may still be starting
            // (window not created yet) or hidden in the tray: poll
            // briefly, then SHOW it (SW_SHOW unhides; SW_RESTORE
            // alone left a tray-hidden window invisible, so the new
            // launch looked like "opens then auto closes").
            startup_log("run: another instance holds the mutex");
            let class = w!("JDMMainWindow");
            for _ in 0..30 {
                if let Ok(existing) = FindWindowW(class, PCWSTR::null()) {
                    if !existing.is_invalid() {
                        startup_log(
                            "run: showing existing window, second instance exiting (first stays)",
                        );
                        let _ = ShowWindow(existing, SW_SHOW);
                        let _ = ShowWindow(existing, SW_RESTORE);
                        let _ = SetForegroundWindow(existing);
                        return Ok(());
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            // Mutex held but no window ever appeared (hung/crashed
            // holder): start normally instead of silently exiting.
            startup_log("run: mutex held but no window; starting anyway");
        }
        startup_log("run: opening store");
        let store = Store::open(&data_dir().join("jdm.db")).map_err(|e| e.to_string())?;
        startup_log("run: store open");
        seed_state_data_files();
        startup_log("run: state data seeded");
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
            session_headers: Mutex::new(HashMap::new()),
            session_alternates: Mutex::new(HashMap::new()),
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
        startup_log("run: native host registered");
        app.refresh_items();
        let _ = STATE.set(app);

        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_TAB_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let hinstance: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.to_string())?.into();
        let class_name = w!("JDMMainWindow");
        let icon = app_icon();
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as *mut _),
            hIcon: icon,
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err("RegisterClassW failed".into());
        }
        // Own name + version in the title bar, like the reference's
        // "<product> <version>" pattern.
        let title = wide(&format!(
            "Jubayer Download Manager {}",
            env!("CARGO_PKG_VERSION")
        ));
        let hwnd = create_window_ex(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR(title.as_ptr()),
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
        let _ = send_msg(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(icon.0 as isize)),
        );
        let _ = send_msg(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(icon.0 as isize)),
        );
        startup_log("run: main window created");
        tray_add();
        startup_log("run: tray step done");
        if std::panic::catch_unwind(|| apply_theme()).is_err() {
            startup_log("run: apply_theme panic caught, continuing");
        }
        startup_log("run: tray + theme applied");
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        let acc = build_accelerators();
        ACC_RAW.store(acc.0 as usize, Ordering::Relaxed);

        startup_log("run: entering message loop");
        let mut msg = MSG::default();
        loop {
            let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
            if got.0 == 0 {
                startup_log(&format!(
                    "run: WM_QUIT wParam={} reason={}",
                    msg.wParam.0,
                    close_reason()
                ));
                break;
            }
            if got.0 == -1 {
                startup_log("run: GetMessageW error, exiting loop");
                break;
            }
            // Modeless dialogs: Tab / Enter / Esc navigation.
            if dialogs::dialog_message(&msg) {
                continue;
            }
            // R5 (BUG-FN-09): translate shortcuts only over the main
            // window (never over dialogs or edit boxes).
            let acc = HACCEL(ACC_RAW.load(Ordering::Relaxed) as *mut _);
            if !acc.is_invalid() && GetForegroundWindow() == MAIN_HWND() {
                let focus = GetFocus();
                let mut cls = [0u16; 32];
                let n = GetClassNameW(focus, &mut cls);
                let cls_name = String::from_utf16_lossy(&cls[..n.max(0) as usize]);
                if cls_name != "Edit" && TranslateAcceleratorW(MAIN_HWND(), acc, &msg) != 0 {
                    continue;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        startup_log("run: message loop ended");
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

/// The system menu font (Segoe UI 9 on Windows 10): what IDM's menu,
/// toolbar labels, header and tree are set in (measured 9px cap
/// height, 6px x-height in the references). Dialogs keep `set_font`.
pub(crate) unsafe fn ui_font() -> HFONT {
    let raw = UI_FONT_RAW.load(Ordering::Relaxed);
    if raw != 0 {
        return HFONT(raw as *mut _);
    }
    let mut ncm = NONCLIENTMETRICSW {
        cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    let font = if SystemParametersInfoW(
        SPI_GETNONCLIENTMETRICS,
        ncm.cbSize,
        Some(&mut ncm as *mut _ as *mut core::ffi::c_void),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    )
    .is_ok()
    {
        CreateFontIndirectW(&ncm.lfMenuFont)
    } else {
        HFONT(GetStockObject(DEFAULT_GUI_FONT).0)
    };
    UI_FONT_RAW.store(font.0 as usize, Ordering::Relaxed);
    font
}

pub(crate) unsafe fn set_ui_font(hwnd: HWND) {
    let font = ui_font();
    send_msg(
        hwnd,
        WM_SETFONT,
        Some(WPARAM(font.0 as usize)),
        Some(LPARAM(1)),
    );
}

/// Pixel width of `text` in the UI font (menu item sizing).
unsafe fn text_width(hwnd: HWND, text: &str) -> i32 {
    let hdc = GetDC(hwnd);
    if hdc.is_invalid() {
        return 0;
    }
    let old = SelectObject(hdc, ui_font());
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &units, &mut size);
    let _ = SelectObject(hdc, old);
    let _ = ReleaseDC(hwnd, hdc);
    size.cx
}

/// JDM's own icon (resources/jdm-256.png, embedded) for the title
/// bar, taskbar and tray; the stock application icon if Windows
/// refuses the PNG (pre-Vista).
pub(crate) unsafe fn app_icon() -> HICON {
    let raw = APP_ICON_RAW.load(Ordering::Relaxed);
    if raw != 0 {
        return HICON(raw as *mut _);
    }
    let png: &[u8] = include_bytes!("../../../resources/jdm-256.png");
    let icon = CreateIconFromResourceEx(png, true, 0x0003_0000, 0, 0, LR_DEFAULTCOLOR)
        .unwrap_or_else(|_| LoadIconW(HINSTANCE::default(), IDI_APPLICATION).unwrap_or_default());
    APP_ICON_RAW.store(icon.0 as usize, Ordering::Relaxed);
    icon
}

pub(crate) unsafe fn message(_parent: HWND, title: &str, text: &str) {
    // Flat own dialog (owner: no white native MessageBox popups).
    dialogs::modal_enter();
    let _ = dialogs::show_generic(catalog::GenericDialogSpec::new(title, text, &["OK"]));
    dialogs::modal_leave();
}

/// R2 (BUG-FN-15): failures get the error icon, not the information
/// icon — the user must be able to tell at a glance that something
/// went wrong (AGENTS "honest failure").
pub(crate) unsafe fn message_error(_parent: HWND, title: &str, text: &str) {
    dialogs::modal_enter();
    let _ = dialogs::show_generic(catalog::GenericDialogSpec::new(title, text, &["OK"]));
    dialogs::modal_leave();
}

/// R2 (BUG-FN-04): startup failures are visible. The GUI subsystem has
/// no console, so `eprintln!` disappeared into nothing — show a
/// message box and append the reason to `startup-error.log` next to
/// the database (own path only; no URLs or download data).
pub fn show_startup_error(text: &str) {
    unsafe {
        let t = wide("Jubayer Download Manager — start failed");
        let b = wide(&format!(
            "{text}\n\nThe reason was appended to startup-error.log in the JDM data folder."
        ));
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(b.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
        let log = data_dir().join("startup-error.log");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
        {
            use std::io::Write as _;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(f, "[unix {stamp}] {text}");
        }
    }
}

/// R6 (BUG-FN-07): yes/no question with a warning icon for destructive
/// actions (used by Redownload, which deletes the finished file).
pub(crate) unsafe fn confirm(_parent: HWND, title: &str, text: &str) -> bool {
    // Flat own Yes/No dialog; default No for destructive actions.
    dialogs::modal_enter();
    let mut spec = catalog::GenericDialogSpec::new(title, text, &["Yes", "No"]);
    spec.default_button = 1;
    let yes = dialogs::show_generic(spec).button == Some(0);
    dialogs::modal_leave();
    yes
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
/// table, category list, title bar and dialogs recolour.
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
    apply_flat_frame(main);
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
    // Tree background = header/menu colour (measured #202020 / white),
    // not the table body colour.
    let tree_bg = Palette::colorref(pal.header_bg) as isize;
    send_msg(CATEGORY_HWND(), 0x111D, None, Some(LPARAM(tree_bg)));
    send_msg(CATEGORY_HWND(), 0x111E, None, Some(LPARAM(text)));
    // Explorer (not DarkMode_Explorer): the dark variant tinted
    // subcategory text orange in the v0.6.23 CI screenshot; colours
    // above already set bg/text explicitly.
    let _ = SetWindowTheme(CATEGORY_HWND(), w!("Explorer"), PCWSTR::null());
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
            (ID_THEME_BASE + settings().theme.min(1) as usize) as u32,
            MF_BYCOMMAND.0,
        );
        // v0.6.17: flat styling is deferred to first popup open
        // (menu strip / tray / context handlers call style_menu_flat)
        // so startup never touches owner-draw menu conversion.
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
    // Menu button heights and the strip edge depend on the theme.
    layout(main);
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
/// themes, label left-aligned in the system menu font with the
/// access-key letter underlined (both references show "Tasks" with T
/// underlined), per-theme padding (MENU_PAD).
unsafe fn draw_menu_button(ctl_id: usize, hdc: HDC, rc: RECT, pressed: bool) -> LRESULT {
    let pal = palette();
    let bg_rgb = if pressed { pal.surface } else { pal.menu_bg };
    let bg = CreateSolidBrush(COLORREF(Palette::colorref(bg_rgb)));
    let _ = FillRect(hdc, &rc, bg);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
    let label = MENU_LABELS
        .get(ctl_id - ID_MENU_BASE)
        .copied()
        .unwrap_or("");
    let old_font = SelectObject(hdc, ui_font());
    SetTextColor(hdc, COLORREF(Palette::colorref(pal.text)));
    SetBkMode(hdc, TRANSPARENT);
    let pad = MENU_PAD[if Palette::theme_is_dark(settings().theme) {
        0
    } else {
        1
    }];
    let mut text = wide(label);
    let n = text.len().saturating_sub(1);
    let x = rc.left + pad;
    let mut trc = RECT {
        left: x,
        top: rc.top,
        right: rc.right,
        bottom: rc.bottom,
    };
    let _ = DrawTextW(
        hdc,
        &mut text[..n],
        &mut trc,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    // 1px underline 2px under the baseline (measured y=15 from the
    // strip top) under the first letter only.
    let first: Vec<u16> = {
        let mut buf = [0u16; 2];
        label
            .chars()
            .next()
            .map(|c| c.encode_utf16(&mut buf).to_vec())
            .unwrap_or_default()
    };
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &first, &mut size);
    let text_rgb = COLORREF(Palette::colorref(pal.text));
    let pen = CreatePen(PS_SOLID, 1, text_rgb);
    let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
    let _ = MoveToEx(hdc, x, rc.top + 15, None);
    let _ = LineTo(hdc, x + size.cx, rc.top + 15);
    let _ = SelectObject(hdc, old_pen);
    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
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
    // Measured: the header's first row is the body colour (#393939 in
    // dark), the remaining 24 rows the header colour (#202020); no
    // line above or below the header itself.
    let top = RECT {
        left: client.left,
        top: client.top,
        right: client.right,
        bottom: client.top + 1,
    };
    let body = CreateSolidBrush(COLORREF(Palette::colorref(pal.body_bg)));
    let _ = FillRect(hdc, &top, body);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(body.0));
    let bg = CreateSolidBrush(COLORREF(Palette::colorref(pal.header_bg)));
    let _ = FillRect(hdc, &client, bg);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
    let old_font = SelectObject(hdc, ui_font());
    SetTextColor(hdc, COLORREF(Palette::colorref(pal.text)));
    SetBkMode(hdc, TRANSPARENT);
    let pen = CreatePen(PS_SOLID, 1, COLORREF(Palette::colorref(pal.header_sep)));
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
        let _ = MoveToEx(hdc, rc.right - 1, rc.top + 1, None);
        let _ = LineTo(hdc, rc.right - 1, rc.bottom);
    }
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
    // Row i occupies header_h + i*ROW_H .. +ROW_H; its line is the
    // row's last pixel (measured: first line 17px below the header).
    let first_line = header_h + ROW_H - 1;
    let mut start_y = first_line;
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
            start_y = rc.bottom - 1;
            while start_y > first_line {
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
    bgra_dib(
        16,
        TREE_ICONS[kind.min(TREE_ICONS.len() - 1)],
        false,
        Some(bg_rgb),
    )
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
    for kind in 0..TREE_ICONS.len() {
        let bmp = tree_icon_bitmap(kind, pal.header_bg);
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

/// File-type icons for the list rows: a 16xROW_H small image list
/// (16px system icons, ROW_H rows) filled per extension on demand.
static FILE_ICON_INDEX: Mutex<Option<HashMap<String, i32>>> = Mutex::new(None);

unsafe fn install_table_row_height() {
    if TABLE_IMAGES_RAW.load(Ordering::Relaxed) != 0 {
        return;
    }
    let images = ImageList_Create(16, ROW_H, ILC_COLOR32 | ILC_MASK, 32, 64);
    if images.is_invalid() {
        return;
    }
    // LVM_SETIMAGELIST=0x1003, LVSIL_SMALL=1
    send_msg(
        TABLE_HWND(),
        0x1003,
        Some(WPARAM(1)),
        Some(LPARAM(images.0 as isize)),
    );
    TABLE_IMAGES_RAW.store(images.0 as usize, Ordering::Relaxed);
}

/// Index of the system small icon for a file name's extension, or -1.
/// Icons come from the shell (not from JDM) and are cached per extension.
unsafe fn file_icon_index(file_name: &str) -> i32 {
    let ext = Path::new(file_name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if let Ok(map) = FILE_ICON_INDEX.lock() {
        if let Some(i) = map.as_ref().and_then(|m| m.get(&ext)) {
            return *i;
        }
    }
    let images = HIMAGELIST(TABLE_IMAGES_RAW.load(Ordering::Relaxed) as isize);
    if images.is_invalid() {
        return -1;
    }
    let probe = if ext.is_empty() {
        file_name.to_string()
    } else {
        format!("file.{ext}")
    };
    let mut info = SHFILEINFOW::default();
    let got = SHGetFileInfoW(
        PCWSTR(wide(&probe).as_ptr()),
        FILE_FLAGS_AND_ATTRIBUTES(FILE_ATTRIBUTE_NORMAL.0),
        Some(&mut info),
        std::mem::size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
    );
    let index = if got != 0 && !info.hIcon.is_invalid() {
        let i = ImageList_ReplaceIcon(images, -1, info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        i
    } else {
        -1
    };
    if let Ok(mut map) = FILE_ICON_INDEX.lock() {
        map.get_or_insert_with(HashMap::new).insert(ext, index);
    }
    index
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
        hIcon: app_icon(),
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
    // R4 (BUG-FN-25): Explorer broadcasts TaskbarCreated when the
    // shell restarts; the wndproc re-adds the icon on that message.
    if TASKBAR_MSG.load(Ordering::Relaxed) == 0 {
        let id = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR_MSG.store(id, Ordering::Relaxed);
    }
    let data = tray_data();
    if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        TRAY_ADDED.store(true, Ordering::Relaxed);
        startup_log("tray: icon added");
    } else {
        startup_log("tray: NIM_ADD FAILED (close will exit, not hide)");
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

// ---------------------------------------------------------------------
// Flat owner-drawn popup menus (v0.6.16, owner tray-menu screenshot
// 2026-12-30): every popup in the app — tray, main-menu strip,
// table right-click, queue/limiter submenus — is converted to
// MF_OWNERDRAW and painted flat from the palette popup tokens
// (dark #202020 bg / #2B2B2B hover measured; light white / #E5E5E5).
// Native menus stayed white in dark mode; this is our own drawing.
// ---------------------------------------------------------------------

struct FlatMenuItem {
    text: String,
    separator: bool,
    submenu: bool,
}

/// Background brush shared by all flat menus; replaced (old deleted)
/// when the theme changes so open-menu colour follows Dark/Light.
static FLAT_MENU_BRUSH_RAW: AtomicUsize = AtomicUsize::new(0);

unsafe fn flat_menu_brush() -> HBRUSH {
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(palette().popup_bg)));
    let old = FLAT_MENU_BRUSH_RAW.swap(brush.0 as usize, Ordering::Relaxed);
    if old != 0 {
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(old as *mut _));
    }
    brush
}

/// Convert every item of `menu` (recursing into submenus) to flat
/// owner-drawn items and set the flat background. Returns the heap
/// item-data pointers so transient menus can free them after
/// DestroyMenu; the persistent main menu keeps them for its life.
/// Safe to call again after a theme change: already-owner-drawn
/// items keep their data, only the background brush is refreshed.
unsafe fn style_menu_flat(menu: HMENU) -> Vec<usize> {
    let mut owned = Vec::new();
    if menu.is_invalid() {
        return owned;
    }
    let info = MENUINFO {
        cbSize: std::mem::size_of::<MENUINFO>() as u32,
        fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS,
        hbrBack: flat_menu_brush(),
        ..Default::default()
    };
    let _ = SetMenuInfo(menu, &info);
    let count = GetMenuItemCount(menu);
    for pos in 0..count.max(0) {
        let mut mii = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU | MIIM_STATE | MIIM_DATA | MIIM_STRING,
            ..Default::default()
        };
        if GetMenuItemInfoW(menu, pos as u32, true, &mut mii).is_err() {
            continue;
        }
        if !mii.hSubMenu.is_invalid() {
            owned.extend(style_menu_flat(mii.hSubMenu));
        }
        if mii.fType.0 & MFT_OWNERDRAW.0 != 0 {
            continue; // already flat (theme refresh)
        }
        let separator = mii.fType.0 & MFT_SEPARATOR.0 != 0;
        let mut text = String::new();
        if !separator && mii.cch > 0 {
            let mut buf = vec![0u16; mii.cch as usize + 1];
            mii.dwTypeData = windows::core::PWSTR(buf.as_mut_ptr());
            mii.cch = buf.len() as u32;
            if GetMenuItemInfoW(menu, pos as u32, true, &mut mii).is_ok() {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                text = String::from_utf16_lossy(&buf[..end]);
            }
        }
        let item = Box::new(FlatMenuItem {
            text,
            separator,
            submenu: !mii.hSubMenu.is_invalid(),
        });
        let ptr = Box::into_raw(item) as usize;
        owned.push(ptr);
        let set = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_DATA,
            fType: MENU_ITEM_TYPE(mii.fType.0 | MFT_OWNERDRAW.0),
            dwItemData: ptr,
            ..Default::default()
        };
        let _ = SetMenuItemInfoW(menu, pos as u32, true, &set);
    }
    owned
}

/// Free item data of a transient menu after DestroyMenu.
unsafe fn free_flat_menu_items(owned: Vec<usize>) {
    for ptr in owned {
        drop(Box::from_raw(ptr as *mut FlatMenuItem));
    }
}

/// WM_MEASUREITEM for flat menus: 28px rows like the owner
/// screenshot, 9px separators, check gutter + arrow room included.
unsafe fn measure_flat_menu_item(lparam: LPARAM) -> LRESULT {
    let base = lparam.0 as *mut u8;
    let item = &*(*(base.add(24) as *const usize) as *const FlatMenuItem);
    let (w, h) = if item.separator {
        (180, 9)
    } else {
        ((text_width(MAIN_HWND(), &item.text) + 64).max(180), 28)
    };
    *(base.add(12) as *mut u32) = w as u32; // itemWidth
    *(base.add(16) as *mut u32) = h as u32; // itemHeight
    LRESULT(1)
}

/// WM_DRAWITEM for flat menus (CtlType ODT_MENU): flat bg, hover
/// row, check mark in the gutter, submenu arrow, dim separator.
unsafe fn draw_flat_menu_item(lparam: LPARAM) -> LRESULT {
    let base = lparam.0 as *const u8;
    let state = *(base.add(16) as *const u32);
    let hdc = HDC(*(base.add(32) as *const isize) as *mut _);
    let rc = *(base.add(40) as *const RECT);
    let item = &*(*(base.add(56) as *const usize) as *const FlatMenuItem);
    let pal = palette();
    let selected = state & 0x0001 != 0; // ODS_SELECTED
    let grayed = state & 0x0006 != 0; // ODS_GRAYED | ODS_DISABLED
    let checked = state & 0x0008 != 0; // ODS_CHECKED
    let bg = if selected && !grayed && !item.separator {
        pal.popup_hover
    } else {
        pal.popup_bg
    };
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(bg)));
    let _ = FillRect(hdc, &rc, brush);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
    if item.separator {
        let y = (rc.top + rc.bottom) / 2;
        let pen = CreatePen(PS_SOLID, 1, COLORREF(Palette::colorref(pal.popup_sep)));
        let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
        let _ = MoveToEx(hdc, rc.left + 8, y, None);
        let _ = LineTo(hdc, rc.right - 8, y);
        let _ = SelectObject(hdc, old_pen);
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
        return LRESULT(1);
    }
    let fg = if grayed { pal.muted } else { pal.text };
    if checked {
        // Flat check mark in the 28px gutter.
        let pen = CreatePen(PS_SOLID, 2, COLORREF(Palette::colorref(fg)));
        let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
        let cy = (rc.top + rc.bottom) / 2;
        let _ = MoveToEx(hdc, rc.left + 9, cy, None);
        let _ = LineTo(hdc, rc.left + 13, cy + 4);
        let _ = LineTo(hdc, rc.left + 20, cy - 5);
        let _ = SelectObject(hdc, old_pen);
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
    }
    let old_font = SelectObject(hdc, ui_font());
    let _ = SetBkMode(hdc, TRANSPARENT);
    let _ = SetTextColor(hdc, COLORREF(Palette::colorref(fg)));
    let mut text_rc = RECT {
        left: rc.left + 28,
        right: rc.right - 24,
        ..rc
    };
    let mut units: Vec<u16> = item.text.encode_utf16().collect();
    let _ = DrawTextW(
        hdc,
        &mut units,
        &mut text_rc,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    let _ = SelectObject(hdc, old_font);
    if item.submenu {
        // Flat right-pointing arrow, like the screenshot's ">".
        let cy = (rc.top + rc.bottom) / 2;
        let pts = [
            POINT {
                x: rc.right - 16,
                y: cy - 5,
            },
            POINT {
                x: rc.right - 16,
                y: cy + 5,
            },
            POINT {
                x: rc.right - 10,
                y: cy,
            },
        ];
        let pen = CreatePen(PS_SOLID, 1, COLORREF(Palette::colorref(fg)));
        let fill = CreateSolidBrush(COLORREF(Palette::colorref(fg)));
        let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
        let old_brush = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(fill.0));
        let _ = Polygon(hdc, &pts);
        let _ = SelectObject(hdc, old_pen);
        let _ = SelectObject(hdc, old_brush);
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(fill.0));
    }
    LRESULT(1)
}

/// Tray menu in the owner's flat screenshot order (own words):
/// Help / About JDM / Registration / Contact us / Order online /
/// Speed Limiter > / Show drop target / Restore / Exit.
unsafe fn tray_menu() {
    let menu = CreatePopupMenu().unwrap_or_default();
    let item = |m: HMENU, id: usize, text: &str| {
        let _ = AppendMenuW(m, MF_STRING, id, PCWSTR(wide(text).as_ptr()));
    };
    let sep = |m: HMENU| {
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
    };
    item(menu, ID_HELP_CONTENTS, "Help");
    item(menu, ID_ABOUT, "About JDM");
    item(menu, ID_REGISTRATION, "Registration");
    sep(menu);
    item(menu, ID_CONTACT_US, "Contact us");
    item(menu, ID_ORDER_ONLINE, "Order online");
    sep(menu);
    let limiter = CreatePopupMenu().unwrap_or_default();
    item(limiter, ID_SPEED_ON, "Turn on");
    item(limiter, ID_SPEED_OFF, "Turn off");
    let limited = settings().speed_limit_kbps > 0;
    let _ = CheckMenuRadioItem(
        limiter,
        ID_SPEED_ON as u32,
        ID_SPEED_OFF as u32,
        if limited {
            ID_SPEED_ON as u32
        } else {
            ID_SPEED_OFF as u32
        },
        MF_BYCOMMAND.0,
    );
    let _ = AppendMenuW(
        menu,
        MF_POPUP,
        limiter.0 as usize,
        PCWSTR(wide("Speed Limiter").as_ptr()),
    );
    item(menu, ID_DROP_TARGET, "Show drop target");
    item(menu, ID_TRAY_SHOW, "Restore");
    sep(menu);
    item(menu, ID_EXIT, "Exit");
    let owned = style_menu_flat(menu);
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    // Required so the menu dismisses when clicking elsewhere.
    let _ = SetForegroundWindow(MAIN_HWND());
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, MAIN_HWND(), None);
    let _ = DestroyMenu(menu);
    free_flat_menu_items(owned);
}

// ---------------------------------------------------------------------
// Main window construction
// ---------------------------------------------------------------------

/// R4 (BUG-UI-05): the View item reflects the current state instead
/// of always saying "Hide categories".
fn categories_menu_label(visible: bool) -> &'static str {
    if visible {
        "Hide categories"
    } else {
        "Show categories"
    }
}

/// Relabel the View menu item after the categories visibility changes.
unsafe fn sync_categories_menu() {
    let v = CATEGORIES_VISIBLE.load(Ordering::Relaxed);
    let view = HMENU(VIEW_MENU_RAW.load(Ordering::Relaxed) as *mut _);
    if !view.is_invalid() {
        // Flat owner-drawn item: relabel its item data in place
        // (ModifyMenuW would turn it back into a native string item).
        let mut mii = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_DATA,
            ..Default::default()
        };
        if GetMenuItemInfoW(view, ID_TOGGLE_CATEGORIES as u32, false, &mut mii).is_ok()
            && mii.dwItemData != 0
        {
            (*(mii.dwItemData as *mut FlatMenuItem)).text = categories_menu_label(v).to_string();
        }
    }
}

unsafe fn build_menu() -> HMENU {
    let menu = CreateMenu().unwrap_or_default();
    let sep = |m: HMENU| {
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
    };
    let item = |m: HMENU, id: usize, text: &str| {
        let _ = AppendMenuW(m, MF_STRING, id, PCWSTR(wide(text).as_ptr()));
    };
    let sub = |m: HMENU, text: &str, popup: HMENU| {
        let _ = AppendMenuW(m, MF_POPUP, popup.0 as usize, PCWSTR(wide(text).as_ptr()));
    };

    // Tasks
    let tasks = CreatePopupMenu().unwrap_or_default();
    item(tasks, ID_ADD, "Add new download");
    item(tasks, ID_ADD_BATCH, "Add batch download");
    item(
        tasks,
        ID_ADD_BATCH_CLIP,
        "Add batch download from clipboard",
    );
    item(tasks, ID_GRABBER, "Run site grabber");
    sep(tasks);
    item(tasks, ID_DROP_TARGET, "Show drop target");
    sep(tasks);
    let export = CreatePopupMenu().unwrap_or_default();
    item(export, ID_EXPORT_IMPORT, "Export download list...");
    sub(tasks, "Export", export);
    let import = CreatePopupMenu().unwrap_or_default();
    item(import, ID_IMPORT_LIST, "Import from a file...");
    item(import, ID_ADD_BATCH_CLIP, "Import from clipboard");
    sub(tasks, "Import", import);
    sep(tasks);
    item(tasks, ID_ADD_ADVANCED, "Add download (advanced)...");
    sep(tasks);
    item(tasks, ID_EXIT, "Exit");
    sub(menu, "Tasks", tasks);

    // File
    let file = CreatePopupMenu().unwrap_or_default();
    item(file, ID_STOP, "Stop Download");
    item(file, ID_DELETE, "Remove");
    item(file, ID_RESUME, "Download Now");
    item(file, ID_REDOWNLOAD, "Redownload");
    sep(file);
    item(file, ID_PROGRESS, "Download progress");
    item(file, ID_PROPERTIES, "Properties");
    item(file, ID_MOVE_DOWNLOAD, "Move download...");
    item(file, ID_START_LATER, "Start later...");
    item(file, ID_SESSION_REFRESH, "Refresh session link...");
    item(file, ID_SEGMENT_DETAIL, "Segment progress...");
    item(file, ID_CATEGORY_PICKER, "Category picker...");
    item(file, ID_COMPLETE_ACTIONS, "Complete actions...");
    sub(menu, "File", file);

    // Downloads
    let downloads = CreatePopupMenu().unwrap_or_default();
    item(downloads, ID_STOP_ALL, "Pause All");
    item(downloads, ID_STOP_QUEUE, "Stop All");
    sep(downloads);
    item(downloads, ID_CLEAR_COMPLETED, "Delete All Completed");
    sep(downloads);
    item(downloads, ID_SEARCH, "Find (Ctrl-F)");
    item(downloads, ID_FIND_NEXT, "Find Next (F3)");
    sep(downloads);
    item(downloads, ID_SCHEDULER, "Scheduler");
    let start_queue = CreatePopupMenu().unwrap_or_default();
    item(start_queue, ID_RESUME_ALL, "Main queue");
    sub(downloads, "Start queue", start_queue);
    let stop_queue = CreatePopupMenu().unwrap_or_default();
    item(stop_queue, ID_STOP_QUEUE, "Main queue");
    sub(downloads, "Stop queue", stop_queue);
    sep(downloads);
    let limiter = CreatePopupMenu().unwrap_or_default();
    item(limiter, ID_SPEED_ON, "Turn on");
    item(limiter, ID_SPEED_OFF, "Turn off");
    sub(downloads, "Speed Limiter", limiter);
    sep(downloads);
    item(downloads, ID_OPTIONS, "Options");
    sep(downloads);
    item(downloads, ID_QUEUE_PROPS, "Queue Properties");
    item(downloads, ID_CATEGORY_PROPS, "Category Properties");
    item(downloads, ID_NEW_CATEGORY, "New category...");
    item(downloads, ID_RENAME_CATEGORY, "Rename category...");
    item(downloads, ID_NEW_QUEUE, "New queue...");
    item(downloads, ID_QUEUE_ORDER, "Queue order...");
    item(downloads, ID_SAVE_PATH, "Save path...");
    item(downloads, ID_TIMED_LIMIT, "Timed speed limit...");
    item(downloads, ID_SITE_LOGINS, "Site logins...");
    item(downloads, ID_SOUNDS, "Sounds and events...");
    item(downloads, ID_HOTKEYS, "Hotkey settings...");
    item(downloads, ID_CLIPBOARD_SETTINGS, "Clipboard monitoring...");
    item(downloads, ID_VIDEO_SETTINGS, "Video capture settings...");
    item(downloads, ID_VIDEO_PANEL, "Video download panel...");
    sub(menu, "Downloads", downloads);

    // View
    let view = CreatePopupMenu().unwrap_or_default();
    VIEW_MENU_RAW.store(view.0 as usize, Ordering::Relaxed);
    item(view, ID_TOGGLE_CATEGORIES, categories_menu_label(true));
    let arrange = CreatePopupMenu().unwrap_or_default();
    for (i, label) in ARRANGE_LABELS.iter().enumerate() {
        item(arrange, ID_ARRANGE_BASE + i, label);
    }
    sub(view, "Arrange files", arrange);
    let toolbar = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(
        toolbar,
        MF_STRING | MF_GRAYED,
        0,
        PCWSTR(wide("Customize...").as_ptr()),
    );
    sub(view, "Toolbar", toolbar);
    item(view, ID_DARK_MODE, "Dark Mode support");
    let font = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(
        font,
        MF_STRING | MF_GRAYED,
        0,
        PCWSTR(wide("Choose Font...").as_ptr()),
    );
    let _ = AppendMenuW(
        font,
        MF_STRING | MF_GRAYED,
        0,
        PCWSTR(wide("Reset to default Font").as_ptr()),
    );
    sub(view, "Font", font);
    sep(view);
    let language = CreatePopupMenu().unwrap_or_default();
    item(language, ID_LANG_BASE, "English");
    item(
        language,
        ID_LANG_BASE + 1,
        "\u{09ac}\u{09be}\u{0982}\u{09b2}\u{09be}",
    );
    sub(view, "Language", language);
    let theme_menu = CreatePopupMenu().unwrap_or_default();
    // Labels come from THEME_NAMES so they can never drift from the
    // palette mapping (Palette::for_theme) again.
    for (i, label) in THEME_NAMES.into_iter().enumerate() {
        item(theme_menu, ID_THEME_BASE + i, label);
    }
    sub(view, "Theme", theme_menu);
    sep(view);
    item(view, ID_STATUS_FILTER, "Status filter...");
    item(view, ID_SORT_OPTIONS, "Sort options...");
    item(view, ID_COLUMN_CHOOSER, "Column chooser...");
    sub(menu, "View", view);

    // Help
    let help = CreatePopupMenu().unwrap_or_default();
    item(help, ID_HELP_CONTENTS, "Help contents");
    item(help, ID_HELP_TUTOR, "Tutorials");
    item(help, ID_HELP_SCHED, "Scheduler and queues");
    item(help, ID_HELP_GRABBER, "Grabber Help");
    item(help, ID_TIPS, "Tip of the Day...");
    item(help, ID_BROWSER_EXT, "Browser extension...");
    item(help, ID_OPEN_EXT_FOLDER, "Open extension folder");
    sep(help);
    item(help, ID_HOMEPAGE, "JDM Home Page");
    sep(help);
    item(help, ID_CHECK_UPDATES, "Check for updates...");
    sep(help);
    item(help, ID_ABOUT, "About JDM");
    item(help, ID_TELL_FRIEND, "Tell a friend");
    sub(menu, "Help", help);

    let registration = CreatePopupMenu().unwrap_or_default();
    item(registration, ID_REGISTRATION, "Registration");
    sub(menu, "Registration", registration);
    // v0.6.17: flat owner-draw conversion is deferred to the first
    // menu-strip click (minimal-safe startup); item data then lives
    // as long as the main menu does.
    menu
}

/// View > Arrange files entries, in reference order.
const ARRANGE_LABELS: [&str; 8] = [
    "By Order Of Addition",
    "By File Name",
    "By Size",
    "By Status",
    "By Time Left",
    "By Transfer Rate",
    "By Last Try Date",
    "By Description",
];

/// Sort key of a download for View > Arrange files column `col`.
fn arrange_key(item: &DownloadItem, col: usize, speed: f64) -> (u128, String) {
    let total = item.size.unwrap_or(item.downloaded);
    match col {
        1 => (0, item.file_name.to_lowercase()),
        2 => (total as u128, item.file_name.to_lowercase()),
        3 => (0, format!("{:?}", item.status)),
        4 => (
            total.saturating_sub(item.downloaded) as u128,
            item.file_name.to_lowercase(),
        ),
        5 => ((speed * 1024.0) as u128, item.file_name.to_lowercase()),
        6 => (
            item.last_try_unix.max(0) as u128,
            item.file_name.to_lowercase(),
        ),
        7 => (0, item.description.to_lowercase()),
        _ => (item.id.0.max(0) as u128, String::new()),
    }
}

/// Order the visible downloads by the chosen Arrange files column.
fn arrange_items(mut items: Vec<DownloadItem>) -> Vec<DownloadItem> {
    let col = ARRANGE_COL.load(Ordering::Relaxed);
    if col == 0 {
        return items;
    }
    let live = state().live.lock().map(|l| l.clone()).unwrap_or_default();
    items.sort_by(|a, b| {
        let sa = live.get(&a.id.0).map(|l| l.speed).unwrap_or(0.0);
        let sb = live.get(&b.id.0).map(|l| l.speed).unwrap_or(0.0);
        arrange_key(a, col, sa).cmp(&arrange_key(b, col, sb))
    });
    items
}

/// Check marks and enabled states of the main menus, refreshed each
/// time a popup opens.
unsafe fn update_menu_checks(menu: HMENU) {
    let s = settings();
    let check = |id: usize, on: bool| {
        let _ = CheckMenuItem(
            menu,
            id as u32,
            MF_BYCOMMAND.0 | if on { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
    };
    check(ID_DARK_MODE, Palette::theme_is_dark(s.theme));
    let limited = s.speed_limit_kbps > 0;
    let _ = CheckMenuRadioItem(
        menu,
        ID_SPEED_ON as u32,
        ID_SPEED_OFF as u32,
        if limited {
            ID_SPEED_ON as u32
        } else {
            ID_SPEED_OFF as u32
        },
        MF_BYCOMMAND.0,
    );
    let col = ARRANGE_COL.load(Ordering::Relaxed);
    let _ = CheckMenuRadioItem(
        menu,
        ID_ARRANGE_BASE as u32,
        (ID_ARRANGE_BASE + ARRANGE_LABELS.len() - 1) as u32,
        (ID_ARRANGE_BASE + col.min(ARRANGE_LABELS.len() - 1)) as u32,
        MF_BYCOMMAND.0,
    );
    let lang = if s.language == "\u{09ac}\u{09be}\u{0982}\u{09b2}\u{09be}" {
        1
    } else {
        0
    };
    let _ = CheckMenuRadioItem(
        menu,
        ID_LANG_BASE as u32,
        (ID_LANG_BASE + 1) as u32,
        (ID_LANG_BASE + lang) as u32,
        MF_BYCOMMAND.0,
    );
    // File > Stop / Remove / Download Now / Redownload need a selection.
    let selected = selected_download_id().is_some();
    for id in [
        ID_STOP,
        ID_DELETE,
        ID_RESUME,
        ID_REDOWNLOAD,
        ID_PROGRESS,
        ID_PROPERTIES,
    ] {
        let _ = EnableMenuItem(
            menu,
            id as u32,
            if selected { MF_ENABLED } else { MF_GRAYED },
        );
    }
}

/// Right-click menu of the downloads table.
unsafe fn table_context_menu(hwnd: HWND) {
    let menu = CreatePopupMenu().unwrap_or_default();
    // R5 (BUG-UI-09): items that act on one download are greyed with
    // no selection; "Open download" needs a finished file on disk.
    let item = |id: usize, text: &str, enabled: bool| {
        let flags = if enabled {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(menu, flags, id, PCWSTR(wide(text).as_ptr()));
    };
    let sel = selected_download_id().and_then(download_snapshot);
    let have = sel.is_some();
    let complete = sel
        .as_ref()
        .map(|(i, _)| i.status == DownloadStatus::Complete)
        .unwrap_or(false);
    let running = sel
        .as_ref()
        .map(|(i, _)| i.status == DownloadStatus::Downloading)
        .unwrap_or(false);
    if running {
        item(ID_STOP, "Stop", have);
    } else {
        item(ID_RESUME, "Resume", have);
    }
    item(ID_REDOWNLOAD, "Redownload", have);
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    item(ID_CTX_OPEN, "Open download", have && complete);
    item(ID_CTX_OPEN_WITH, "Open with...", have);
    item(ID_CTX_FOLDER, "Open folder", have);
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    item(ID_DELETE, "Delete", have);
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    item(ID_PROGRESS, "Download progress", have);
    item(ID_SEGMENT_DETAIL, "Segment progress...", have);
    item(ID_MOVE_DOWNLOAD, "Move download...", have);
    item(ID_PROPERTIES, "Properties", have);
    let owned = style_menu_flat(menu);
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
    free_flat_menu_items(owned);
}

/// Open the selected download's file, its folder, or the "open with"
/// chooser of the shell.
unsafe fn open_selected(mode: usize) {
    let Some(did) = selected_download_id() else {
        return;
    };
    let Some((item, _)) = download_snapshot(did) else {
        return;
    };
    let dest = Path::new(&item.folder).join(&item.file_name);
    let Some(path) = dest.to_str() else { return };
    let w = wide(path);
    match mode {
        0 => {
            let _ = windows::Win32::UI::Shell::ShellExecuteW(
                MAIN_HWND(),
                w!("open"),
                PCWSTR(w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
        1 => {
            let _ = windows::Win32::UI::Shell::ShellExecuteW(
                MAIN_HWND(),
                w!("openas"),
                PCWSTR(w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
        _ => {
            let folder = wide(&item.folder);
            let _ = windows::Win32::UI::Shell::ShellExecuteW(
                MAIN_HWND(),
                w!("open"),
                PCWSTR(folder.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

/// Open a URL in the default browser.
unsafe fn open_url(url: &str) {
    let w = wide(url);
    let _ = windows::Win32::UI::Shell::ShellExecuteW(
        MAIN_HWND(),
        w!("open"),
        PCWSTR(w.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
}

/// Every URL-looking line of the clipboard, added without prompts.
unsafe fn add_batch_from_clipboard(hwnd: HWND) {
    let Some(text) = read_clipboard_text() else {
        message(hwnd, "Batch Download", "The clipboard has no text.");
        return;
    };
    let urls: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| {
            l.starts_with("http://") || l.starts_with("https://") || l.starts_with("ftp://")
        })
        .map(str::to_string)
        .collect();
    if urls.is_empty() {
        message(
            hwnd,
            "Batch Download",
            "The clipboard has no download links.",
        );
        return;
    }
    let opts = AddOptions {
        start_now: true,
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
        &format!("Added {added} of {} links from the clipboard.", urls.len()),
    );
}

// ---------------------------------------------------------------------
// Drop target: a small always-on-top window that accepts dragged
// links (Internet shortcuts) and text files with URLs.
// ---------------------------------------------------------------------

unsafe extern "system" fn drop_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            DragAcceptFiles(hwnd, true);
            LRESULT(0)
        }
        WM_DROPFILES => {
            let drop = HDROP(wparam.0 as *mut _);
            let count = DragQueryFileW(drop, 0xFFFFFFFF, None);
            let mut added = 0usize;
            for i in 0..count {
                let mut buf = [0u16; 1024];
                let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                let path = String::from_utf16_lossy(&buf[..len]);
                added += add_dropped_path(&path);
            }
            DragFinish(drop);
            message(
                MAIN_HWND(),
                "JDM Drop Target",
                &format!("Added {added} download(s)."),
            );
            LRESULT(0)
        }
        WM_CLOSE => {
            DROP_HWND.store(0, Ordering::Relaxed);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            DROP_HWND.store(0, Ordering::Relaxed);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => ctl_color(msg, wparam, lparam),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Add the download(s) behind a dropped file; returns how many.
unsafe fn add_dropped_path(path: &str) -> usize {
    let Ok(text) = std::fs::read_to_string(path) else {
        return 0;
    };
    let lower = path.to_lowercase();
    let urls: Vec<String> = if lower.ends_with(".url") {
        text.lines()
            .filter_map(|l| l.strip_prefix("URL="))
            .map(str::trim)
            .map(str::to_string)
            .collect()
    } else {
        text.lines()
            .map(str::trim)
            .filter(|l| l.starts_with("http://") || l.starts_with("https://"))
            .map(str::to_string)
            .collect()
    };
    let opts = AddOptions {
        start_now: true,
        prompt: false,
        ..Default::default()
    };
    urls.iter().filter(|u| add_download_with(u, &opts)).count()
}

unsafe fn show_drop_target() {
    let existing = HWND(DROP_HWND.load(Ordering::Relaxed) as *mut _);
    if !existing.is_invalid() && IsWindow(existing).as_bool() {
        let _ = ShowWindow(existing, SW_SHOW);
        let _ = SetForegroundWindow(existing);
        return;
    }
    register_dialog_class(w!("JDMDropTarget"), Some(drop_proc));
    let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    if let Ok(hwnd) = create_window_ex(
        WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0),
        w!("JDMDropTarget"),
        w!("JDM Drop Target"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        220,
        140,
        Some(MAIN_HWND()),
        None,
        Some(hinstance),
        None,
    ) {
        let label = create_child(
            w!("STATIC"),
            "Drop download links here",
            WINDOW_STYLE(1), // SS_CENTER
            0,
            hwnd,
            hinstance,
        );
        let _ = MoveWindow(label, 10, 30, 186, 60, true);
        set_ui_font(label);
        DROP_HWND.store(hwnd.0 as usize, Ordering::Relaxed);
    }
}

/// (label, command id, button width). Measured on the owner dark
/// reference (icon centres 33,103,174,244,314,384,454,524,593,681,766):
/// 70px pitch, two 86px split buttons (70px icon part + 16px dropdown).
/// Labels ellipsise to the text area exactly like
/// the reference ("Delete Co...", "Start Qu...", "Stop Qu...").
const TOOLBAR: [(&str, usize, i32); 11] = [
    ("Add URL", ID_ADD, 70),
    ("Resume", ID_RESUME, 70),
    ("Stop", ID_STOP, 70),
    ("Stop All", ID_STOP_ALL, 70),
    ("Delete", ID_DELETE, 70),
    ("Delete Completed", ID_CLEAR_COMPLETED, 70),
    ("Options", ID_OPTIONS, 70),
    ("Scheduler", ID_SCHEDULER, 70),
    ("Start Queue", ID_RESUME_ALL, 86),
    ("Stop Queue", ID_STOP_QUEUE, 86),
    ("Tell a Friend", ID_TELL_FRIEND, 70),
];
/// Icon part width of the split (queue) buttons.
const SPLIT_ICON_W: i32 = 70;

// ---------------------------------------------------------------------
// Own SVG icons (resources/icons/*.svg, owner-confirmed vector source;
// scripts/render-icons.py renders them to premultiplied BGRA embedded
// here — no BMP, no third-party assets).
// ---------------------------------------------------------------------

/// Owner-supplied SVG set rendered per theme (dark t0 / light t1,
/// 38px); disabled buttons are greyed at runtime by `bgra_dib`.
const TOOLBAR_ICONS: [[&[u8]; 11]; 2] = [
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
    let pixels = (size * size) as usize;
    for i in 0..pixels.min(bytes.len() / 4) {
        let d = &mut dst[i * 4..i * 4 + 4];
        let src = &bytes[i * 4..i * 4 + 4];
        let (mut b, mut g, mut r, a) = (
            u32::from(src[0]),
            u32::from(src[1]),
            u32::from(src[2]),
            u32::from(src[3]),
        );
        if grey {
            // Disabled: flat light grey, premultiplied by alpha.
            // AlphaBlend(AC_SRC_ALPHA) expects premultiplied RGB;
            // unpremultiplied grey on transparent pixels painted a
            // solid grey box around disabled icons (owner screenshot).
            r = 0xC4 * a / 255;
            g = 0xC4 * a / 255;
            b = 0xC4 * a / 255;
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

/// Owner-drawn toolbar button (reference layout): 36px own icon
/// centred 7px below the strip top, label centred under it in the
/// system menu font and ellipsised to the 68px label area; split (queue) buttons
/// keep icon + label in their 70px part and draw a 7x4px #282828
/// dropdown triangle in the 16px part. Disabled: grey icon, #A0A0A0
/// label (measured in both themes).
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
    let o = i32::from(pressed);
    let is_queue = ctl_id == ID_RESUME_ALL || ctl_id == ID_STOP_QUEUE;
    let part_w = if is_queue {
        SPLIT_ICON_W
    } else {
        rc.right - rc.left
    };
    let cx = rc.left + part_w / 2 + o;
    let old_font = SelectObject(hdc, ui_font());
    if let Some(idx) = TOOLBAR.iter().position(|(_, id, _)| *id == ctl_id) {
        draw_svg_icon(
            hdc,
            cx,
            rc.top + ICON_TOP + ICON_SIZE / 2 + o,
            ICON_SIZE,
            TOOLBAR_ICONS[settings().theme.min(1) as usize][idx],
            disabled,
        );
    }
    if is_queue {
        // Triangle rows 30..33 of the button, centred 8px into the
        // dropdown part (measured x=598..604, y=75..78).
        let ax = rc.left + SPLIT_ICON_W + 8;
        let ay = rc.top + 30;
        let tri = [
            POINT { x: ax - 3, y: ay },
            POINT { x: ax + 4, y: ay },
            POINT { x: ax, y: ay + 4 },
        ];
        let brush = CreateSolidBrush(COLORREF(Palette::colorref(0x282828)));
        let old = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
        let _ = Polygon(hdc, &tri);
        let _ = SelectObject(hdc, old);
        let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
    }
    // Label: 68px text area (button inset 1px), rows 45..62 of the
    // button (measured cap top y=71, baseline y=79 from the client top).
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
        top: rc.top + 45,
        right: rc.left + part_w - 1,
        bottom: rc.top + 62,
    };
    let _ = DrawTextW(
        hdc,
        &mut text[..text_len],
        &mut lrc,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    let _ = SelectObject(hdc, old_font);
    LRESULT(1)
}

fn show_tip_of_day() {
    startup_log("tip of the day: opening");
    let mut day = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as usize)
        .unwrap_or(0);
    loop {
        let text = catalog::tip_of_day(day).message;
        // Guard: a panic or a failed creation must never take the
        // main window down with it — log it, turn tips off for good,
        // and carry on with the app.
        let result = std::panic::catch_unwind(|| unsafe { flow::show_tip(&text) });
        match result {
            Ok(Some(true)) => day += 1,
            Ok(Some(false)) => break,
            Ok(None) | Err(_) => {
                startup_log("tip of the day: failed, disabling tips");
                let mut s = settings();
                s.show_tips = false;
                let _ = save_ui_settings(s);
                break;
            }
        }
    }
    startup_log("tip of the day: done");
}

unsafe fn on_create(hwnd: HWND) {
    startup_log("on_create: start");
    let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    // Custom menu strip: native menu bar cannot be recoloured and
    // stayed white in dark mode (owner screenshot). Popup menus are
    // still the build_menu() tree, opened from the strip buttons.
    MENU_ROOT_RAW.store(build_menu().0 as usize, Ordering::Relaxed);
    for (i, label) in MENU_LABELS.iter().enumerate() {
        let btn = create_child(
            w!("BUTTON"),
            label,
            WINDOW_STYLE(BS_OWNERDRAW as u32),
            ID_MENU_BASE + i,
            hwnd,
            hinstance,
        );
        set_ui_font(btn);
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
        set_ui_font(btn);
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
    set_ui_font(cat_label);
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
            // TVS_HASBUTTONS|HASLINES|LINESATROOT|SHOWSELALWAYS. No
            // WS_BORDER: the pane border is the parent's 1px frame.
            WINDOW_STYLE(0x0001 | 0x0002 | 0x0004 | 0x0020) | WS_VSCROLL,
            ID_CATEGORIES,
            hwnd,
            hinstance,
        ),
    );
    set_ui_font(CATEGORY_HWND());
    // TVM_SETITEMHEIGHT=0x111C: 17px rows like the reference.
    send_msg(CATEGORY_HWND(), 0x111C, Some(WPARAM(ROW_H as usize)), None);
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
    set_ui_font(TABLE_HWND());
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

    apply_column_mask();
    SetTimer(hwnd, TIMER_ID, 500, None);
    // Tip of the Day is NEVER shown at startup (owner v0.6.12:
    // window did not stay). Help > Tips (ID_TIPS) still opens it
    // on demand; the show_tips setting no longer auto-opens it.
    startup_log("on_create: startup tip disabled");
    layout(hwnd);
    refresh_table();
    startup_log("on_create: done");
}

/// Reference layout (client px at 96 DPI, see the constants):
/// menu strip 0..21, toolbar 22..91, pane/table from y=92 to 4px
/// above the bottom; pane at x=6..148, table from x=153 to 6px from
/// the right edge. Called on WM_SIZE and on theme change.
unsafe fn layout(hwnd: HWND) {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let (w, h) = (rect.right, rect.bottom);
    // R4 (BUG-FN-23): below 900px client width the two widest optional
    // columns fold away so the essential columns keep room; they come
    // back when the window grows again. Manual hiding (Column chooser)
    // still applies on top of this.
    let narrow = w < 900;
    if narrow != NARROW_FOLD.swap(narrow, Ordering::Relaxed) {
        apply_column_mask();
    }
    let dark = Palette::theme_is_dark(settings().theme);
    // Menu items sized to their label; dark starts at x=1 (text at
    // 13), light at x=0 (text at 7) like the references.
    let pad = MENU_PAD[usize::from(!dark)];
    let menu_btn_h = if dark { MENU_H - 3 } else { MENU_H - 4 };
    let mut menu_x = i32::from(dark);
    for (i, raw) in MENU_HWNDS.iter().enumerate() {
        let btn = hwnd_of(raw);
        let bw = text_width(btn, MENU_LABELS[i]) + 2 * pad;
        if !btn.is_invalid() {
            let _ = MoveWindow(btn, menu_x, 0, bw, menu_btn_h, true);
        }
        menu_x += bw;
    }
    let mut btn_x = 0;
    for (i, raw) in TOOLBAR_HWNDS.iter().enumerate() {
        let btn = hwnd_of(raw);
        if !btn.is_invalid() {
            let _ = MoveWindow(btn, btn_x, MENU_H, TOOLBAR[i].2, TOOLBAR_H, true);
        }
        btn_x += TOOLBAR[i].2;
    }
    let body_y = MENU_H + TOOLBAR_H;
    let cats = CATEGORIES_VISIBLE.load(Ordering::Relaxed);
    let cat_show = if cats { SW_SHOW } else { SW_HIDE };
    for raw in [&CATEGORIES_LABEL_RAW, &CATEGORIES_CLOSE_RAW] {
        let _ = ShowWindow(hwnd_of(raw), cat_show);
    }
    let _ = ShowWindow(CATEGORY_HWND(), cat_show);
    if cats {
        // Pane box (border included): x 6..148, y body_y..h-6.
        let pane_bottom = h - PANE_BOTTOM_MARGIN;
        let _ = MoveWindow(
            hwnd_of(&CATEGORIES_LABEL_RAW),
            PANE_X + 4,
            body_y + 2,
            110,
            PANE_HEADER_H,
            true,
        );
        let _ = MoveWindow(
            hwnd_of(&CATEGORIES_CLOSE_RAW),
            PANE_X + PANE_W - 17,
            body_y + 5,
            12,
            12,
            true,
        );
        let tree_top = body_y + PANE_HEADER_H + 1;
        let _ = MoveWindow(
            CATEGORY_HWND(),
            TREE_X,
            tree_top,
            TREE_W,
            (pane_bottom - tree_top).max(20),
            true,
        );
    }
    // Table: 4px after the pane (or a 6px left margin when the pane
    // is hidden), 6px from the right, 4px above the bottom.
    let table_x = if cats { TABLE_X } else { PANE_X };
    let _ = MoveWindow(
        TABLE_HWND(),
        table_x,
        body_y,
        (w - table_x - TABLE_RIGHT_MARGIN).max(100),
        (h - body_y - TABLE_BOTTOM_MARGIN).max(50),
        true,
    );
    let _ = InvalidateRect(hwnd, None, true);
}

/// Owner removed the bottom status bar entirely (2026-12-29
/// screenshot, red box): feedback text has nowhere to render, so
/// this is intentionally a no-op and the table/tree extend to the
/// bottom edge of the window.
/// R2 (BUG-FN-14): the status bar was removed by the owner's design,
/// but 24 callers still "report" through here. Show the text as a tray
/// balloon instead so the feedback is actually delivered.
unsafe fn set_status(text: &str) {
    tray_balloon("JDM", text, false);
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
/// R7 (BUG-FN-10): per-download "Options on completion" from the
/// Download status dialog — open the file and/or its folder when the
/// download finishes. Keys are written when the checkboxes are ticked.
unsafe fn open_on_completion(id: i64) {
    let read_flag = |key: String| -> bool {
        let app = state();
        app.store
            .lock()
            .ok()
            .and_then(|store| store.get_setting(&key).ok().flatten())
            .as_deref()
            == Some("1")
    };
    let open_file = read_flag(format!("dl.openfile.{id}"));
    let open_folder = read_flag(format!("dl.openfolder.{id}"));
    if !open_file && !open_folder {
        return;
    }
    if let Some((item, _)) = download_snapshot(id) {
        let dest = Path::new(&item.folder).join(&item.file_name);
        if let Some(path) = dest.to_str() {
            if open_file {
                flow::open_path(path, false);
            }
            if open_folder {
                flow::open_path(path, true);
            }
        }
    }
}

/// R7 (BUG-FN-08): start queued downloads up to the scheduler's
/// max_parallel cap, in queue order.
unsafe fn start_queue_slots() {
    let max = scheduler_settings().max_parallel;
    let app = state();
    let running = app
        .live
        .lock()
        .map(|l| {
            l.values()
                .filter(|lp| lp.status == "Downloading" || lp.status == "Probing")
                .count()
        })
        .unwrap_or(0);
    let items = queue_ordered_items();
    let wanted: Vec<(i64, u8, bool, bool, bool)> = items
        .iter()
        .map(|i| {
            (
                i.id.0,
                0,
                i.status == DownloadStatus::Complete,
                i.status == DownloadStatus::Downloading,
                i.status == DownloadStatus::Probing,
            )
        })
        .collect();
    for id in dialog_logic::next_queued(&wanted, max, running) {
        if let Some(item) = items.iter().find(|i| i.id.0 == id).cloned() {
            start_download(item);
        }
    }
}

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
pub(super) fn all_category_names() -> Vec<String> {
    let mut names: Vec<String> = PROP_CATEGORIES.iter().map(|n| n.to_string()).collect();
    if let Ok(customs) = state().custom_categories.lock() {
        names.extend(customs.iter().cloned());
    }
    names
}

/// Category for a file name from the user's (possibly edited)
/// extension lists; "General" when nothing matches.
pub(super) fn default_category_for(file_name: &str) -> String {
    let app = state();
    let cats: Vec<CategoryProperties> = PROP_CATEGORIES
        .iter()
        .map(|name| match app.store.lock() {
            Ok(store) => {
                CategoryProperties::from_lookup(name, |k| store.get_setting(k).ok().flatten())
            }
            Err(_) => CategoryProperties::defaults_for(name),
        })
        .collect();
    category_for_file(file_name, &cats)
        .unwrap_or("General")
        .to_string()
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
        // Owner dark reference: All Downloads, Unfinished and
        // Finished all start expanded (subcategories visible).
        send_msg(CATEGORY_HWND(), 0x1102, Some(WPARAM(2)), Some(LPARAM(h)));
    }
    let g = insert(0, "Grabber projects", "All Downloads");
    let _ = g;
    let q = insert(0, "Queues", "All Downloads");
    insert(q, "Main download queue", "All Downloads");
    insert(q, "Synchronization", "All Downloads");
    // Reference: Grabber projects collapsed, Queues expanded.
    send_msg(CATEGORY_HWND(), 0x1102, Some(WPARAM(2)), Some(LPARAM(q)));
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
    let narrow = NARROW_FOLD.load(Ordering::Relaxed);
    for (i, (_, width)) in COLUMNS.iter().enumerate() {
        // Folded on a narrow window: Last Try (6), Description (7).
        let visible = mask.get(i).copied().unwrap_or(true) && !(narrow && matches!(i, 6 | 7));
        send_msg(
            TABLE_HWND(),
            LVM_SETCOLUMNWIDTH,
            Some(WPARAM(i)),
            Some(LPARAM(if visible { *width as isize } else { 0 })),
        );
    }
}

/// One desired table row: download id, file-type icon, cell texts.
struct TableRow {
    id: i64,
    icon: i32,
    cells: [String; 8],
}

/// Build the 8 cell texts for one item (R1: extracted from the old
/// insert loop so the diff can reuse it).
unsafe fn table_row_for(item: &DownloadItem, live: Option<&LiveProgress>) -> TableRow {
    let downloaded = live.map(|l| l.downloaded).unwrap_or(item.downloaded);
    let raw_total = live.and_then(|l| l.total).or(item.size);
    let speed = live.map(|l| l.speed).unwrap_or(0.0);
    let status = live
        .map(|l| l.status.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| item.status.as_str().to_string());
    let st = if status == "Complete" {
        DownloadStatus::Complete
    } else {
        item.status
    };
    let total = jdm_core::effective_total(downloaded, raw_total, st);
    // Reference Status column is 65px: the state word alone when
    // idle, the percent alone while transferring (nothing clips).
    let status_cell = if st == DownloadStatus::Complete {
        "Complete".to_string()
    } else if matches!(st, DownloadStatus::Downloading | DownloadStatus::Probing) {
        match total {
            Some(t) if t > 0 => format!("{:.1}%", downloaded as f64 / t as f64 * 100.0),
            _ => status,
        }
    } else {
        status
    };
    let eta = match total {
        Some(t) if t > downloaded => format_eta(t - downloaded, speed),
        _ => "--:--".to_string(),
    };
    TableRow {
        id: item.id.0,
        icon: file_icon_index(&item.file_name),
        cells: [
            item.file_name.clone(),
            String::new(),
            total.map(format_size).unwrap_or_else(|| "-".into()),
            status_cell,
            eta,
            if speed > 0.0 {
                format_speed(speed)
            } else {
                "-".into()
            },
            if item.last_try_unix > 0 {
                // R7 (BUG-FN-24): a readable UTC date instead of raw
                // Unix seconds.
                jdm_core::format_unix_dt(item.last_try_unix)
            } else {
                "-".into()
            },
            item.description.clone(),
        ],
    }
}

/// lParam of one row (the download id), read back from the control.
unsafe fn table_row_id(table: HWND, row: usize) -> Option<i64> {
    let mut lvi = LVITEMW {
        mask: LVIF_PARAM,
        iItem: row as i32,
        ..Default::default()
    };
    let ok = send_msg(
        table,
        LVM_GETITEMW,
        None,
        Some(LPARAM(&mut lvi as *mut _ as isize)),
    )
    .0;
    if ok == 0 {
        return None;
    }
    Some(lvi.lParam.0 as i64)
}

unsafe fn insert_table_row(table: HWND, row: usize, data: &TableRow) {
    let mut first = wide(&data.cells[0]);
    let lv = LVITEMW {
        mask: LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM,
        iItem: row as i32,
        iSubItem: 0,
        iImage: data.icon,
        pszText: windows::core::PWSTR(first.as_mut_ptr()),
        lParam: LPARAM(data.id as isize),
        ..Default::default()
    };
    send_msg(
        table,
        LVM_INSERTITEMW,
        None,
        Some(LPARAM(&lv as *const _ as isize)),
    );
    set_table_row_cells(table, row, data);
}

/// Column 0 (name + icon) in one message; the rest separately.
unsafe fn set_table_row_cells(table: HWND, row: usize, data: &TableRow) {
    let mut first = wide(&data.cells[0]);
    let lv = LVITEMW {
        mask: LVIF_TEXT | LVIF_IMAGE,
        iItem: row as i32,
        iSubItem: 0,
        iImage: data.icon,
        pszText: windows::core::PWSTR(first.as_mut_ptr()),
        ..Default::default()
    };
    send_msg(
        table,
        LVM_SETITEMW,
        None,
        Some(LPARAM(&lv as *const _ as isize)),
    );
    for (col, cell) in data.cells.iter().enumerate().skip(1) {
        let mut text = wide(cell);
        let sub = LVITEMW {
            iItem: row as i32,
            iSubItem: col as i32,
            pszText: windows::core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        send_msg(
            table,
            LVM_SETITEMTEXTW,
            Some(WPARAM(row)),
            Some(LPARAM(&sub as *const _ as isize)),
        );
    }
}

unsafe fn select_table_row(table: HWND, row: usize) {
    const LVIS_SELECTED: LIST_VIEW_ITEM_STATE_FLAGS = LIST_VIEW_ITEM_STATE_FLAGS(0x2);
    let clear = LVITEMW {
        stateMask: LVIS_SELECTED,
        ..Default::default()
    };
    let _ = send_msg(
        table,
        LVM_SETITEMSTATE,
        Some(WPARAM(u32::MAX as usize)),
        Some(LPARAM(&clear as *const _ as isize)),
    );
    let select = LVITEMW {
        stateMask: LVIS_SELECTED,
        state: LVIS_SELECTED,
        iItem: row as i32,
        ..Default::default()
    };
    let _ = send_msg(
        table,
        LVM_SETITEMSTATE,
        Some(WPARAM(row)),
        Some(LPARAM(&select as *const _ as isize)),
    );
}

/// R1 (BUG-FN-02/FN-03/PERF-01): update the download table by diffing
/// the row ids kept in each row's `lParam` instead of deleting and
/// reinserting everything twice a second: the selection and scroll
/// position survive, the list does not flicker, and a hidden (tray)
/// window skips the row work — rows refresh on WM_SHOWWINDOW.
unsafe fn refresh_table() {
    let table = TABLE_HWND();
    if table.is_invalid() {
        return;
    }
    let items = arrange_items(visible_items());
    let live = state().live.lock().map(|l| l.clone()).unwrap_or_default();
    let rows: Vec<TableRow> = items
        .iter()
        .map(|item| unsafe { table_row_for(item, live.get(&item.id.0)) })
        .collect();
    update_toolbar_state();
    if !IsWindowVisible(MAIN_HWND()).as_bool() {
        // Hidden in the tray: skip the painting churn entirely.
        return;
    }
    let desired_ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let count = send_msg(table, LVM_GETITEMCOUNT, None, None).0;
    let existing: Vec<i64> = (0..count.max(0) as usize)
        .filter_map(|r| table_row_id(table, r))
        .collect();
    let selected = selected_download_id();
    let top = send_msg(table, LVM_GETTOPINDEX, None, None).0;
    let plan = dialog_logic::row_plan(&existing, &desired_ids);
    if plan.rebuild {
        send_msg(table, LVM_DELETEALLITEMS, None, None);
        for (row, data) in rows.iter().enumerate() {
            insert_table_row(table, row, data);
        }
    } else {
        for r in plan.delete_rows.iter().rev() {
            send_msg(table, LVM_DELETEITEM, Some(WPARAM(*r)), None);
        }
        for (id, pos) in &plan.inserts {
            if let Some(data) = rows.iter().find(|d| d.id == *id) {
                insert_table_row(table, *pos, data);
            }
        }
        for (row, data) in rows.iter().enumerate() {
            set_table_row_cells(table, row, data);
        }
    }
    // Keep the selection and the first visible row where they were.
    if let Some(id) = selected {
        if let Some(row) = rows.iter().position(|d| d.id == id) {
            select_table_row(table, row);
        }
    }
    if top > 0 && !rows.is_empty() {
        let _ = send_msg(
            table,
            LVM_ENSUREVISIBLE,
            Some(WPARAM((top as usize).min(rows.len() - 1))),
            None,
        );
    }
}

/// Grey out toolbar buttons with nothing to act on, like the
/// reference (Resume/Stop/Stop All/Delete grey on an empty list).
unsafe fn update_toolbar_state() {
    let items = state().items.lock().map(|i| i.clone()).unwrap_or_default();
    // R5 (BUG-FN-16): per-download buttons follow the selection, not
    // the list state — clicking them with no selection no longer
    // silently does nothing.
    let sel = selected_download_id().and_then(download_snapshot);
    let resumable = sel
        .as_ref()
        .map(|(i, _)| {
            matches!(
                i.status,
                DownloadStatus::Paused
                    | DownloadStatus::Stopped
                    | DownloadStatus::Error
                    | DownloadStatus::Queued
            )
        })
        .unwrap_or(false);
    let active = sel
        .as_ref()
        .map(|(i, _)| {
            matches!(
                i.status,
                DownloadStatus::Downloading | DownloadStatus::Probing
            )
        })
        .unwrap_or(false);
    let any_active = items.iter().any(|i| {
        matches!(
            i.status,
            DownloadStatus::Downloading | DownloadStatus::Probing
        )
    });
    for (i, (_, id, _)) in TOOLBAR.iter().enumerate() {
        let enabled = match *id {
            ID_RESUME => resumable,
            ID_STOP => active,
            ID_STOP_ALL => any_active,
            ID_DELETE => sel.is_some(),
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
    let table = TABLE_HWND();
    let idx = send_msg(
        table,
        LVM_GETNEXTITEM,
        Some(WPARAM(usize::MAX)),
        Some(LPARAM(LVNI_SELECTED as isize)),
    )
    .0;
    if idx < 0 {
        return None;
    }
    // The download id lives in the row's lParam (R1: BUG-FN-03) —
    // row position no longer depends on the unsorted item list, so
    // actions cannot hit the wrong download after Arrange files.
    table_row_id(table, idx as usize)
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

/// HLS/DASH detection: fragment marker set by the video picker
/// (`#jdm-hls`, `#jdm-dash-<bandwidth>`), or a manifest URL shape.
fn media_kind(url: &str) -> Option<&'static str> {
    let lower = url.to_ascii_lowercase();
    if lower.contains("#jdm-hls")
        || lower
            .split(['?', '#'])
            .next()
            .is_some_and(|p| p.ends_with(".m3u8"))
    {
        Some("hls")
    } else if lower.contains("#jdm-dash")
        || lower
            .split(['?', '#'])
            .next()
            .is_some_and(|p| p.ends_with(".mpd"))
    {
        Some("dash")
    } else {
        None
    }
}

fn dash_bandwidth_cap(url: &str) -> Option<u64> {
    let marker = "#jdm-dash-";
    let at = url.find(marker)? + marker.len();
    let digits: String = url[at..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u64>().ok().filter(|n| *n > 0)
}

fn start_download(item: DownloadItem) {
    let app = state();
    let id = item.id.0;
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut cancels) = app.cancels.lock() {
        cancels.insert(id, Arc::clone(&cancel));
    }
    std::thread::spawn(move || {
        let mut item = item;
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
        let (session, proxy_auth) = app
            .session_auth
            .lock()
            .map(|map| (map.get(&host).cloned(), map.get("proxy").cloned()))
            .unwrap_or((None, None));
        // R15: a saved Sites Logins entry (Configuration) fills in when
        // no session credential exists for this host.
        let auth = session.or_else(|| {
            let text = app
                .store
                .lock()
                .ok()
                .and_then(|s| s.get_setting("sites.logins").ok().flatten())
                .unwrap_or_default();
            crate::dialog_logic::find_site_login(
                &crate::dialog_logic::parse_site_logins(&text),
                &host,
            )
            .map(|l| Credentials {
                username: l.username.clone(),
                password: l.password.clone(),
            })
        });
        let adapter = EngineAdapterOptions::from_settings(&ui, item.connections, auth, proxy_auth);
        let warnings = adapter.unenforced_warnings(&ui);
        if !warnings.is_empty() {
            unsafe { set_status(&format!("Note: {}", warnings.join("; "))) };
        }
        let browser_headers = app
            .session_headers
            .lock()
            .ok()
            .and_then(|m| m.get(&id).cloned())
            .unwrap_or_default();
        let mut opts = jdm_engine::DownloadOptions {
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
            referer: browser_headers
                .referer
                .clone()
                .or_else(|| item.referer.clone()),
            max_bandwidth_bps: dash_bandwidth_cap(&item.url),
            // Browser UA wins for captured downloads (CDN signed for it).
            user_agent: browser_headers
                .user_agent
                .clone()
                .or(adapter.user_agent.clone()),
            extra_headers: browser_headers.pairs(),
            ..Default::default()
        };
        'attempt: loop {
            set_live(item.downloaded, item.size, 0.0, "Probing");
            // HLS/DASH manifests are not probed as files (the manifest
            // itself would rename/size the download); the media engine
            // fetches and parses them directly.
            let probe_result = if media_kind(&item.url).is_some() {
                Ok(jdm_engine::ProbeResult {
                    status: 200,
                    final_url: item.url.clone(),
                    content_length: None,
                    accept_ranges: false,
                    resumable: false,
                    file_name: None,
                    content_type: None,
                    http2: false,
                    validator: None,
                })
            } else {
                jdm_engine::probe_with_options(&item.url, &opts)
            };
            match probe_result {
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
                Err(jdm_engine::EngineError::Http { status, .. })
                    if status == 401 || status == 407 =>
                {
                    set_live(item.downloaded, item.size, 0.0, "Authentication required");
                    if let Ok(store) = app.store.lock() {
                        let _ =
                            store.update_progress(item.id, item.downloaded, DownloadStatus::Error);
                    }
                    app.refresh_items();
                    queue_auth_prompt(id, &item.url, status == 407);
                    return;
                }
                Err(e) => {
                    if matches!(e, jdm_engine::EngineError::Http { status: 403, .. }) {
                        let alt = app.session_alternates.lock().ok().and_then(|mut m| {
                            m.get_mut(&id).and_then(|v| {
                                if v.is_empty() {
                                    None
                                } else {
                                    Some(v.remove(0))
                                }
                            })
                        });
                        if let Some(alt) = alt {
                            startup_log("download: 403, retrying fresh alternate format");
                            item.url = match alt.kind.as_str() {
                                "hls" => format!("{}#jdm-hls", alt.url),
                                "dash" => format!("{}#jdm-dash-{}", alt.url, alt.bitrate),
                                _ => alt.url.clone(),
                            };
                            if !alt.headers.is_empty() {
                                opts.extra_headers = alt.headers.pairs();
                                if alt.headers.user_agent.is_some() {
                                    opts.user_agent = alt.headers.user_agent.clone();
                                }
                                if alt.headers.referer.is_some() {
                                    opts.referer = alt.headers.referer.clone();
                                }
                                if let Ok(mut m) = app.session_headers.lock() {
                                    m.insert(id, alt.headers.clone());
                                }
                            }
                            if let Ok(store) = app.store.lock() {
                                let _ = store.update_url(item.id, &item.url);
                            }
                            continue 'attempt;
                        }
                    }
                    startup_log(&format!(
                        "download error: {e} host={} query_keys={} cookie={} ua={} referer={} origin={}",
                        host,
                        item.url.split('?').nth(1).map(|q| q.split('&').filter_map(|kv| kv.split('=').next()).collect::<Vec<_>>().join(",")).unwrap_or_default(),
                        browser_headers.cookie.is_some(),
                        browser_headers.user_agent.is_some(),
                        browser_headers.referer.is_some(),
                        browser_headers.origin.is_some(),
                    ));
                    set_live(item.downloaded, item.size, 0.0, &format!("Error: {e}"));
                    if let Ok(store) = app.store.lock() {
                        let _ =
                            store.update_progress(item.id, item.downloaded, DownloadStatus::Error);
                    }
                    app.refresh_items();
                    return;
                }
            }
            let app2 = Arc::clone(&app);
            let progress = |info: jdm_engine::ProgressInfo| {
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
            };
            let result = match media_kind(&item.url) {
                Some("hls") => jdm_engine::download_hls_ex(&item.url, &dest, &opts, progress),
                Some("dash") => jdm_engine::download_dash_ex(&item.url, &dest, &opts, progress),
                _ => jdm_engine::download_ex(&item.url, &dest, &opts, progress),
            };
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
                        let _ = store.update_progress(
                            item.id,
                            out.downloaded,
                            DownloadStatus::Complete,
                        );
                    }
                }
                Err(jdm_engine::EngineError::Http { status, .. })
                    if status == 401 || status == 407 =>
                {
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
                    if done == 0 && matches!(e, jdm_engine::EngineError::Http { status: 403, .. }) {
                        let alt = app.session_alternates.lock().ok().and_then(|mut m| {
                            m.get_mut(&id).and_then(|v| {
                                if v.is_empty() {
                                    None
                                } else {
                                    Some(v.remove(0))
                                }
                            })
                        });
                        if let Some(alt) = alt {
                            startup_log("download: 403, retrying fresh alternate format");
                            item.url = alt.url.clone();
                            if !alt.headers.is_empty() {
                                opts.extra_headers = alt.headers.pairs();
                                if let Ok(mut m) = app.session_headers.lock() {
                                    m.insert(id, alt.headers.clone());
                                }
                            }
                            if let Ok(store) = app.store.lock() {
                                let _ = store.update_url(item.id, &item.url);
                            }
                            continue 'attempt;
                        }
                    }
                    set_live(done, item.size, 0.0, &format!("Error: {e}"));
                    if let Ok(store) = app.store.lock() {
                        let _ = store.update_progress(item.id, done, DownloadStatus::Error);
                    }
                }
            }
            app.refresh_items();
            break 'attempt;
        }
    });
}

/// Timer work besides the table refresh: completion/error balloons and
/// the scheduler start/stop edge trigger.
/// R0 (BUG-FN-01): browser-capture delivery. The native host writes one
/// JSON file per captured request into the spool directory
/// (`%LOCALAPPDATA%\JDM\spool`, env override `JDM_SPOOL_DIR`); this
/// consumes them every timer tick and deletes each file after it has
/// been handled. Unparsable or pruned files are dropped so they are
/// never retried forever (pure parsing/scan logic: `crate::spool`).
/// Browser video panel / context menu: show the format picker
/// (resolution, size, bitrate, audio/video) and download the chosen
/// format. Video-only adaptive formats also queue the best audio
/// companion as a second file (no muxer is bundled). Protected
/// formats are listed but cannot be downloaded.
unsafe fn handle_video_candidate(
    page_url: String,
    media_url: Option<String>,
    title: Option<String>,
    formats: Vec<jdm_msghost::VideoFormat>,
    headers: jdm_msghost::RequestHeaders,
) {
    let title = title.unwrap_or_else(|| "Video".to_string());
    if formats.is_empty() {
        // No format list (older extension / plain media element):
        // a directly downloadable media URL still becomes a download.
        if let Some(media) = media_url.filter(|u| jdm_msghost::valid_download_url(u)) {
            let mut opts = AddOptions {
                prompt: false,
                ..Default::default()
            };
            opts.description = title;
            opts.referer = Some(page_url);
            opts.headers = headers;
            add_download_with(&media, &opts);
        } else {
            message(
                MAIN_HWND(),
                "Download video",
                "No downloadable formats were found on this page.\nOpen the video page, start playback, then click the JDM panel again.",
            );
        }
        return;
    }
    let labels: Vec<String> = formats
        .iter()
        .map(crate::spool::format_display_label)
        .collect();
    let Some(choice) = dialogs::show_video_formats(&title, &labels) else {
        return;
    };
    let Some(chosen) = formats.get(choice) else {
        return;
    };
    if chosen.protected || chosen.url.is_empty() {
        message(
            MAIN_HWND(),
            "Download video",
            "This format is protected by the site and cannot be downloaded directly.\nChoose a format without the \"protected\" mark.",
        );
        return;
    }
    let queue = |f: &jdm_msghost::VideoFormat, suffix: &str| {
        // Manifest kind rides in the URL fragment (engine strips it);
        // DASH also carries the bandwidth cap of the chosen
        // representation so the picker choice is honoured on resume.
        let url = match f.kind.as_str() {
            "hls" => format!("{}#jdm-hls", f.url),
            "dash" => format!("{}#jdm-dash-{}", f.url, f.bitrate),
            _ => f.url.clone(),
        };
        let mut opts = AddOptions {
            prompt: false,
            ..Default::default()
        };
        opts.file_name = Some(crate::spool::video_file_name(
            &format!("{title}{suffix}"),
            f,
        ));
        opts.description = page_url.clone();
        opts.referer = Some(page_url.clone());
        opts.headers = headers.merged(&f.headers);
        // Fresh-format retry pool: same kind/audio shape first, then
        // closest height/bitrate; protected/empty/current excluded.
        let mut alts: Vec<_> = formats
            .iter()
            .filter(|a| {
                !a.protected
                    && !a.url.is_empty()
                    && a.url != f.url
                    && a.has_video == f.has_video
                    && a.has_audio == f.has_audio
            })
            .cloned()
            .collect();
        alts.sort_by_key(|a| ((a.height - f.height).abs(), (a.bitrate - f.bitrate).abs()));
        opts.alternates = alts;
        opts.category = Some(if f.has_video { "Video" } else { "Music" }.to_string());
        add_download_with(&url, &opts)
    };
    if queue(chosen, "") && chosen.has_video && !chosen.has_audio {
        // Adaptive video-only: queue the best audio companion too.
        if let Some(audio) = formats
            .iter()
            .filter(|f| !f.has_video && f.has_audio && !f.url.is_empty() && !f.protected)
            .max_by_key(|f| f.bitrate)
        {
            queue(audio, "");
        }
    }
}

unsafe fn drain_spool() {
    let dir = jdm_msghost::default_spool_dir();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let scanned = crate::spool::scan_dir(&dir, now);
    if scanned.is_empty() {
        return;
    }
    for entry in scanned {
        match entry.record {
            Some(crate::spool::SpoolRecord::Download(d)) => {
                let mut opts = AddOptions {
                    prompt: false,
                    ..Default::default()
                };
                if let Some(name) = &d.filename {
                    let safe = jdm_core::sanitize_file_name(name);
                    if !safe.is_empty() {
                        opts.file_name = Some(safe);
                    }
                }
                if let Some(page) = &d.page_url {
                    opts.description = page.clone();
                }
                opts.referer = d.referer.clone().or_else(|| d.headers.referer.clone());
                opts.headers = d.headers.clone();
                add_download_with(&d.url, &opts);
            }
            Some(crate::spool::SpoolRecord::VideoCandidate {
                page_url,
                media_url,
                title,
                formats,
                headers,
            }) => {
                handle_video_candidate(page_url, media_url, title, formats, headers);
            }
            None => {}
        }
        // Handled (added, dropped or unparsable): never seen again.
        let _ = std::fs::remove_file(&entry.path);
    }
}

unsafe fn on_timer() {
    static FIRST_TICK: AtomicBool = AtomicBool::new(true);
    static TICKS: AtomicUsize = AtomicUsize::new(0);
    if FIRST_TICK.swap(false, Ordering::Relaxed) {
        startup_log("on_timer: first tick");
    }
    // v0.6.17 minimal-safe startup: NO auto browser prompt and NO
    // auto Tip at startup (owner: window opens then closes). The
    // browser prompt is manual only (Help > Browser extension).
    let tick = TICKS.fetch_add(1, Ordering::Relaxed);
    if tick == 0 {
        startup_log("on_timer: startup minimal (no auto prompt/tip)");
    }
    if tick == 2 {
        // CI/Wine visual test hook: JDM_TEST_DIALOG=delete|options|
        // about|registration|scheduler|video opens that popup once so
        // capture.ps1 can screenshot every dialog flat dark/light.
        if let Ok(name) = std::env::var("JDM_TEST_DIALOG") {
            match name.as_str() {
                "delete" => {
                    let _ = confirm(
                        MAIN_HWND(),
                        "Delete Download",
                        "Delete \"example.zip\" from the download list?",
                    );
                }
                "options" => dialogs::show_options(),
                "about" => dialogs::show_about(),
                "registration" => dialogs::show_registration(),
                "scheduler" => dialogs::show_scheduler(),
                "video" => {
                    let _ = dialogs::show_video_formats(
                        "Download this video",
                        &[
                            "720p - 1280x720 - MP4 - 28.6 MB - 2.0 Mbps - video+audio".into(),
                            "360p - 640x360 - MP4 - 9.1 MB - 0.7 Mbps - video+audio".into(),
                        ],
                    );
                }
                _ => {}
            }
        }
    }
    if tick < 4 {
        // First ~2 s: only keep the table fresh; spool/scheduler/
        // clipboard/auth work starts after the window has settled.
        refresh_table();
        return;
    }
    if tick == 4 {
        startup_log("on_timer: full timer work enabled");
    }
    drain_spool();
    refresh_table();
    let app = state();
    let s = settings();
    // Balloons + sounds (#71) on transitions into Complete / Error.
    // R6 (BUG-FN-06): the transition tracking now runs whenever any
    // notification is configured — the complete dialog used to sit
    // inside this `if`, so with toast/sound flags all off it never
    // appeared even when enabled.
    if s.toast_on_complete || s.toast_on_error || s.play_sounds || s.show_complete_dialog {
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
                        // IDM-style "Download complete" dialog (file info
                        // from the store; only for downloads with a file).
                        if s.show_complete_dialog {
                            if let Some(item) = app
                                .items
                                .lock()
                                .ok()
                                .and_then(|items| items.iter().find(|i| i.id.0 == *id).cloned())
                            {
                                flow::show_complete(&item.file_name, &item.folder);
                            }
                        }
                        if dialog_logic::should_play_sound(
                            s.play_sounds,
                            s.sound_on_complete,
                            s.sound_on_error,
                            dialog_logic::SoundEvent::Complete,
                        ) {
                            play_event_sound(false);
                        }
                        // R7 (BUG-FN-08): a finished download frees a
                        // queue slot; start the next one.
                        if QUEUE_ACTIVE.load(Ordering::Relaxed) {
                            start_queue_slots();
                        }
                        // Per-download "Options on completion" (R7,
                        // BUG-FN-10): open file / folder when asked.
                        open_on_completion(*id);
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
    if !dialogs::generic_open() && !dialogs::countdown_open() && !dialogs::modal_open() {
        check_scheduled_starts();
        check_clipboard();
        check_queue_drain();
    }
}

/// Save folder for a category: Category Properties folder if set,
/// else the default download folder.
pub(super) fn download_dir_for(category: &str) -> PathBuf {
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
pub(super) struct AddOptions {
    pub(super) folder: Option<String>,
    pub(super) category: Option<String>,
    pub(super) referer: Option<String>,
    pub(super) connections: u32, // 0 = Options default
    pub(super) description: String,
    pub(super) start_now: bool,
    pub(super) prompt: bool,
    /// File name typed in the Download File Info dialog, if any.
    pub(super) file_name: Option<String>,
    pub(super) headers: jdm_msghost::RequestHeaders,
    pub(super) alternates: Vec<jdm_msghost::VideoFormat>,
}

impl Default for AddOptions {
    fn default() -> Self {
        Self {
            folder: None,
            category: None,
            referer: None,
            connections: 0,
            description: String::new(),
            start_now: true,
            prompt: true,
            file_name: None,
            headers: Default::default(),
            alternates: Vec::new(),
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

pub(super) unsafe fn add_download_with(url: &str, opts: &AddOptions) -> bool {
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
        // IDM-style "Duplicate download link" handling; the Configuration
        // dialog can replace the prompt with a fixed action.
        let choice = match settings().duplicate_action {
            1 => flow::DuplicateChoice::Numbered,
            2 => flow::DuplicateChoice::Overwrite,
            3 => flow::DuplicateChoice::Resume,
            _ => flow::show_duplicate(url),
        };
        match choice {
            flow::DuplicateChoice::Cancel => return false,
            flow::DuplicateChoice::Resume => {
                // Keep the existing entry: start it again if it is not
                // complete; the engine resumes from the saved state.
                let existing = app
                    .items
                    .lock()
                    .ok()
                    .and_then(|items| items.iter().find(|i| i.url == url).cloned());
                if let Some(item) = existing {
                    if !opts.headers.is_empty() {
                        if let Ok(mut m) = app.session_headers.lock() {
                            m.insert(item.id.0, opts.headers.clone());
                        }
                    }
                    if item.status != DownloadStatus::Complete {
                        start_download(item);
                    } else if let Some(folder) = Path::new(&item.folder).to_str() {
                        flow::show_complete(&item.file_name, folder);
                    }
                    refresh_table();
                }
                return false;
            }
            flow::DuplicateChoice::Overwrite => {
                let existing = app
                    .items
                    .lock()
                    .ok()
                    .and_then(|items| items.iter().find(|i| i.url == url).cloned());
                if let Some(item) = existing {
                    stop_download(item.id.0);
                    if let Ok(store) = app.store.lock() {
                        let _ = store.delete_download(jdm_core::DownloadId(item.id.0));
                    }
                    let dest = Path::new(&item.folder).join(&item.file_name);
                    let _ = std::fs::remove_file(&dest);
                    let _ = std::fs::remove_file(jdm_engine::state_path_for(&dest));
                    app.refresh_items();
                }
            }
            flow::DuplicateChoice::Numbered => {}
        }
    }
    let mut file_name = jdm_core::file_name_from_url(url);
    if opts.file_name.is_none() && duplicate {
        // Numbered duplicate: never reuse the existing file.
        let category = opts
            .category
            .clone()
            .unwrap_or_else(|| default_category_for(&file_name));
        file_name = unique_file_name(&download_dir_for(&category), &file_name);
    }
    if let Some(name) = &opts.file_name {
        file_name = name.clone();
    }
    // Category from the user's (possibly edited) extension lists,
    // unless the dialog or #20 picked one explicitly.
    let category = match &opts.category {
        Some(category) => category.clone(),
        None => default_category_for(&file_name),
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
    item.referer = opts.referer.clone();
    if let Ok(store) = app.store.lock() {
        if let Ok(new_id) = store.insert_download(&item) {
            item.id = new_id;
        }
    }
    if item.id.0 > 0 {
        if !opts.headers.is_empty() {
            if let Ok(mut m) = app.session_headers.lock() {
                m.insert(item.id.0, opts.headers.clone());
            }
        }
        if !opts.alternates.is_empty() {
            if let Ok(mut m) = app.session_alternates.lock() {
                m.insert(item.id.0, opts.alternates.clone());
            }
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

/// Add URL: the IDM-style "Download File Info" dialog (URL, category,
/// save path, description; Download Later / Start Download).
unsafe fn add_url_dialog(parent: HWND) {
    let _ = parent;
    flow::show_file_info("");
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

pub(super) fn update_settings(edit: impl FnOnce(&mut UiSettings)) {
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
                message_error(hwnd, "Column Chooser", &e);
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
                message_error(hwnd, "Status Filter", &e);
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
        Err(e) => message_error(hwnd, "Sort Options", &e),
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
            message_error(hwnd, "New Category", &e);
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
        Err(e) => message_error(hwnd, "Rename Category", &e),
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
            message_error(hwnd, "Move Download", &e);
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
                message_error(hwnd, "Add Download (Advanced)", &e);
                return;
            }
        };
    let category = if field(2).trim().is_empty() {
        None
    } else {
        match dialog_logic::resolve_category_name(&field(2), &all_category_names()) {
            Ok(c) => Some(c),
            Err(e) => {
                message_error(hwnd, "Add Download (Advanced)", &e);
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
            referer: None,
            connections,
            description: field(4).trim().to_string(),
            start_now,
            prompt: true,
            file_name: None,
            headers: Default::default(),
            alternates: Vec::new(),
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
            message_error(hwnd, "Batch Download", &e);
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
                Err(e) => {
                    message_error(hwnd, "Export List", &format!("Writing {path} failed:\n{e}"))
                }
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
                    message_error(hwnd, "Save Path", &e);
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
        Err(e) => message_error(hwnd, "Category Picker", &e),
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
            message_error(hwnd, "Start Later", &e);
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
        Err(e) => message_error(hwnd, "Refresh Session Link", &e),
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
                message_error(hwnd, "Speed Limit", &e);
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
            message_error(hwnd, "Hotkey Settings", &e);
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
            // Feedback already delivered by the toast_on_complete
            // balloon above (R2: no duplicate report).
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
            destroy_main(3);
        }
        QueueCompleteAction::ShutdownPc => {
            // #51 cancellable countdown first, never silent.
            if dialogs::show_shutdown_countdown(30) {
                if let Err(e) = dialogs::shutdown_pc() {
                    message_error(
                        MAIN_HWND(),
                        "Shutdown",
                        &format!("The PC could not be shut down:\n{e}"),
                    );
                }
            } else if s.toast_on_complete {
                tray_balloon("Shutdown cancelled", "The PC will stay on.", false);
            }
        }
    }
}

pub(crate) unsafe fn on_command(hwnd: HWND, id: usize) {
    let app = state();
    if (ID_MENU_BASE..ID_MENU_BASE + MENU_LABELS.len()).contains(&id) {
        let idx = id - ID_MENU_BASE;
        if idx == MENU_LABELS.len() - 1 {
            dialogs::show_registration();
            return;
        }
        let root = HMENU(MENU_ROOT_RAW.load(Ordering::Relaxed) as *mut _);
        static MENU_STYLED: AtomicBool = AtomicBool::new(false);
        if !MENU_STYLED.swap(true, Ordering::Relaxed) {
            let _ = style_menu_flat(root);
            startup_log("menu: flat styling applied on first open");
        }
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
            sync_categories_menu();
            layout(hwnd);
        }
        ID_TOGGLE_CATEGORIES => {
            let v = !CATEGORIES_VISIBLE.load(Ordering::Relaxed);
            CATEGORIES_VISIBLE.store(v, Ordering::Relaxed);
            sync_categories_menu();
            layout(hwnd);
        }
        ID_ADD => add_url_dialog(hwnd),
        ID_EXIT => {
            startup_log("command: ID_EXIT");
            destroy_main(2);
        }
        ID_TRAY_SHOW => show_main_window(),
        ID_STOP => {
            if let Some(did) = selected_download_id() {
                stop_download(did);
            }
        }
        ID_STOP_ALL => {
            // Pause All / Stop All behave the same here: cancel flag =
            // paused with the partial file kept, Resume can continue.
            if let Ok(cancels) = app.cancels.lock() {
                for c in cancels.values() {
                    c.store(true, Ordering::Relaxed);
                }
            }
        }
        ID_STOP_QUEUE => {
            // R7 (BUG-FN-08): Stop queue also stops feeding new
            // downloads (Stop All leaves a started queue active).
            QUEUE_ACTIVE.store(false, Ordering::Relaxed);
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
            // R7 (BUG-FN-08): start at most sched.max_parallel downloads
            // (not every non-complete item at once) and keep feeding
            // the queue on completion while it is active.
            QUEUE_ACTIVE.store(true, Ordering::Relaxed);
            start_queue_slots();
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
        ID_ADD_BATCH_CLIP => add_batch_from_clipboard(hwnd),
        ID_REDOWNLOAD => {
            if let Some(did) = selected_download_id() {
                let app = state();
                let item = app
                    .items
                    .lock()
                    .ok()
                    .and_then(|items| items.iter().find(|i| i.id.0 == did).cloned());
                if let Some(item) = item {
                    // R6 (BUG-FN-07): Redownload deletes the finished
                    // file from disk — ask first, like Delete does.
                    if !confirm(
                        hwnd,
                        "Redownload",
                        &format!(
                            "Redownload \"{}\"?\n\nThe existing file ({} bytes downloaded) will be deleted.",
                            item.file_name, item.downloaded
                        ),
                    ) {
                        return;
                    }
                    stop_download(did);
                    if let Ok(store) = app.store.lock() {
                        let _ = store.delete_download(jdm_core::DownloadId(item.id.0));
                    }
                    let dest = Path::new(&item.folder).join(&item.file_name);
                    let _ = std::fs::remove_file(&dest);
                    let _ = std::fs::remove_file(jdm_engine::state_path_for(&dest));
                    app.refresh_items();
                    let opts = AddOptions {
                        folder: Some(item.folder.clone()),
                        category: Some(item.category.clone()),
                        referer: item.referer.clone(),
                        connections: item.connections,
                        description: item.description.clone(),
                        start_now: true,
                        prompt: false,
                        file_name: Some(item.file_name.clone()),
                        ..Default::default()
                    };
                    add_download_with(&item.url, &opts);
                    refresh_table();
                }
            }
        }
        ID_FIND_NEXT => dlg_search(hwnd),
        id if (ID_ARRANGE_BASE..ID_ARRANGE_BASE + ARRANGE_LABELS.len()).contains(&id) => {
            ARRANGE_COL.store(id - ID_ARRANGE_BASE, Ordering::Relaxed);
            refresh_table();
        }
        id if (ID_LANG_BASE..ID_LANG_BASE + 2).contains(&id) => {
            let mut s = settings();
            s.language = if id == ID_LANG_BASE + 1 {
                "\u{09ac}\u{09be}\u{0982}\u{09b2}\u{09be}".into()
            } else {
                "English".into()
            };
            let _ = save_ui_settings(s);
            apply_theme();
        }
        ID_HELP_CONTENTS => dialogs::open_help_file("jdm.html"),
        ID_HELP_TUTOR => dialogs::open_help_file("tutor.html"),
        ID_HELP_SCHED => dialogs::open_help_file("scheduler.html"),
        ID_HELP_GRABBER => dialogs::open_help_file("grabber.html"),
        ID_HOMEPAGE => open_url(HOMEPAGE_URL),
        ID_CONTACT_US => open_url(&format!("{HOMEPAGE_URL}/issues")),
        // Own licensing flow (never IDM serials): Order online opens
        // the Registration dialog with our serial instructions.
        ID_ORDER_ONLINE => dialogs::show_registration(),
        ID_CHECK_UPDATES => dialogs::show_quick_update(),
        ID_SPEED_ON => {
            let mut s = settings();
            if s.speed_limit_kbps == 0 {
                s.speed_limit_kbps = SPEED_LIMIT_SAVED.load(Ordering::Relaxed) as u32;
            }
            let _ = save_ui_settings(s);
        }
        ID_SPEED_OFF => {
            let mut s = settings();
            if s.speed_limit_kbps > 0 {
                SPEED_LIMIT_SAVED.store(s.speed_limit_kbps as usize, Ordering::Relaxed);
            }
            s.speed_limit_kbps = 0;
            let _ = save_ui_settings(s);
        }
        ID_DROP_TARGET => show_drop_target(),
        ID_CTX_OPEN => open_selected(0),
        ID_CTX_OPEN_WITH => open_selected(1),
        ID_CTX_FOLDER => open_selected(2),
        ID_TIPS => show_tip_of_day(),
        ID_BROWSER_EXT => maybe_browser_install_prompt(true),
        ID_OPEN_EXT_FOLDER => open_extension_folder(hwnd),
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
        WM_GETMINMAXINFO => {
            // R4 (BUG-FN-23): the window can no longer shrink below the
            // toolbar width and the pane/table minimum height.
            let info = &mut *(lparam.0 as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT { x: 780, y: 420 };
            LRESULT(0)
        }
        m if m == TASKBAR_MSG.load(Ordering::Relaxed) && m != 0 => {
            // R4 (BUG-FN-25): Explorer restarted — the tray icon has to
            // be created again or it disappears for good.
            if TRAY_ADDED.load(Ordering::Relaxed) {
                tray_remove();
                tray_add();
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if wparam.0 as u32 == SIZE_MINIMIZED && settings().minimize_to_tray {
                startup_log("main window: WM_SIZE minimized -> hide to tray");
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else {
                layout(hwnd);
            }
            LRESULT(0)
        }
        WM_MEASUREITEM => {
            // Flat popup menu items (CtlType ODT_MENU = 1).
            if *(lparam.0 as *const u32) == 1 {
                measure_flat_menu_item(lparam)
            } else {
                LRESULT(0)
            }
        }
        WM_DRAWITEM => {
            if *(lparam.0 as *const u32) == 1 {
                return draw_flat_menu_item(lparam);
            }
            let ctl_id = *((lparam.0 as *const u8).add(4) as *const u32) as usize;
            if ctl_id == ID_CAT_CLOSE {
                let base = lparam.0 as *const u8;
                let hdc = HDC(*(base.add(32) as *const isize) as *mut _);
                let rc = *(base.add(40) as *const RECT);
                let pal = palette();
                let bg = CreateSolidBrush(COLORREF(Palette::colorref(pal.bg)));
                let _ = FillRect(hdc, &rc, bg);
                let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(bg.0));
                // Bold "x" glyph (~8x7px, measured at x=134..141).
                let pen = CreatePen(PS_SOLID, 2, COLORREF(Palette::colorref(pal.text)));
                let old_pen = SelectObject(hdc, windows::Win32::Graphics::Gdi::HGDIOBJ(pen.0));
                let _ = MoveToEx(hdc, rc.left + 3, rc.top + 3, None);
                let _ = LineTo(hdc, rc.right - 3, rc.bottom - 3);
                let _ = MoveToEx(hdc, rc.right - 3, rc.top + 3, None);
                let _ = LineTo(hdc, rc.left + 3, rc.bottom - 3);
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
            let dark = Palette::theme_is_dark(settings().theme);
            let fill = |top: i32, bottom: i32, rgb: u32| {
                let band = RECT {
                    left: rect.left,
                    top,
                    right: rect.right,
                    bottom,
                };
                let brush = CreateSolidBrush(COLORREF(Palette::colorref(rgb)));
                let _ = FillRect(hdc, &band, brush);
                let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
            };
            // Toolbar strip + every body margin is the surface colour
            // (measured #393939 / #F0F0F0 around the pane and table).
            fill(rect.top, rect.bottom, pal.surface);
            // Menu strip: label rows, shadow row, then the 3px edge.
            let label_rows = if dark { MENU_H - 3 } else { MENU_H - 4 };
            fill(rect.top, label_rows, pal.menu_bg);
            let shadow = if pal.is_classic() && !dark {
                0xF2F2F2
            } else {
                pal.menu_bg
            };
            fill(label_rows, label_rows + 1, shadow);
            let (e0, e1, e2) = pal.menu_edge();
            fill(MENU_H - 3, MENU_H - 2, e0);
            fill(MENU_H - 2, MENU_H - 1, e1);
            fill(MENU_H - 1, MENU_H, e2);
            // Categories pane: 1px frame x=6..148 down to 5px above
            // the bottom (measured #DCDCDC in both references).
            if CATEGORIES_VISIBLE.load(Ordering::Relaxed) {
                let frame = RECT {
                    left: PANE_X,
                    top: MENU_H + TOOLBAR_H,
                    right: PANE_X + PANE_W,
                    bottom: rect.bottom - PANE_BOTTOM_MARGIN,
                };
                let brush = CreateSolidBrush(COLORREF(Palette::colorref(pal.pane_border())));
                let _ = FrameRect(hdc, &frame, brush);
                let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
            }
            LRESULT(1)
        }
        WM_TIMER => {
            // A panic in timer work must not kill the app window:
            // crash.log gets the panic (hook), startup.log the guard.
            if std::panic::catch_unwind(|| unsafe { on_timer() }).is_err() {
                startup_log("on_timer: panic caught, app continues");
            }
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
        WM_INITMENUPOPUP => {
            update_menu_checks(HMENU(wparam.0 as *mut core::ffi::c_void));
            LRESULT(0)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
            if hdr.idFrom == ID_TABLE && hdr.code == windows::Win32::UI::Controls::NM_RCLICK {
                // Select the row under the cursor before the menu opens.
                let hit = &*(lparam.0 as *const windows::Win32::UI::Controls::NMITEMACTIVATE);
                // LVIS_SELECTED = 0x2; LVM_SETITEMSTATE is imported
                // (the old local 0x1100+43 constant was in the wrong
                // message range — LVM_FIRST is 0x1000 — so right-click
                // row selection never actually selected the row).
                const LVIS_SELECTED: LIST_VIEW_ITEM_STATE_FLAGS = LIST_VIEW_ITEM_STATE_FLAGS(0x2);
                let clear = LVITEMW {
                    stateMask: LVIS_SELECTED,
                    ..Default::default()
                };
                let _ = send_msg(
                    TABLE_HWND(),
                    LVM_SETITEMSTATE,
                    Some(WPARAM(u32::MAX as usize)),
                    Some(LPARAM(&clear as *const _ as isize)),
                );
                // R5 (BUG-UI-09): a right-click on empty space keeps
                // the empty selection instead of silently selecting
                // row 0; the menu then opens fully greyed.
                if hit.iItem >= 0 {
                    let select = LVITEMW {
                        stateMask: LVIS_SELECTED,
                        state: LVIS_SELECTED,
                        iItem: hit.iItem,
                        ..Default::default()
                    };
                    let _ = send_msg(
                        TABLE_HWND(),
                        LVM_SETITEMSTATE,
                        Some(WPARAM(hit.iItem as usize)),
                        Some(LPARAM(&select as *const _ as isize)),
                    );
                }
                table_context_menu(hwnd);
                return LRESULT(0);
            }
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
            // Find (Ctrl+F) and Find Next (F3), like the reference.
            if ctrl && wparam.0 == 0x46 {
                dlg_search(hwnd);
                return LRESULT(0);
            }
            if wparam.0 == windows::Win32::UI::Input::KeyboardAndMouse::VK_F3.0 as usize {
                dlg_search(hwnd);
                return LRESULT(0);
            }
            if s.hotkey_delete && wparam.0 == VK_DELETE.0 as usize {
                on_command(hwnd, ID_DELETE);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SHOWWINDOW => {
            // R1: row updates are skipped while hidden in the tray;
            // catch up once when the window is shown again.
            if wparam.0 != 0 {
                refresh_table();
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SYSCOMMAND => {
            if (wparam.0 & 0xFFF0) == SC_CLOSE as usize {
                startup_log("main window: WM_SYSCOMMAND SC_CLOSE");
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_QUERYENDSESSION => {
            tag_close_reason(4);
            LRESULT(1)
        }
        WM_CLOSE => {
            startup_log(&format!(
                "main window: WM_CLOSE close_to_tray={}",
                settings().close_to_tray
            ));
            if settings().close_to_tray && TRAY_ADDED.load(Ordering::Relaxed) {
                startup_log("main window: WM_CLOSE -> hide to tray (not exit)");
                let _ = ShowWindow(hwnd, SW_HIDE);
                tray_balloon(
                    "JDM is still running",
                    "JDM was hidden to the tray. Right-click the tray icon and choose Exit to quit.",
                    false,
                );
                LRESULT(0)
            } else {
                destroy_main(1);
                LRESULT(0)
            }
        }
        WM_DESTROY => {
            startup_log(&format!(
                "main window: WM_DESTROY reason={}",
                close_reason()
            ));
            tray_remove();
            let _ = KillTimer(hwnd, TIMER_ID);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
