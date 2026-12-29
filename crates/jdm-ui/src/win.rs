//! Native Win32 main window for JDM (own clean-room code).
//! Menu + toolbar buttons + category list (left) + download ListView
//! table (right) + status bar + tray icon/menu. Add URL dialog starts
//! a real engine download on a worker thread; a 500 ms timer refreshes
//! progress, checks the scheduler window, and posts tray balloons.
//! Phase 2 dialogs live in `dialogs.rs`; settings logic in
//! `crate::settings`. Main table/list are native controls (GDI/comctl,
//! recoloured for dark mode); Direct2D draws the Progress bar.

mod dialogs;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};

use jdm_core::{format_eta, format_size, format_speed, DownloadItem, DownloadStatus};
use jdm_store::Store;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, GetStockObject, InvalidateRect, SetBkColor, SetTextColor,
    UpdateWindow, COLOR_BTNFACE, DEFAULT_GUI_FONT, HBRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, SetWindowTheme, ICC_LISTVIEW_CLASSES, ICC_TAB_CLASSES,
    INITCOMMONCONTROLSEX, LVCFMT_LEFT, LVCOLUMNW, LVITEMW, LVM_DELETEALLITEMS, LVM_GETNEXTITEM,
    LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETBKCOLOR, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETITEMTEXTW, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVNI_SELECTED, LVS_EX_FULLROWSELECT,
    LVS_EX_GRIDLINES, LVS_REPORT, LVS_SHOWSELALWAYS, NMHDR, NM_DBLCLK, SB_SETBKCOLOR, SB_SETTEXTW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_CONTROL, VK_DELETE};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::settings::{Palette, SchedulerSettings, UiSettings};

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
    ("File Name", 260),
    ("Q", 30),
    ("Size", 90),
    ("Status", 110),
    ("Time Left", 80),
    ("Transfer Rate", 110),
    ("Last Try", 90),
    ("Description", 160),
];
const CATEGORIES: [&str; 9] = [
    "All Downloads",
    "General",
    "Compressed",
    "Documents",
    "Music",
    "Programs",
    "Video",
    "Unfinished",
    "Finished",
];

#[derive(Clone, Default)]
pub(crate) struct LiveProgress {
    pub(crate) downloaded: u64,
    pub(crate) total: Option<u64>,
    pub(crate) speed: f64,
    pub(crate) status: String,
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
}
impl AppState {
    fn refresh_items(&self) {
        if let Ok(store) = self.store.lock() {
            if let Ok(list) = store.list_downloads() {
                if let Ok(mut items) = self.items.lock() {
                    *items = list;
                }
            }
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
    Palette::for_dark(settings().dark_mode)
}

pub(crate) fn save_ui_settings(new: UiSettings) {
    let app = state();
    if let Ok(store) = app.store.lock() {
        for (key, value) in new.to_pairs() {
            let _ = store.set_setting(key, &value);
        }
    }
    if let Ok(mut slot) = app.settings.lock() {
        *slot = new;
    };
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

pub fn run() -> Result<(), String> {
    unsafe {
        let store = Store::open(&data_dir().join("jdm.db")).map_err(|e| e.to_string())?;
        let ui_settings = UiSettings::from_lookup(|k| store.get_setting(k).ok().flatten());
        let scheduler = SchedulerSettings::from_lookup(|k| store.get_setting(k).ok().flatten());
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
        });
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
    let dark = settings().dark_mode;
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
    let bg = Palette::colorref(pal.surface) as isize;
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
    send_msg(
        STATUS_HWND(),
        SB_SETBKCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.bg) as isize)),
    );
    // Dark check mark in the View menu.
    let menu = GetMenu(main);
    if !menu.is_invalid() {
        let _ = CheckMenuItem(
            menu,
            ID_DARK_MODE as u32,
            MF_BYCOMMAND.0 | if dark { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );
    }
    let _ = InvalidateRect(main, None, true);
    refresh_table();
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
    let _ = AppendMenuW(tasks, MF_STRING, ID_PROGRESS, w!("Download progress"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_RESUME, w!("Resume"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_STOP, w!("Stop"));
    let _ = AppendMenuW(tasks, MF_STRING, ID_STOP_ALL, w!("Stop All"));
    let _ = AppendMenuW(tasks, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(tasks, MF_STRING, ID_DELETE, w!("Delete\tDel"));
    let _ = AppendMenuW(tasks, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(tasks, MF_STRING, ID_EXIT, w!("Exit"));
    let _ = AppendMenuW(menu, MF_POPUP, tasks.0 as usize, w!("Tasks"));

    let downloads = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(downloads, MF_STRING, ID_SCHEDULER, w!("Scheduler"));
    let _ = AppendMenuW(downloads, MF_STRING, ID_GRABBER, w!("Site Grabber"));
    let _ = AppendMenuW(downloads, MF_STRING, ID_OPTIONS, w!("Options"));
    let _ = AppendMenuW(menu, MF_POPUP, downloads.0 as usize, w!("Downloads"));

    let view = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(view, MF_STRING, ID_DARK_MODE, w!("Dark Mode"));
    let _ = AppendMenuW(menu, MF_POPUP, view.0 as usize, w!("View"));

    let help = CreatePopupMenu().unwrap_or_default();
    let _ = AppendMenuW(help, MF_STRING, ID_REGISTRATION, w!("Registration"));
    let _ = AppendMenuW(help, MF_STRING, ID_ABOUT, w!("About JDM"));
    let _ = AppendMenuW(menu, MF_POPUP, help.0 as usize, w!("Help"));
    menu
}

const TOOLBAR: [(&str, usize); 8] = [
    ("Add URL", ID_ADD),
    ("Resume", ID_RESUME),
    ("Stop", ID_STOP),
    ("Stop All", ID_STOP_ALL),
    ("Delete", ID_DELETE),
    ("Scheduler", ID_SCHEDULER),
    ("Grabber", ID_GRABBER),
    ("Options", ID_OPTIONS),
];

unsafe fn on_create(hwnd: HWND) {
    let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let _ = SetMenu(hwnd, build_menu());

    for (label, id) in TOOLBAR {
        let btn = create_child(
            w!("BUTTON"),
            label,
            WINDOW_STYLE(BS_PUSHBUTTON as u32),
            id,
            hwnd,
            hinstance,
        );
        set_font(btn);
    }
    set_hwnd(
        &CATEGORY_HWND_RAW,
        create_child(
            w!("LISTBOX"),
            "",
            WINDOW_STYLE(LBS_NOTIFY as u32) | WS_VSCROLL | WS_BORDER,
            ID_CATEGORIES,
            hwnd,
            hinstance,
        ),
    );
    set_font(CATEGORY_HWND());
    for cat in CATEGORIES {
        let t = wide(cat);
        send_msg(
            CATEGORY_HWND(),
            LB_ADDSTRING,
            None,
            Some(LPARAM(t.as_ptr() as isize)),
        );
    }
    send_msg(CATEGORY_HWND(), LB_SETCURSEL, Some(WPARAM(0)), None);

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
    send_msg(
        TABLE_HWND(),
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        None,
        Some(LPARAM((LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES) as isize)),
    );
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
            "Ready",
            WINDOW_STYLE(0),
            ID_STATUS,
            hwnd,
            hinstance,
        ),
    );
    set_font(STATUS_HWND());
    SetTimer(hwnd, TIMER_ID, 500, None);
    layout(hwnd);
    refresh_table();
}

unsafe fn layout(hwnd: HWND) {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let (w, h) = (rect.right, rect.bottom);
    let toolbar_h = 36;
    let status_h = 24;
    let tree_w = 190;
    // Toolbar buttons across the top.
    let btn_w = 92;
    for (i, (_, id)) in TOOLBAR.iter().enumerate() {
        if let Ok(btn) = GetDlgItem(hwnd, *id as i32) {
            let _ = MoveWindow(btn, 6 + i as i32 * (btn_w + 4), 5, btn_w, 26, true);
        }
    }
    let body_y = toolbar_h;
    let body_h = (h - toolbar_h - status_h).max(50);
    let _ = MoveWindow(CATEGORY_HWND(), 0, body_y, tree_w, body_h, true);
    let _ = MoveWindow(
        TABLE_HWND(),
        tree_w,
        body_y,
        (w - tree_w).max(100),
        body_h,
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
    let items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
    items
        .into_iter()
        .filter(|it| match filter.as_str() {
            "All Downloads" => true,
            "Unfinished" => it.status != DownloadStatus::Complete,
            "Finished" => it.status == DownloadStatus::Complete,
            other => it.category == other,
        })
        .collect()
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
        let total = lp.and_then(|l| l.total).or(item.size);
        let speed = lp.map(|l| l.speed).unwrap_or(0.0);
        total_speed += speed;
        let status = lp
            .map(|l| l.status.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| item.status.as_str().to_string());
        let percent = match total {
            Some(t) if t > 0 => format!("{status} ({:.1}%)", downloaded as f64 / t as f64 * 100.0),
            _ => status,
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
            mask: windows::Win32::UI::Controls::LVIF_TEXT,
            iItem: row as i32,
            iSubItem: 0,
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
    set_status(&format!(
        "{} download(s)  |  Total speed: {}  |  JDM v{}",
        items.len(),
        format_speed(total_speed),
        jdm_core::VERSION
    ));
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
                    },
                );
            }
        };
        set_live(item.downloaded, item.size, 0.0, "Probing");
        match jdm_engine::probe(&item.url) {
            Ok(p) => {
                if let Ok(store) = app.store.lock() {
                    let _ = store.update_probe(item.id, p.content_length, p.resumable);
                }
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
        let opts = jdm_engine::DownloadOptions {
            connections: item.connections,
            cancel,
        };
        let app2 = Arc::clone(&app);
        let result = jdm_engine::download(&item.url, &dest, &opts, |downloaded, total, speed| {
            if let Ok(mut live) = app2.live.lock() {
                live.insert(
                    id,
                    LiveProgress {
                        downloaded,
                        total,
                        speed,
                        status: "Downloading".into(),
                    },
                );
            }
        });
        match result {
            Ok(out) => {
                set_live(out.downloaded, out.total, 0.0, "Complete");
                if let Ok(store) = app.store.lock() {
                    let _ =
                        store.update_progress(item.id, out.downloaded, DownloadStatus::Complete);
                }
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
    // Balloons on status transitions into Complete / Error.
    if s.toast_on_complete || s.toast_on_error {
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
                    if lp.status == "Complete" && s.toast_on_complete && !before.is_empty() {
                        tray_balloon("Download complete", &name, false);
                    } else if lp.status.starts_with("Error")
                        && s.toast_on_error
                        && !before.is_empty()
                    {
                        tray_balloon("Download failed", &format!("{name}\n{}", lp.status), true);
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
            // Resume queued/paused/error downloads up to the limit.
            let items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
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
            WINDOW_STYLE(BS_PUSHBUTTON as u32),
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
                        let app = state();
                        let file_name = jdm_core::file_name_from_url(&url);
                        let folder = download_dir().to_string_lossy().into_owned();
                        let mut item = DownloadItem::new(url, file_name, folder);
                        // Options defaults apply to new downloads.
                        item.connections = settings().connections;
                        if let Ok(store) = app.store.lock() {
                            if let Ok(new_id) = store.insert_download(&item) {
                                item.id = new_id;
                            }
                        }
                        app.refresh_items();
                        if item.id.0 > 0 {
                            start_download(item);
                        }
                        refresh_table();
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

unsafe fn on_command(hwnd: HWND, id: usize) {
    let app = state();
    match id {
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
        ID_STOP_ALL => {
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
            let items = app.items.lock().map(|i| i.clone()).unwrap_or_default();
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
                if settings().confirm_delete {
                    let answer = MessageBoxW(
                        hwnd,
                        w!("Delete the selected download from the list?"),
                        w!("Confirm Delete"),
                        MB_YESNO | MB_ICONQUESTION,
                    );
                    if answer != IDYES {
                        return;
                    }
                }
                stop_download(did);
                if let Ok(store) = app.store.lock() {
                    let _ = store.delete_download(jdm_core::DownloadId(did));
                }
                app.refresh_items();
                refresh_table();
            }
        }
        ID_SCHEDULER => dialogs::show_scheduler(),
        ID_GRABBER => message(
            hwnd,
            "Site Grabber",
            "Site Grabber is planned for a later phase. Not in this build yet.",
        ),
        ID_OPTIONS => dialogs::show_options(),
        ID_REGISTRATION => dialogs::show_registration(),
        ID_ABOUT => dialogs::show_about(),
        ID_DARK_MODE => {
            let mut s = settings();
            s.dark_mode = !s.dark_mode;
            save_ui_settings(s);
            apply_theme();
        }
        ID_CATEGORIES => {
            let sel = send_msg(CATEGORY_HWND(), LB_GETCURSEL, None, None).0;
            if sel >= 0 {
                if let Some(cat) = CATEGORIES.get(sel as usize) {
                    if let Ok(mut filter) = app.category_filter.lock() {
                        *filter = cat.to_string();
                    }
                    refresh_table();
                }
            }
        }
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
        WM_TIMER => {
            on_timer();
            LRESULT(0)
        }
        WM_COMMAND => {
            on_command(hwnd, wparam.0 & 0xffff);
            LRESULT(0)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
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
            // Ctrl+N = Add, Delete = Delete selected
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            if ctrl && wparam.0 == 'N' as usize {
                add_url_dialog(hwnd);
                return LRESULT(0);
            }
            if wparam.0 == VK_DELETE.0 as usize {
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
