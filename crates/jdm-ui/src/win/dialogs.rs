//! Phase 2 dialogs: Options (tabbed), Scheduler, Registration, About,
//! and the per-download Progress dialog. All native Win32 controls;
//! the progress bar is custom-drawn with Direct2D (GDI fallback).
//! Settings logic lives in `crate::settings` (pure, unit-tested);
//! this module only binds controls to it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::Mutex;

use jdm_core::{format_eta, format_size, format_speed};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect,
    GetStockObject, InvalidateRect, LineTo, MoveToEx, Rectangle, SelectObject, SetBkMode,
    SetTextColor, DT_LEFT, DT_SINGLELINE, DT_VCENTER, NULL_BRUSH, PAINTSTRUCT, PS_SOLID,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{SetWindowTheme, BST_CHECKED, DRAWITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{
    add_download_url, apply_dark_titlebar, apply_theme, create_child, create_window_ex, ctl_color,
    download_snapshot, message, palette, register_dialog_class, register_native_host,
    resume_download, save_scheduler, save_ui_settings, scheduler_settings, send_msg, set_font,
    settings, state, stop_download, wide, MAIN_HWND,
};
use crate::catalog::GenericDialogSpec;
use crate::grabber::{extract_links, filter_links, looks_like_page, GrabberConfig};
use crate::props::{CategoryProperties, QueueCompleteAction, QueueProperties, CATEGORY_NAMES};
use crate::settings::{
    format_time_hhmm, parse_time_hhmm, Palette, RegistrationForm, SchedulerSettings, UiSettings,
};

// Control IDs (main window uses 101-303).
const ID_OPT_OK: usize = 1001;
const ID_OPT_OPEN_SCHEDULER: usize = 1004;
const ID_OPT_RESET: usize = 1005;
// Options fields start at 1100 (see build_options_pages).
const ID_SCHED_SAVE: usize = 2001;
const ID_SCHED_CANCEL: usize = 2002;
const ID_SCHED_ENABLED: usize = 2010;
const ID_SCHED_START: usize = 2011;
const ID_SCHED_STOP: usize = 2012;
const ID_SCHED_NO_STOP: usize = 2013;
const ID_SCHED_PARALLEL: usize = 2014;
const ID_SCHED_SHUTDOWN: usize = 2015;
const ID_SCHED_DAY0: usize = 2020; // +0..6 Sunday..Saturday
const ID_REG_REGISTER: usize = 3001;
const ID_REG_CLOSE: usize = 3002;
const ID_REG_FIRST: usize = 3010;
const ID_REG_LAST: usize = 3011;
const ID_REG_EMAIL: usize = 3012;
const ID_REG_SERIAL: usize = 3013;
const ID_REG_STATUS: usize = 3014;
const ID_ABOUT_OK: usize = 4001;
const ID_ABOUT_REG: usize = 4002;
const ID_PROG_BAR: usize = 5001;
const ID_PROG_PAUSE: usize = 5002;
const ID_PROG_CANCEL: usize = 5003;
const ID_PROG_FOLDER: usize = 5004;
const ID_PROG_HIDE: usize = 5005;
const ID_PROG_NAME: usize = 5010;
const ID_PROG_LINE1: usize = 5011;
const ID_PROG_LINE2: usize = 5012;
const ID_PROG_LINE3: usize = 5013;
const ID_PROG_GRID: usize = 5014;
const PROG_TIMER: usize = 7;

static OPTIONS_HWND: AtomicUsize = AtomicUsize::new(0);
static SCHEDULER_HWND: AtomicUsize = AtomicUsize::new(0);
static REGISTRATION_HWND: AtomicUsize = AtomicUsize::new(0);
static ABOUT_HWND: AtomicUsize = AtomicUsize::new(0);
static PROGRESS_HWND: AtomicUsize = AtomicUsize::new(0);
static PROGRESS_ID: AtomicI64 = AtomicI64::new(-1);
/// Options controls live on tab pages, so GetDlgItem on the dialog
/// cannot reach them; this registry maps control ID -> HWND.
static OPT_CONTROLS: Mutex<Option<HashMap<usize, isize>>> = Mutex::new(None);
static OPT_PAGES: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

#[allow(clippy::too_many_arguments)]
unsafe fn ctrl(
    parent: HWND,
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> HWND {
    let hwnd = create_child(class, text, style, id, parent, hinstance());
    let _ = MoveWindow(hwnd, x, y, w, h, true);
    set_font(hwnd);
    hwnd
}

unsafe fn label(parent: HWND, text: &str, x: i32, y: i32, w: i32) -> HWND {
    label_h(parent, text, x, y, w, 20)
}
unsafe fn label_h(parent: HWND, text: &str, x: i32, y: i32, w: i32, h: i32) -> HWND {
    ctrl(parent, w!("STATIC"), text, WINDOW_STYLE(0), 0, x, y, w, h)
}
unsafe fn check(parent: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    ctrl(
        parent,
        w!("BUTTON"),
        text,
        WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP,
        id,
        x,
        y,
        w,
        22,
    )
}
unsafe fn edit(parent: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    ctrl(
        parent,
        w!("EDIT"),
        text,
        WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        id,
        x,
        y,
        w,
        24,
    )
}
unsafe fn button(parent: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    ctrl(
        parent,
        w!("BUTTON"),
        text,
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        id,
        x,
        y,
        w,
        30,
    )
}
unsafe fn combo(
    parent: HWND,
    items: &[&str],
    sel: usize,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
) -> HWND {
    let hwnd = ctrl(
        parent,
        w!("COMBOBOX"),
        "",
        WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_TABSTOP | WS_VSCROLL,
        id,
        x,
        y,
        w,
        160,
    );
    for item in items {
        let t = wide(item);
        send_msg(hwnd, CB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
    }
    send_msg(hwnd, CB_SETCURSEL, Some(WPARAM(sel)), None);
    hwnd
}

unsafe fn get_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 1024];
    let len = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
        .trim()
        .to_string()
}
unsafe fn set_text(hwnd: HWND, text: &str) {
    let t = wide(text);
    let _ = SetWindowTextW(hwnd, PCWSTR(t.as_ptr()));
}
unsafe fn get_check(hwnd: HWND) -> bool {
    send_msg(hwnd, BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize
}
unsafe fn set_check(hwnd: HWND, on: bool) {
    send_msg(
        hwnd,
        BM_SETCHECK,
        Some(WPARAM(if on { BST_CHECKED.0 as usize } else { 0 })),
        None,
    );
}
unsafe fn dlg_item(parent: HWND, id: usize) -> HWND {
    GetDlgItem(parent, id as i32).unwrap_or_default()
}

/// Show an existing single-instance dialog, or create it.
unsafe fn show_single(
    slot: &AtomicUsize,
    class: PCWSTR,
    title: PCWSTR,
    w: i32,
    h: i32,
    build: unsafe fn(HWND),
) {
    let existing = HWND(slot.load(Ordering::Relaxed) as *mut _);
    if !existing.is_invalid() && IsWindow(existing).as_bool() {
        let _ = ShowWindow(existing, SW_SHOW);
        let _ = SetForegroundWindow(existing);
        return;
    }
    if let Ok(hwnd) = create_window_ex(
        WINDOW_EX_STYLE(0),
        class,
        title,
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        w,
        h,
        Some(MAIN_HWND()),
        None,
        Some(hinstance()),
        None,
    ) {
        slot.store(hwnd.0 as usize, Ordering::Relaxed);
        build(hwnd);
        let _ = InvalidateRect(hwnd, None, true);
    }
}

/// Common dialog message tail: dark-mode colours + close destroys.
unsafe fn dialog_tail(
    slot: &AtomicUsize,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
            Some(ctl_color(msg, wparam, lparam))
        }
        WM_CLOSE => {
            slot.store(0, Ordering::Relaxed);
            let _ = DestroyWindow(hwnd);
            Some(LRESULT(0))
        }
        WM_DESTROY => {
            slot.store(0, Ordering::Relaxed);
            Some(LRESULT(0))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------
// Configuration dialog (owner reference 2026-12-29: two-row tabs,
// General = Browser/System Integration). Own wording/assets; layout
// measured from ~/workspace/user/media_library/image/image-9bbc6f2f.png
// (467x562 screenshot): 4 tabs over 5, heading right, Restart row,
// startup/clipboard checks, capture-browser checklist with scroll,
// Add browser, Keys/Edit/Edit rows, OK + Help only.
// ---------------------------------------------------------------------

const OPT_TABS: [&str; 9] = [
    "Proxy / Socks",
    "Sites Logins",
    "Dial Up / VPN",
    "Sounds",
    "General",
    "File types",
    "Save to",
    "Downloads",
    "Connection",
];
const OPT_TAB_GENERAL: usize = 4;
const ID_OPT_TAB0: usize = 1300; // +0..8, two-row push-like tab strip
const ID_OPT_RESTART: usize = 1006;
const ID_OPT_ADD_BROWSER: usize = 1007;
const ID_OPT_KEYS: usize = 1008;
const ID_OPT_MENU_EDIT: usize = 1009;
const ID_OPT_PANEL_EDIT: usize = 1010;
const ID_OPT_HELP: usize = 1011;
const ID_OPT_CLEAR_LOGINS: usize = 1012;
// Field IDs, grouped by page.
const F_START_WIN: usize = 1100;
const F_MIN_TRAY: usize = 1101;
const F_CLOSE_TRAY: usize = 1102;
const F_CONFIRM_DEL: usize = 1103;
const F_SOUNDS: usize = 1104;
const F_CLIPBOARD: usize = 1105;
const F_LANGUAGE: usize = 1106;
const F_CONNECTIONS: usize = 1110;
const F_SPEED_LIMIT: usize = 1111;
const F_RETRY: usize = 1112;
const F_TIMEOUT: usize = 1113;
const F_FOLDER: usize = 1114;
const F_FILE_TYPES: usize = 1115;
const F_EXCLUDED: usize = 1116;
const F_USER_AGENT: usize = 1120;
const F_CONN_TYPE: usize = 1121;
const F_CAT_FOLDER0: usize = 1140; // +0..5
const F_SCHED_ENABLED: usize = 1150;
const F_PROXY_MODE: usize = 1160;
const F_PROXY_HOST: usize = 1161;
const F_PROXY_PORT: usize = 1162;
const F_TOAST_COMPLETE: usize = 1170;
const F_TOAST_ERROR: usize = 1171;
const F_DARK: usize = 1180;
const F_UPDATES: usize = 1190;
const F_VIDEO_CAPTURE: usize = 1200;
const F_VIDEO_MIN: usize = 1201;
const F_VIDEO_FORMATS: usize = 1202;
const F_SOUND_COMPLETE: usize = 1210;
const F_SOUND_ERROR: usize = 1211;
const F_TIMED_ENABLED: usize = 1220;
const F_TIMED_START: usize = 1221;
const F_TIMED_STOP: usize = 1222;
const F_TIMED_KBPS: usize = 1223;
const F_TIPS: usize = 1230;
const F_BROWSER_LIST: usize = 1240;
const F_ADV_STATUS: usize = 1241;
const F_SITE_LOGINS: usize = 1242;

const BROWSER_NAMES: [&str; 7] = [
    "Apple Safari",
    "Google Chrome",
    "Internet Explorer",
    "Microsoft Edge",
    "Microsoft Edge Legacy",
    "Mozilla Firefox",
    "Opera",
];
/// Checklist state (names + checked), rebuilt each time the dialog
/// opens; custom browsers from settings are appended checked.
static OPT_BROWSERS: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
/// Keys/Edit/Edit sub-dialog choices, applied on OK.
#[derive(Clone)]
struct OptPending {
    hotkey_add: String,
    hotkey_delete: bool,
    context_menu: bool,
    download_panel: bool,
}
static OPT_PENDING: Mutex<Option<OptPending>> = Mutex::new(None);

pub unsafe fn show_options() {
    register_dialog_class(w!("JDMOptionsDialog"), Some(options_proc));
    register_dialog_class(w!("JDMOptionsPage"), Some(page_proc));
    register_dialog_class(w!("JDMIntegrationIcon"), Some(integration_icon_proc));
    show_single(
        &OPTIONS_HWND,
        w!("JDMOptionsDialog"),
        w!("Jubayer Download Manager Configuration"),
        500,
        625,
        build_options,
    );
}

unsafe fn paint_bg(hwnd: HWND, hdc: windows::Win32::Graphics::Gdi::HDC) {
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(palette().bg)));
    FillRect(hdc, &rc, brush);
    let _ = DeleteObject(brush);
}

/// Own-drawn integration icon: globe + download arrow (no copied art).
unsafe extern "system" fn integration_icon_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        paint_bg(hwnd, hdc);
        let pal = palette();
        let pen = CreatePen(PS_SOLID, 2, COLORREF(Palette::colorref(pal.accent)));
        let brush = CreateSolidBrush(COLORREF(Palette::colorref(pal.edit_bg)));
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, brush);
        let _ = Ellipse(hdc, 2, 2, 34, 34);
        let _ = MoveToEx(hdc, 18, 2, None);
        let _ = LineTo(hdc, 18, 34);
        let _ = MoveToEx(hdc, 2, 18, None);
        let _ = LineTo(hdc, 34, 18);
        let _ = SelectObject(hdc, old_pen);
        let _ = SelectObject(hdc, old_brush);
        let _ = DeleteObject(pen);
        let _ = DeleteObject(brush);
        // Green download arrow over the globe's lower right.
        let arrow = CreatePen(PS_SOLID, 3, COLORREF(Palette::colorref(0x2FA85C)));
        let old = SelectObject(hdc, arrow);
        let _ = MoveToEx(hdc, 38, 14, None);
        let _ = LineTo(hdc, 38, 30);
        let _ = MoveToEx(hdc, 31, 24, None);
        let _ = LineTo(hdc, 38, 31);
        let _ = LineTo(hdc, 45, 24);
        let _ = SelectObject(hdc, old);
        let _ = DeleteObject(arrow);
        let _ = EndPaint(hwnd, &ps);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn page_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            paint_bg(hwnd, windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _));
            LRESULT(1)
        }
        WM_DRAWITEM => {
            draw_browser_item(&*(lparam.0 as *const DRAWITEMSTRUCT));
            LRESULT(1)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let notify = (wparam.0 >> 16) & 0xffff;
            if id == F_BROWSER_LIST && notify == LBN_SELCHANGE as usize {
                toggle_browser_item();
                return LRESULT(0);
            }
            if let Ok(parent) = GetParent(hwnd) {
                return SendMessageW(parent, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        _ if matches!(
            msg,
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX
        ) =>
        {
            ctl_color(msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn toggle_browser_item() {
    let list = opt_ctrl(F_BROWSER_LIST);
    let sel = send_msg(list, LB_GETCURSEL, None, None).0;
    if sel < 0 {
        return;
    }
    if let Ok(mut browsers) = OPT_BROWSERS.lock() {
        if let Some(item) = browsers.get_mut(sel as usize) {
            item.1 = !item.1;
        }
    }
    let _ = InvalidateRect(list, None, true);
}

unsafe fn draw_browser_item(item: &DRAWITEMSTRUCT) {
    if item.CtlID as usize != F_BROWSER_LIST || item.itemID == u32::MAX {
        return;
    }
    let pal = palette();
    let selected = item.itemState.0 & ODS_SELECTED.0 != 0;
    let bg = if selected { pal.surface } else { pal.edit_bg };
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(bg)));
    FillRect(item.hDC, &item.rcItem, brush);
    let _ = DeleteObject(brush);
    let (name, checked) = OPT_BROWSERS
        .lock()
        .ok()
        .and_then(|b| b.get(item.itemID as usize).cloned())
        .unwrap_or_default();
    // Checkbox square + tick.
    let box_rc = RECT {
        left: item.rcItem.left + 6,
        top: item.rcItem.top + 3,
        right: item.rcItem.left + 19,
        bottom: item.rcItem.top + 16,
    };
    let pen = CreatePen(PS_SOLID, 1, COLORREF(Palette::colorref(pal.muted)));
    let old_pen = SelectObject(item.hDC, pen);
    let hollow = GetStockObject(NULL_BRUSH);
    let old_brush = SelectObject(item.hDC, hollow);
    let _ = Rectangle(
        item.hDC,
        box_rc.left,
        box_rc.top,
        box_rc.right,
        box_rc.bottom,
    );
    if checked {
        let tick = CreatePen(PS_SOLID, 2, COLORREF(Palette::colorref(pal.accent)));
        let prev = SelectObject(item.hDC, tick);
        let _ = MoveToEx(item.hDC, box_rc.left + 2, box_rc.top + 7, None);
        let _ = LineTo(item.hDC, box_rc.left + 5, box_rc.top + 10);
        let _ = LineTo(item.hDC, box_rc.left + 11, box_rc.top + 2);
        let _ = SelectObject(item.hDC, prev);
        let _ = DeleteObject(tick);
    }
    let _ = SelectObject(item.hDC, old_pen);
    let _ = SelectObject(item.hDC, old_brush);
    let _ = DeleteObject(pen);
    SetBkMode(item.hDC, TRANSPARENT);
    SetTextColor(item.hDC, COLORREF(Palette::colorref(pal.text)));
    let mut text = wide(&name);
    let mut rc = RECT {
        left: item.rcItem.left + 26,
        top: item.rcItem.top + 2,
        right: item.rcItem.right - 4,
        bottom: item.rcItem.bottom,
    };
    let _ = DrawTextW(
        item.hDC,
        &mut text,
        &mut rc,
        DT_LEFT | DT_SINGLELINE | DT_VCENTER,
    );
}

unsafe fn opt_register(id: usize, hwnd: HWND) {
    if let Ok(mut map) = OPT_CONTROLS.lock() {
        map.get_or_insert_with(HashMap::new)
            .insert(id, hwnd.0 as isize);
    }
}
unsafe fn opt_ctrl(id: usize) -> HWND {
    OPT_CONTROLS
        .lock()
        .ok()
        .and_then(|m| m.as_ref().and_then(|m| m.get(&id).copied()))
        .map(|raw| HWND(raw as *mut _))
        .unwrap_or_default()
}

unsafe fn build_options(hwnd: HWND) {
    apply_dark_titlebar(hwnd);
    let s = settings();
    if let Ok(mut pending) = OPT_PENDING.lock() {
        *pending = Some(OptPending {
            hotkey_add: s.hotkey_add.clone(),
            hotkey_delete: s.hotkey_delete,
            context_menu: s.browser_context_menu,
            download_panel: s.browser_download_panel,
        });
    }
    // Two-row tab strip, measured from the reference: 4 over 5.
    for (i, name) in OPT_TABS.iter().enumerate() {
        let (x, y, w) = if i < 4 {
            (8 + i as i32 * 117, 8, 117)
        } else {
            (8 + (i - 4) as i32 * 93, 30, 93)
        };
        let tab = ctrl(
            hwnd,
            w!("BUTTON"),
            name,
            WINDOW_STYLE((BS_AUTOCHECKBOX | BS_PUSHLIKE) as u32) | WS_TABSTOP,
            ID_OPT_TAB0 + i,
            x,
            y,
            w,
            22,
        );
        set_check(tab, i == OPT_TAB_GENERAL);
    }
    // Content frame under the tabs.
    ctrl(
        hwnd,
        w!("BUTTON"),
        "",
        WINDOW_STYLE(BS_GROUPBOX as u32),
        0,
        8,
        52,
        468,
        488,
    );
    if let Ok(mut map) = OPT_CONTROLS.lock() {
        *map = Some(HashMap::new());
    }
    let mut pages = Vec::new();
    for i in 0..OPT_TABS.len() {
        if let Ok(page) = create_window_ex(
            WINDOW_EX_STYLE(0),
            w!("JDMOptionsPage"),
            PCWSTR::null(),
            WS_CHILD
                | if i == OPT_TAB_GENERAL {
                    WS_VISIBLE
                } else {
                    WINDOW_STYLE(0)
                },
            16,
            60,
            452,
            472,
            Some(hwnd),
            None,
            Some(hinstance()),
            None,
        ) {
            pages.push(page.0 as isize);
            build_options_page(page, i, &s);
        }
    }
    if let Ok(mut slot) = OPT_PAGES.lock() {
        *slot = pages;
    }
    // OK (default, accent in the reference) + Help, bottom right.
    ctrl(
        hwnd,
        w!("BUTTON"),
        "OK",
        WINDOW_STYLE(BS_DEFPUSHBUTTON as u32) | WS_TABSTOP,
        ID_OPT_OK,
        308,
        552,
        80,
        28,
    );
    ctrl(
        hwnd,
        w!("BUTTON"),
        "Help",
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        ID_OPT_HELP,
        396,
        552,
        80,
        28,
    );
}

unsafe fn select_options_tab(sel: usize) {
    if let Ok(pages) = OPT_PAGES.lock() {
        for (i, raw) in pages.iter().enumerate() {
            let page = HWND(*raw as *mut _);
            let _ = ShowWindow(page, if i == sel { SW_SHOW } else { SW_HIDE });
        }
    }
    // Keep exactly one tab pressed. Tabs are dialog children, so
    // GetDlgItem on the dialog reaches them.
    let dialog = HWND(OPTIONS_HWND.load(Ordering::Relaxed) as *mut _);
    for i in 0..OPT_TABS.len() {
        set_check(dlg_item(dialog, ID_OPT_TAB0 + i), i == sel);
    }
}

unsafe fn build_general_page(page: HWND, s: &UiSettings) {
    // Heading right-aligned, as in the reference.
    ctrl(
        page,
        w!("STATIC"),
        "Browser/System Integration",
        WINDOW_STYLE(2), // SS_RIGHT
        0,
        172,
        2,
        272,
        20,
    );
    ctrl(
        page,
        w!("JDMIntegrationIcon"),
        "",
        WINDOW_STYLE(0),
        0,
        8,
        24,
        48,
        38,
    );
    let status = ctrl(
        page,
        w!("STATIC"),
        if s.advanced_browser_integration {
            "Advanced browser integration is enabled"
        } else {
            "Advanced browser integration is disabled"
        },
        WINDOW_STYLE(1), // SS_CENTER
        F_ADV_STATUS,
        64,
        64,
        284,
        20,
    );
    opt_register(F_ADV_STATUS, status);
    ctrl(
        page,
        w!("BUTTON"),
        "Restart",
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        ID_OPT_RESTART,
        356,
        58,
        88,
        28,
    );
    opt_register(
        F_START_WIN,
        check(
            page,
            "Launch Jubayer Download Manager on startup",
            F_START_WIN,
            8,
            96,
            436,
        ),
    );
    opt_register(
        F_CLIPBOARD,
        check(
            page,
            "Automatically start downloading of URLs placed to clipboard",
            F_CLIPBOARD,
            8,
            120,
            436,
        ),
    );
    set_check(opt_ctrl(F_START_WIN), s.start_with_windows);
    set_check(opt_ctrl(F_CLIPBOARD), s.capture_clipboard);
    // Capture checklist in a group box, with its own scrollbar.
    ctrl(
        page,
        w!("BUTTON"),
        "Capture downloads from the following browsers:",
        WINDOW_STYLE(BS_GROUPBOX as u32),
        0,
        8,
        150,
        436,
        190,
    );
    let mut browsers: Vec<(String, bool)> = vec![
        (BROWSER_NAMES[0].into(), s.capture_safari),
        (BROWSER_NAMES[1].into(), s.capture_chrome),
        (BROWSER_NAMES[2].into(), s.capture_ie),
        (BROWSER_NAMES[3].into(), s.capture_edge),
        (BROWSER_NAMES[4].into(), s.capture_edge_legacy),
        (BROWSER_NAMES[5].into(), s.capture_firefox),
        (BROWSER_NAMES[6].into(), s.capture_opera),
    ];
    for name in s.custom_browsers.split(';').map(str::trim) {
        if !name.is_empty() {
            browsers.push((name.to_string(), true));
        }
    }
    let list = ctrl(
        page,
        w!("LISTBOX"),
        "",
        WS_BORDER
            | WS_TABSTOP
            | WS_VSCROLL
            | WINDOW_STYLE((LBS_OWNERDRAWFIXED | LBS_NOTIFY) as u32),
        F_BROWSER_LIST,
        18,
        172,
        416,
        158,
    );
    opt_register(F_BROWSER_LIST, list);
    let _ = SetWindowTheme(
        list,
        if Palette::theme_is_dark(s.theme) {
            w!("DarkMode_Explorer")
        } else {
            w!("Explorer")
        },
        PCWSTR::null(),
    );
    send_msg(list, LB_SETITEMHEIGHT, Some(WPARAM(0)), Some(LPARAM(20)));
    for (name, _) in &browsers {
        let t = wide(name);
        send_msg(list, LB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
    }
    if let Ok(mut slot) = OPT_BROWSERS.lock() {
        *slot = browsers;
    }
    ctrl(
        page,
        w!("BUTTON"),
        "Add browser...",
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        ID_OPT_ADD_BROWSER,
        336,
        348,
        108,
        28,
    );
    label(
        page,
        "Customize keys to prevent or force downloading with JDM",
        8,
        388,
        340,
    );
    ctrl(
        page,
        w!("BUTTON"),
        "Keys...",
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        ID_OPT_KEYS,
        356,
        382,
        88,
        28,
    );
    label(
        page,
        "Customize JDM menu items in context menu of browsers",
        8,
        420,
        340,
    );
    ctrl(
        page,
        w!("BUTTON"),
        "Edit...",
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        ID_OPT_MENU_EDIT,
        356,
        414,
        88,
        28,
    );
    label(
        page,
        "Customize JDM Download panels in browsers",
        8,
        452,
        340,
    );
    ctrl(
        page,
        w!("BUTTON"),
        "Edit...",
        WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
        ID_OPT_PANEL_EDIT,
        356,
        446,
        88,
        28,
    );
}

unsafe fn build_options_page(page: HWND, index: usize, s: &UiSettings) {
    let x = 16;
    match index {
        4 => build_general_page(page, s),
        5 => {
            // File types
            label(page, "File types to capture (space separated):", x, 16, 420);
            opt_register(
                F_FILE_TYPES,
                edit(page, &s.file_types, F_FILE_TYPES, x, 40, 420),
            );
            label(page, "Never capture these types:", x, 80, 420);
            opt_register(
                F_EXCLUDED,
                edit(page, &s.excluded_types, F_EXCLUDED, x, 104, 420),
            );
            opt_register(
                F_VIDEO_CAPTURE,
                check(
                    page,
                    "Capture video downloads from browsers",
                    F_VIDEO_CAPTURE,
                    x,
                    148,
                    420,
                ),
            );
            set_check(opt_ctrl(F_VIDEO_CAPTURE), s.video_capture);
            label(page, "Minimum video size (MB):", x, 184, 260);
            opt_register(
                F_VIDEO_MIN,
                edit(
                    page,
                    &s.video_min_mb.to_string(),
                    F_VIDEO_MIN,
                    x + 270,
                    180,
                    80,
                ),
            );
            label(page, "Video formats (space separated):", x, 224, 420);
            opt_register(
                F_VIDEO_FORMATS,
                edit(page, &s.video_formats, F_VIDEO_FORMATS, x, 248, 420),
            );
        }
        6 => {
            // Save to
            label(
                page,
                "Default download folder (empty = Downloads\\JDM):",
                x,
                16,
                420,
            );
            opt_register(
                F_FOLDER,
                edit(page, &s.download_folder, F_FOLDER, x, 40, 420),
            );
            label(
                page,
                "Save folder per category (empty = default folder):",
                x,
                80,
                420,
            );
            let app = state();
            for (i, name) in CATEGORY_NAMES.iter().enumerate() {
                let y = 112 + i as i32 * 40;
                label(page, name, x, y + 3, 110);
                let saved = app
                    .store
                    .lock()
                    .ok()
                    .and_then(|store| {
                        store
                            .get_setting(&format!("cat.folder.{name}"))
                            .ok()
                            .flatten()
                    })
                    .unwrap_or_default();
                opt_register(
                    F_CAT_FOLDER0 + i,
                    edit(page, &saved, F_CAT_FOLDER0 + i, x + 120, y, 300),
                );
            }
        }
        7 => {
            // Downloads
            label(page, "Default connections per download (1-32):", x, 16, 300);
            opt_register(
                F_CONNECTIONS,
                edit(
                    page,
                    &s.connections.to_string(),
                    F_CONNECTIONS,
                    x + 310,
                    12,
                    70,
                ),
            );
            label(page, "Speed limit KB/s (0 = unlimited):", x, 52, 300);
            opt_register(
                F_SPEED_LIMIT,
                edit(
                    page,
                    &s.speed_limit_kbps.to_string(),
                    F_SPEED_LIMIT,
                    x + 310,
                    48,
                    90,
                ),
            );
            label(page, "Retry count on error:", x, 88, 300);
            opt_register(
                F_RETRY,
                edit(page, &s.retry_count.to_string(), F_RETRY, x + 310, 84, 70),
            );
            label(page, "Connection timeout (seconds):", x, 124, 300);
            opt_register(
                F_TIMEOUT,
                edit(
                    page,
                    &s.timeout_secs.to_string(),
                    F_TIMEOUT,
                    x + 310,
                    120,
                    70,
                ),
            );
            opt_register(
                F_CONFIRM_DEL,
                check(
                    page,
                    "Ask before deleting a download",
                    F_CONFIRM_DEL,
                    x,
                    164,
                    420,
                ),
            );
            opt_register(
                F_MIN_TRAY,
                check(page, "Minimize to tray icon", F_MIN_TRAY, x, 196, 420),
            );
            opt_register(
                F_CLOSE_TRAY,
                check(
                    page,
                    "Close button hides JDM to tray (Exit from tray menu quits)",
                    F_CLOSE_TRAY,
                    x,
                    228,
                    420,
                ),
            );
            set_check(opt_ctrl(F_CONFIRM_DEL), s.confirm_delete);
            set_check(opt_ctrl(F_MIN_TRAY), s.minimize_to_tray);
            set_check(opt_ctrl(F_CLOSE_TRAY), s.close_to_tray);
            let sched = scheduler_settings();
            opt_register(
                F_SCHED_ENABLED,
                check(
                    page,
                    "Enable scheduler (start/stop the queue automatically)",
                    F_SCHED_ENABLED,
                    x,
                    268,
                    420,
                ),
            );
            set_check(opt_ctrl(F_SCHED_ENABLED), sched.enabled);
            button(
                page,
                "Open Scheduler...",
                ID_OPT_OPEN_SCHEDULER,
                x,
                300,
                180,
            );
            button(
                page,
                "Reset all settings to defaults",
                ID_OPT_RESET,
                x,
                344,
                260,
            );
        }
        8 => {
            // Connection
            label(page, "User-Agent (empty = JDM default):", x, 16, 420);
            opt_register(
                F_USER_AGENT,
                edit(page, &s.user_agent, F_USER_AGENT, x, 40, 420),
            );
            label(page, "Language:", x, 88, 90);
            opt_register(
                F_LANGUAGE,
                combo(
                    page,
                    &["English", "বাংলা"],
                    if s.language == "বাংলা" {
                        1
                    } else {
                        0
                    },
                    F_LANGUAGE,
                    x + 96,
                    84,
                    180,
                ),
            );
            opt_register(F_DARK, check(page, "Dark mode", F_DARK, x, 128, 220));
            set_check(opt_ctrl(F_DARK), s.dark_mode);
            label(
                page,
                "Theme variants live under View > Theme; this toggle switches brightness.",
                x,
                156,
                420,
            );
            opt_register(
                F_TIPS,
                check(page, "Show Tip of the Day on startup", F_TIPS, x, 196, 420),
            );
            set_check(opt_ctrl(F_TIPS), s.show_tips);
            opt_register(
                F_UPDATES,
                check(
                    page,
                    "Check for updates automatically",
                    F_UPDATES,
                    x,
                    228,
                    420,
                ),
            );
            set_check(opt_ctrl(F_UPDATES), s.check_updates);
            label(
                page,
                &format!("Jubayer Download Manager v{}", jdm_core::VERSION),
                x,
                268,
                420,
            );
        }
        0 => {
            // Proxy / Socks
            label(page, "Proxy mode:", x, 16, 120);
            opt_register(
                F_PROXY_MODE,
                combo(
                    page,
                    &["No proxy", "Use system proxy", "Manual proxy"],
                    s.proxy_mode as usize,
                    F_PROXY_MODE,
                    x + 130,
                    12,
                    220,
                ),
            );
            label(page, "Proxy host:", x, 56, 120);
            opt_register(
                F_PROXY_HOST,
                edit(page, &s.proxy_host, F_PROXY_HOST, x + 130, 52, 290),
            );
            label(page, "Proxy port:", x, 92, 120);
            opt_register(
                F_PROXY_PORT,
                edit(
                    page,
                    &s.proxy_port.to_string(),
                    F_PROXY_PORT,
                    x + 130,
                    88,
                    90,
                ),
            );
            label(
                page,
                "(Manual or system proxy is used for downloads.)",
                x,
                132,
                420,
            );
        }
        1 => {
            // Sites Logins: session-only, usernames listed, never saved.
            label(
                page,
                "Site logins kept for this session only (host — username):",
                x,
                16,
                420,
            );
            let app = state();
            let mut logins: Vec<String> = app
                .session_auth
                .lock()
                .map(|map| {
                    map.iter()
                        .map(|(host, cred)| format!("{host} — {}", cred.username))
                        .collect()
                })
                .unwrap_or_default();
            logins.sort();
            let text = if logins.is_empty() {
                "No site logins in this session.\r\nWhen a site or proxy asks for a username and password, JDM keeps it for this session only and lists it here.".to_string()
            } else {
                logins.join("\r\n")
            };
            let list = ctrl(
                page,
                w!("EDIT"),
                &text,
                WS_BORDER
                    | WS_VSCROLL
                    | WINDOW_STYLE((ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32),
                F_SITE_LOGINS,
                x,
                44,
                420,
                200,
            );
            opt_register(F_SITE_LOGINS, list);
            button(
                page,
                "Clear session logins",
                ID_OPT_CLEAR_LOGINS,
                x,
                260,
                200,
            );
        }
        2 => {
            // Dial Up / VPN
            label(page, "Connection type:", x, 16, 160);
            opt_register(
                F_CONN_TYPE,
                combo(
                    page,
                    &["LAN / Broadband", "Metered connection", "Dial-up / VPN"],
                    s.connection_type as usize,
                    F_CONN_TYPE,
                    x + 170,
                    12,
                    220,
                ),
            );
            opt_register(
                F_TIMED_ENABLED,
                check(
                    page,
                    "Limit speed during set hours (timed limit)",
                    F_TIMED_ENABLED,
                    x,
                    60,
                    420,
                ),
            );
            set_check(opt_ctrl(F_TIMED_ENABLED), s.timed_limit_enabled);
            label(page, "Limit starts (HH:MM):", x, 96, 220);
            opt_register(
                F_TIMED_START,
                edit(
                    page,
                    &format_time_hhmm(s.timed_limit_start),
                    F_TIMED_START,
                    x + 230,
                    92,
                    80,
                ),
            );
            label(page, "Limit ends (HH:MM):", x, 132, 220);
            opt_register(
                F_TIMED_STOP,
                edit(
                    page,
                    &format_time_hhmm(s.timed_limit_stop),
                    F_TIMED_STOP,
                    x + 230,
                    128,
                    80,
                ),
            );
            label(page, "Timed speed limit KB/s:", x, 168, 220);
            opt_register(
                F_TIMED_KBPS,
                edit(
                    page,
                    &s.timed_limit_kbps.to_string(),
                    F_TIMED_KBPS,
                    x + 230,
                    164,
                    90,
                ),
            );
        }
        _ => {
            // Sounds
            opt_register(
                F_SOUNDS,
                check(page, "Play sounds on download events", F_SOUNDS, x, 16, 420),
            );
            opt_register(
                F_SOUND_COMPLETE,
                check(
                    page,
                    "Sound when a download completes",
                    F_SOUND_COMPLETE,
                    x,
                    48,
                    420,
                ),
            );
            opt_register(
                F_SOUND_ERROR,
                check(
                    page,
                    "Sound when a download fails",
                    F_SOUND_ERROR,
                    x,
                    80,
                    420,
                ),
            );
            opt_register(
                F_TOAST_COMPLETE,
                check(
                    page,
                    "Show tray notification when a download completes",
                    F_TOAST_COMPLETE,
                    x,
                    124,
                    420,
                ),
            );
            opt_register(
                F_TOAST_ERROR,
                check(
                    page,
                    "Show tray notification when a download fails",
                    F_TOAST_ERROR,
                    x,
                    156,
                    420,
                ),
            );
            set_check(opt_ctrl(F_SOUNDS), s.play_sounds);
            set_check(opt_ctrl(F_SOUND_COMPLETE), s.sound_on_complete);
            set_check(opt_ctrl(F_SOUND_ERROR), s.sound_on_error);
            set_check(opt_ctrl(F_TOAST_COMPLETE), s.toast_on_complete);
            set_check(opt_ctrl(F_TOAST_ERROR), s.toast_on_error);
        }
    }
}

unsafe fn read_options() -> UiSettings {
    let old = settings();
    let num = |id: usize, fallback: u32| get_text(opt_ctrl(id)).parse().unwrap_or(fallback);
    let browsers = OPT_BROWSERS.lock().map(|b| b.clone()).unwrap_or_default();
    let capture = |i: usize, fallback: bool| browsers.get(i).map(|item| item.1).unwrap_or(fallback);
    let custom_browsers = browsers
        .iter()
        .skip(BROWSER_NAMES.len())
        .filter(|item| item.1)
        .map(|item| item.0.clone())
        .collect::<Vec<_>>()
        .join(";");
    let pending = OPT_PENDING.lock().ok().and_then(|p| p.clone());
    UiSettings {
        start_with_windows: get_check(opt_ctrl(F_START_WIN)),
        minimize_to_tray: get_check(opt_ctrl(F_MIN_TRAY)),
        close_to_tray: get_check(opt_ctrl(F_CLOSE_TRAY)),
        confirm_delete: get_check(opt_ctrl(F_CONFIRM_DEL)),
        play_sounds: get_check(opt_ctrl(F_SOUNDS)),
        capture_clipboard: get_check(opt_ctrl(F_CLIPBOARD)),
        connections: num(F_CONNECTIONS, old.connections),
        speed_limit_kbps: num(F_SPEED_LIMIT, old.speed_limit_kbps),
        retry_count: num(F_RETRY, old.retry_count),
        timeout_secs: num(F_TIMEOUT, old.timeout_secs),
        download_folder: get_text(opt_ctrl(F_FOLDER)),
        file_types: get_text(opt_ctrl(F_FILE_TYPES)),
        excluded_types: get_text(opt_ctrl(F_EXCLUDED)),
        proxy_mode: send_msg(opt_ctrl(F_PROXY_MODE), CB_GETCURSEL, None, None)
            .0
            .max(0) as u32,
        proxy_host: get_text(opt_ctrl(F_PROXY_HOST)),
        proxy_port: num(F_PROXY_PORT, old.proxy_port),
        user_agent: get_text(opt_ctrl(F_USER_AGENT)),
        connection_type: send_msg(opt_ctrl(F_CONN_TYPE), CB_GETCURSEL, None, None)
            .0
            .max(0) as u32,
        capture_safari: capture(0, old.capture_safari),
        capture_chrome: capture(1, old.capture_chrome),
        capture_ie: capture(2, old.capture_ie),
        capture_edge: capture(3, old.capture_edge),
        capture_edge_legacy: capture(4, old.capture_edge_legacy),
        capture_firefox: capture(5, old.capture_firefox),
        capture_opera: capture(6, old.capture_opera),
        custom_browsers,
        advanced_browser_integration: old.advanced_browser_integration,
        browser_context_menu: pending
            .as_ref()
            .map(|p| p.context_menu)
            .unwrap_or(old.browser_context_menu),
        browser_download_panel: pending
            .as_ref()
            .map(|p| p.download_panel)
            .unwrap_or(old.browser_download_panel),
        toast_on_complete: get_check(opt_ctrl(F_TOAST_COMPLETE)),
        toast_on_error: get_check(opt_ctrl(F_TOAST_ERROR)),
        dark_mode: get_check(opt_ctrl(F_DARK)),
        // Keep the chosen variant; flipping the toggle jumps to the
        // classic variant of the other brightness.
        theme: match (
            get_check(opt_ctrl(F_DARK)),
            Palette::theme_is_dark(old.theme),
        ) {
            (true, false) => 0,
            (false, true) => 1,
            _ => old.theme,
        },
        language: if send_msg(opt_ctrl(F_LANGUAGE), CB_GETCURSEL, None, None).0 == 1 {
            "বাংলা".into()
        } else {
            "English".into()
        },
        check_updates: get_check(opt_ctrl(F_UPDATES)),
        show_tips: get_check(opt_ctrl(F_TIPS)),
        sound_on_complete: get_check(opt_ctrl(F_SOUND_COMPLETE)),
        sound_on_error: get_check(opt_ctrl(F_SOUND_ERROR)),
        hotkey_add: pending
            .as_ref()
            .map(|p| p.hotkey_add.clone())
            .unwrap_or_else(|| old.hotkey_add.clone()),
        hotkey_delete: pending
            .as_ref()
            .map(|p| p.hotkey_delete)
            .unwrap_or(old.hotkey_delete),
        video_capture: get_check(opt_ctrl(F_VIDEO_CAPTURE)),
        video_min_mb: num(F_VIDEO_MIN, old.video_min_mb),
        video_formats: get_text(opt_ctrl(F_VIDEO_FORMATS)),
        timed_limit_enabled: get_check(opt_ctrl(F_TIMED_ENABLED)),
        timed_limit_start: parse_time_hhmm(&get_text(opt_ctrl(F_TIMED_START)))
            .unwrap_or(old.timed_limit_start),
        timed_limit_stop: parse_time_hhmm(&get_text(opt_ctrl(F_TIMED_STOP)))
            .unwrap_or(old.timed_limit_stop),
        timed_limit_kbps: num(F_TIMED_KBPS, old.timed_limit_kbps),
    }
    .sanitized()
}

unsafe fn apply_options() {
    let new = read_options();
    if let Err(e) = save_ui_settings(new) {
        message(
            MAIN_HWND(),
            "Configuration",
            &format!("Settings saved, but the start-with-Windows entry could not be updated:\n{e}"),
        );
    }
    // Category folders + scheduler enable mirror.
    let app = state();
    if let Ok(store) = app.store.lock() {
        for (i, name) in CATEGORY_NAMES.iter().enumerate() {
            let _ = store.set_setting(
                &format!("cat.folder.{name}"),
                &get_text(opt_ctrl(F_CAT_FOLDER0 + i)),
            );
        }
    }
    let mut sched = scheduler_settings();
    sched.enabled = get_check(opt_ctrl(F_SCHED_ENABLED));
    save_scheduler(sched);
    apply_theme();
}

unsafe fn yes_no(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "y" | "true" | "1" => Some(true),
        "no" | "n" | "false" | "0" => Some(false),
        _ => None,
    }
}

unsafe fn opt_add_browser(hwnd: HWND) {
    let spec = GenericDialogSpec::new(
        "Add browser",
        "Type the browser name to add it to the capture list. It is saved when you press OK.",
        &["Add", "Cancel"],
    )
    .with_fields(vec![crate::catalog::GenericField::new("Browser:", "")]);
    let answer = show_generic(spec);
    if answer.button != Some(0) {
        return;
    }
    let name = answer.fields.first().cloned().unwrap_or_default();
    let name = name.trim().to_string();
    if name.is_empty() {
        message(hwnd, "Add browser", "Browser name cannot be empty.");
        return;
    }
    let list = opt_ctrl(F_BROWSER_LIST);
    let t = wide(&name);
    send_msg(list, LB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
    if let Ok(mut browsers) = OPT_BROWSERS.lock() {
        browsers.push((name, true));
    }
    let _ = InvalidateRect(list, None, true);
}

unsafe fn opt_keys(hwnd: HWND) {
    let pending = OPT_PENDING.lock().ok().and_then(|p| p.clone());
    let Some(mut pending) = pending else { return };
    let spec = GenericDialogSpec::new(
        "Customize keys",
        "Add-download hotkey is Ctrl + one letter (A-Z). Delete key removes the selected download (with confirmation) when enabled.",
        &["Save", "Cancel"],
    )
    .with_fields(vec![
        crate::catalog::GenericField::new("Ctrl + letter:", &pending.hotkey_add),
        crate::catalog::GenericField::new(
            "Delete key (yes/no):",
            if pending.hotkey_delete { "yes" } else { "no" },
        ),
    ]);
    let answer = show_generic(spec);
    if answer.button != Some(0) {
        return;
    }
    let letter = answer
        .fields
        .first()
        .map(|f| f.trim().to_ascii_uppercase())
        .unwrap_or_default();
    if letter.len() != 1
        || !letter
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
    {
        message(hwnd, "Customize keys", "Hotkey must be one letter A-Z.");
        return;
    }
    let Some(delete) = answer.fields.get(1).and_then(|f| yes_no(f)) else {
        message(
            hwnd,
            "Customize keys",
            "Delete key choice must be yes or no.",
        );
        return;
    };
    pending.hotkey_add = letter;
    pending.hotkey_delete = delete;
    if let Ok(mut slot) = OPT_PENDING.lock() {
        *slot = Some(pending);
    }
}

unsafe fn opt_edit_toggle(hwnd: HWND, panel: bool) {
    let pending = OPT_PENDING.lock().ok().and_then(|p| p.clone());
    let Some(mut pending) = pending else { return };
    let (title, body, current) = if panel {
        (
            "Download panels",
            "Show the JDM download panel in browsers when media is found?",
            pending.download_panel,
        )
    } else {
        (
            "Browser context menu",
            "Show JDM menu items in the browser context menu?",
            pending.context_menu,
        )
    };
    let spec = GenericDialogSpec::new(title, body, &["Save", "Cancel"]).with_fields(vec![
        crate::catalog::GenericField::new("Enabled (yes/no):", if current { "yes" } else { "no" }),
    ]);
    let answer = show_generic(spec);
    if answer.button != Some(0) {
        return;
    }
    let Some(value) = answer.fields.first().and_then(|f| yes_no(f)) else {
        message(hwnd, title, "Choice must be yes or no.");
        return;
    };
    if panel {
        pending.download_panel = value;
    } else {
        pending.context_menu = value;
    }
    if let Ok(mut slot) = OPT_PENDING.lock() {
        *slot = Some(pending);
    }
}

unsafe fn opt_help(hwnd: HWND) {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let candidates = [
        exe_dir.join("jdm.html"),
        exe_dir.join("help").join("jdm.html"),
        std::path::PathBuf::from("resources/help/jdm.html"),
    ];
    for path in &candidates {
        if path.exists() {
            let target = wide(&path.to_string_lossy());
            let verb = wide("open");
            let result = ShellExecuteW(
                hwnd,
                PCWSTR(verb.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if result.0 as isize > 32 {
                return;
            }
        }
    }
    message(
        hwnd,
        "Help",
        "JDM help file (jdm.html) was not found beside JDM.exe.",
    );
}

unsafe extern "system" fn options_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            paint_bg(hwnd, windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _));
            LRESULT(1)
        }
        WM_DRAWITEM => {
            draw_browser_item(&*(lparam.0 as *const DRAWITEMSTRUCT));
            LRESULT(1)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            match id {
                ID_OPT_OK => {
                    apply_options();
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                ID_OPT_HELP => opt_help(hwnd),
                ID_OPT_RESTART => match register_native_host() {
                    Ok(()) => {
                        set_text(
                            opt_ctrl(F_ADV_STATUS),
                            "Advanced browser integration is enabled",
                        );
                        message(
                            hwnd,
                            "Browser integration",
                            "Browser integration was restarted. Chrome, Edge and Firefox host registration is refreshed.",
                        );
                    }
                    Err(e) => message(
                        hwnd,
                        "Browser integration",
                        &format!("Restart failed:\n{e}"),
                    ),
                },
                ID_OPT_ADD_BROWSER => opt_add_browser(hwnd),
                ID_OPT_KEYS => opt_keys(hwnd),
                ID_OPT_MENU_EDIT => opt_edit_toggle(hwnd, false),
                ID_OPT_PANEL_EDIT => opt_edit_toggle(hwnd, true),
                ID_OPT_CLEAR_LOGINS => {
                    let app = state();
                    if let Ok(mut map) = app.session_auth.lock() {
                        map.clear();
                    }
                    set_text(opt_ctrl(F_SITE_LOGINS), "No site logins in this session.");
                }
                ID_OPT_OPEN_SCHEDULER => show_scheduler(),
                ID_OPT_RESET => {
                    let _ = save_ui_settings(UiSettings::default());
                    save_scheduler(SchedulerSettings::default());
                    apply_theme();
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    message(
                        MAIN_HWND(),
                        "Configuration",
                        "Settings were reset to defaults.",
                    );
                }
                _ if (ID_OPT_TAB0..ID_OPT_TAB0 + OPT_TABS.len()).contains(&id) => {
                    select_options_tab(id - ID_OPT_TAB0);
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        _ => dialog_tail(&OPTIONS_HWND, hwnd, msg, wparam, lparam)
            .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam)),
    }
}

// ---------------------------------------------------------------------
// Scheduler dialog
// ---------------------------------------------------------------------

pub unsafe fn show_scheduler() {
    register_dialog_class(w!("JDMSchedulerDialog"), Some(scheduler_proc));
    show_single(
        &SCHEDULER_HWND,
        w!("JDMSchedulerDialog"),
        w!("Scheduler"),
        540,
        430,
        build_scheduler,
    );
}

unsafe fn build_scheduler(hwnd: HWND) {
    let s = scheduler_settings();
    check(hwnd, "Enable scheduler", ID_SCHED_ENABLED, 18, 16, 240);
    set_check(dlg_item(hwnd, ID_SCHED_ENABLED), s.enabled);
    label(hwnd, "Start queue at (HH:MM, 24-hour):", 18, 56, 280);
    edit(
        hwnd,
        &format_time_hhmm(s.start_minute),
        ID_SCHED_START,
        310,
        52,
        80,
    );
    label(hwnd, "Stop queue at (HH:MM):", 18, 92, 280);
    edit(
        hwnd,
        &s.stop_minute.map(format_time_hhmm).unwrap_or_default(),
        ID_SCHED_STOP,
        310,
        88,
        80,
    );
    check(hwnd, "No stop time", ID_SCHED_NO_STOP, 404, 90, 120);
    set_check(dlg_item(hwnd, ID_SCHED_NO_STOP), s.stop_minute.is_none());
    label(hwnd, "Run on these days:", 18, 132, 240);
    for (i, day) in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        .iter()
        .enumerate()
    {
        let c = check(hwnd, day, ID_SCHED_DAY0 + i, 18 + i as i32 * 70, 158, 66);
        set_check(c, s.days_mask & (1u8 << i) != 0);
    }
    label(hwnd, "Max parallel downloads:", 18, 200, 280);
    edit(
        hwnd,
        &s.max_parallel.to_string(),
        ID_SCHED_PARALLEL,
        310,
        196,
        70,
    );
    check(
        hwnd,
        "Shut down PC after queue finishes",
        ID_SCHED_SHUTDOWN,
        18,
        240,
        360,
    );
    set_check(dlg_item(hwnd, ID_SCHED_SHUTDOWN), s.shutdown_after_queue);
    label_h(
        hwnd,
        "(Saved now; shutdown will ask first with a cancellable countdown — a later phase. JDM never powers off silently.)",
        18,
        268,
        500,
        36,
    );
    label_h(
        hwnd,
        "When the start time arrives, paused/queued downloads resume (up to the parallel limit). At the stop time, running downloads pause.",
        18,
        306,
        500,
        44,
    );
    button(hwnd, "Save", ID_SCHED_SAVE, 330, 356, 90);
    button(hwnd, "Cancel", ID_SCHED_CANCEL, 430, 356, 90);
}

unsafe extern "system" fn scheduler_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COMMAND {
        match wparam.0 & 0xffff {
            ID_SCHED_SAVE => {
                let start = parse_time_hhmm(&get_text(dlg_item(hwnd, ID_SCHED_START)));
                let no_stop = get_check(dlg_item(hwnd, ID_SCHED_NO_STOP));
                let stop = if no_stop {
                    None
                } else {
                    parse_time_hhmm(&get_text(dlg_item(hwnd, ID_SCHED_STOP)))
                };
                let mut days = 0u8;
                for i in 0..7 {
                    if get_check(dlg_item(hwnd, ID_SCHED_DAY0 + i)) {
                        days |= 1u8 << i;
                    }
                }
                let enabled = get_check(dlg_item(hwnd, ID_SCHED_ENABLED));
                if start.is_none() || (!no_stop && stop.is_none()) {
                    message(
                        hwnd,
                        "Scheduler",
                        "Times must look like HH:MM (24-hour), for example 02:30.",
                    );
                    return LRESULT(0);
                }
                if enabled && days == 0 {
                    message(
                        hwnd,
                        "Scheduler",
                        "Pick at least one day, or turn the scheduler off.",
                    );
                    return LRESULT(0);
                }
                save_scheduler(
                    SchedulerSettings {
                        enabled,
                        start_minute: start.unwrap_or(0),
                        stop_minute: stop,
                        days_mask: days,
                        max_parallel: get_text(dlg_item(hwnd, ID_SCHED_PARALLEL))
                            .parse()
                            .unwrap_or(3),
                        shutdown_after_queue: get_check(dlg_item(hwnd, ID_SCHED_SHUTDOWN)),
                    }
                    .sanitized(),
                );
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            ID_SCHED_CANCEL => {
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        return LRESULT(0);
    }
    dialog_tail(&SCHEDULER_HWND, hwnd, msg, wparam, lparam)
        .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}

// ---------------------------------------------------------------------
// Registration dialog (our own flow; format check only in this unit)
// ---------------------------------------------------------------------

pub unsafe fn show_registration() {
    register_dialog_class(w!("JDMRegistrationDialog"), Some(registration_proc));
    show_single(
        &REGISTRATION_HWND,
        w!("JDMRegistrationDialog"),
        w!("Registration"),
        480,
        400,
        build_registration,
    );
}

unsafe fn registration_status_text() -> String {
    let app = state();
    let name = app.store.lock().ok().and_then(|store| {
        let first = store.get_setting("reg.first_name").ok().flatten()?;
        let last = store
            .get_setting("reg.last_name")
            .ok()
            .flatten()
            .unwrap_or_default();
        Some(format!("{first} {last}").trim().to_string())
    });
    match name {
        Some(n) if !n.is_empty() => format!("Registered to: {n}"),
        _ => "Status: Trial (not registered yet)".to_string(),
    }
}

unsafe fn build_registration(hwnd: HWND) {
    // Status label carries an ID so it can refresh after registering.
    let status = ctrl(
        hwnd,
        w!("STATIC"),
        "",
        WINDOW_STYLE(0),
        ID_REG_STATUS,
        18,
        14,
        440,
        20,
    );
    set_text(status, &registration_status_text());
    let app = state();
    let saved = |key: &str| {
        app.store
            .lock()
            .ok()
            .and_then(|store| store.get_setting(key).ok().flatten())
            .unwrap_or_default()
    };
    let rows = [
        ("First name:", ID_REG_FIRST, saved("reg.first_name")),
        ("Last name:", ID_REG_LAST, saved("reg.last_name")),
        ("Email:", ID_REG_EMAIL, saved("reg.email")),
        ("Serial key:", ID_REG_SERIAL, String::new()),
    ];
    for (i, (text, id, value)) in rows.iter().enumerate() {
        let y = 56 + i as i32 * 44;
        label(hwnd, text, 18, y + 3, 110);
        edit(hwnd, value, *id, 134, y, 320);
    }
    label_h(
        hwnd,
        "Serial format: XXXX-XXXX-XXXX-XXXX. The full key is never stored.",
        18,
        238,
        440,
        36,
    );
    button(hwnd, "Register", ID_REG_REGISTER, 268, 318, 100);
    button(hwnd, "Close", ID_REG_CLOSE, 378, 318, 84);
}

unsafe extern "system" fn registration_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COMMAND {
        match wparam.0 & 0xffff {
            ID_REG_REGISTER => {
                let form = RegistrationForm {
                    first_name: get_text(dlg_item(hwnd, ID_REG_FIRST)),
                    last_name: get_text(dlg_item(hwnd, ID_REG_LAST)),
                    email: get_text(dlg_item(hwnd, ID_REG_EMAIL)),
                    serial: get_text(dlg_item(hwnd, ID_REG_SERIAL)),
                };
                let problems = form.validate();
                if !problems.is_empty() {
                    message(hwnd, "Registration", &problems.join("\n"));
                    return LRESULT(0);
                }
                let app = state();
                if let Ok(store) = app.store.lock() {
                    let _ = store.set_setting("reg.first_name", form.first_name.trim());
                    let _ = store.set_setting("reg.last_name", form.last_name.trim());
                    let _ = store.set_setting("reg.email", form.email.trim());
                    // Fingerprint only — never the serial itself.
                    let _ = store.set_setting("reg.serial_fingerprint", &form.serial_fingerprint());
                }
                set_text(dlg_item(hwnd, ID_REG_STATUS), &registration_status_text());
                set_text(dlg_item(hwnd, ID_REG_SERIAL), "");
                message(
                    hwnd,
                    "Registration",
                    "Registration details saved.\n\nNote: this build checks the key format only; verification against JDM's own licensing algorithm arrives with the licensing unit.",
                );
            }
            ID_REG_CLOSE => {
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        return LRESULT(0);
    }
    dialog_tail(&REGISTRATION_HWND, hwnd, msg, wparam, lparam)
        .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}

// ---------------------------------------------------------------------
// About dialog
// ---------------------------------------------------------------------

pub unsafe fn show_about() {
    register_dialog_class(w!("JDMAboutDialog"), Some(about_proc));
    show_single(
        &ABOUT_HWND,
        w!("JDMAboutDialog"),
        w!("About JDM"),
        460,
        360,
        build_about,
    );
}

unsafe fn build_about(hwnd: HWND) {
    label(hwnd, "Jubayer Download Manager", 24, 22, 400);
    label(hwnd, &format!("Version {}", jdm_core::VERSION), 24, 52, 400);
    label(hwnd, "Developed by Jubayer Hossain", 24, 82, 400);
    label_h(
        hwnd,
        "Clean-room native download manager for Windows.\nRust + Win32 / Direct2D. Segmented download,\nresume, scheduler, tray, dark mode.",
        24,
        122,
        410,
        60,
    );
    label(hwnd, &registration_status_text(), 24, 206, 410);
    button(hwnd, "Registration...", ID_ABOUT_REG, 24, 282, 150);
    button(hwnd, "OK", ID_ABOUT_OK, 356, 282, 84);
}

unsafe extern "system" fn about_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COMMAND {
        match wparam.0 & 0xffff {
            ID_ABOUT_OK => {
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            ID_ABOUT_REG => show_registration(),
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        return LRESULT(0);
    }
    dialog_tail(&ABOUT_HWND, hwnd, msg, wparam, lparam)
        .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}

// ---------------------------------------------------------------------
// Progress dialog (Direct2D bar, GDI fallback)
// ---------------------------------------------------------------------

pub unsafe fn show_progress(download_id: i64) {
    PROGRESS_ID.store(download_id, Ordering::Relaxed);
    register_dialog_class(w!("JDMProgressDialog"), Some(progress_proc));
    register_dialog_class(w!("JDMProgressBar"), Some(progress_bar_proc));
    register_dialog_class(w!("JDMSegmentGrid"), Some(segment_grid_proc));
    let existing = HWND(PROGRESS_HWND.load(Ordering::Relaxed) as *mut _);
    if !existing.is_invalid() && IsWindow(existing).as_bool() {
        let _ = ShowWindow(existing, SW_SHOW);
        let _ = SetForegroundWindow(existing);
        refresh_progress(existing);
        return;
    }
    show_single(
        &PROGRESS_HWND,
        w!("JDMProgressDialog"),
        w!("Download Progress"),
        580,
        340,
        build_progress,
    );
}

unsafe fn build_progress(hwnd: HWND) {
    ctrl(
        hwnd,
        w!("STATIC"),
        "",
        WINDOW_STYLE(0),
        ID_PROG_NAME,
        18,
        14,
        530,
        22,
    );
    ctrl(
        hwnd,
        w!("JDMProgressBar"),
        "",
        WS_BORDER,
        ID_PROG_BAR,
        18,
        48,
        528,
        30,
    );
    ctrl(
        hwnd,
        w!("STATIC"),
        "",
        WINDOW_STYLE(0),
        ID_PROG_LINE1,
        18,
        92,
        530,
        20,
    );
    ctrl(
        hwnd,
        w!("STATIC"),
        "",
        WINDOW_STYLE(0),
        ID_PROG_LINE2,
        18,
        118,
        530,
        20,
    );
    ctrl(
        hwnd,
        w!("STATIC"),
        "",
        WINDOW_STYLE(0),
        ID_PROG_LINE3,
        18,
        144,
        530,
        20,
    );
    label(hwnd, "Segments:", 18, 172, 530);
    ctrl(
        hwnd,
        w!("JDMSegmentGrid"),
        "",
        WS_BORDER,
        ID_PROG_GRID,
        18,
        194,
        528,
        44,
    );
    button(hwnd, "Pause", ID_PROG_PAUSE, 18, 252, 110);
    button(hwnd, "Cancel Download", ID_PROG_CANCEL, 138, 252, 150);
    button(hwnd, "Open Folder", ID_PROG_FOLDER, 298, 252, 120);
    button(hwnd, "Hide", ID_PROG_HIDE, 452, 252, 94);
    SetTimer(hwnd, PROG_TIMER, 500, None);
    refresh_progress(hwnd);
}

unsafe fn refresh_progress(hwnd: HWND) {
    let id = PROGRESS_ID.load(Ordering::Relaxed);
    let Some((item, live)) = download_snapshot(id) else {
        set_text(dlg_item(hwnd, ID_PROG_NAME), "Download no longer exists.");
        return;
    };
    let downloaded = live
        .as_ref()
        .map(|l| l.downloaded)
        .unwrap_or(item.downloaded);
    let raw_total = live.as_ref().and_then(|l| l.total).or(item.size);
    let speed = live.as_ref().map(|l| l.speed).unwrap_or(0.0);
    let status = live
        .as_ref()
        .map(|l| l.status.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| item.status.as_str().to_string());
    let st = if status == "Complete" {
        jdm_core::DownloadStatus::Complete
    } else {
        item.status
    };
    let total = jdm_core::effective_total(downloaded, raw_total, st);
    let percent = if st == jdm_core::DownloadStatus::Complete {
        "100.0%".to_string()
    } else {
        match total {
            Some(t) if t > 0 => format!("{:.1}%", downloaded as f64 / t as f64 * 100.0),
            _ => "size unknown".to_string(),
        }
    };
    set_text(dlg_item(hwnd, ID_PROG_NAME), &item.file_name);
    set_text(
        dlg_item(hwnd, ID_PROG_LINE1),
        &format!("Status: {status}   |   {percent}"),
    );
    set_text(
        dlg_item(hwnd, ID_PROG_LINE2),
        &format!(
            "Downloaded: {} of {}",
            format_size(downloaded),
            total.map(format_size).unwrap_or_else(|| "unknown".into())
        ),
    );
    let eta = match total {
        Some(t) if t > downloaded => format_eta(t - downloaded, speed),
        _ => "--:--".to_string(),
    };
    set_text(
        dlg_item(hwnd, ID_PROG_LINE3),
        &format!(
            "Speed: {}   |   Time left: {eta}   |   Connections: {}",
            format_speed(speed),
            item.connections
        ),
    );
    let running = status == "Downloading" || status == "Probing";
    set_text(
        dlg_item(hwnd, ID_PROG_PAUSE),
        if running { "Pause" } else { "Resume" },
    );
    let bar = dlg_item(hwnd, ID_PROG_BAR);
    let _ = InvalidateRect(bar, None, false);
    let grid = dlg_item(hwnd, ID_PROG_GRID);
    let _ = InvalidateRect(grid, None, false);
}

unsafe extern "system" fn progress_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            refresh_progress(hwnd);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = PROGRESS_ID.load(Ordering::Relaxed);
            match wparam.0 & 0xffff {
                ID_PROG_PAUSE => {
                    if let Some((_, live)) = download_snapshot(id) {
                        let running = live
                            .map(|l| l.status == "Downloading" || l.status == "Probing")
                            .unwrap_or(false);
                        if running {
                            stop_download(id);
                        } else {
                            resume_download(id);
                        }
                    }
                    refresh_progress(hwnd);
                }
                ID_PROG_CANCEL => {
                    let name = download_snapshot(id)
                        .map(|(item, _)| item.file_name)
                        .unwrap_or_default();
                    let answer = show_generic(crate::catalog::confirm(
                        "Cancel Download",
                        &format!("Cancel downloading \"{name}\"? The partial file is kept, so Resume can continue it."),
                        "Cancel download",
                    ));
                    if answer.button == Some(0) {
                        stop_download(id);
                    }
                    refresh_progress(hwnd);
                }
                ID_PROG_FOLDER => {
                    if let Some((item, _)) = download_snapshot(id) {
                        let folder = wide(&item.folder);
                        ShellExecuteW(
                            hwnd,
                            w!("open"),
                            PCWSTR(folder.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                    }
                }
                ID_PROG_HIDE => {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, PROG_TIMER);
            PROGRESS_HWND.store(0, Ordering::Relaxed);
            LRESULT(0)
        }
        _ => dialog_tail(&PROGRESS_HWND, hwnd, msg, wparam, lparam)
            .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam)),
    }
}

thread_local! {
    /// (bar HWND, factory, render target) — UI thread only.
    static D2D_BAR: RefCell<Option<(isize, ID2D1Factory, ID2D1HwndRenderTarget)>> =
        const { RefCell::new(None) };
}

fn progress_fraction() -> Option<f32> {
    let id = PROGRESS_ID.load(Ordering::Relaxed);
    let (item, live) = download_snapshot(id)?;
    let downloaded = live
        .as_ref()
        .map(|l| l.downloaded)
        .unwrap_or(item.downloaded);
    let status = live.as_ref().map(|l| l.status.as_str()).unwrap_or("");
    let st = if status == "Complete" {
        jdm_core::DownloadStatus::Complete
    } else {
        item.status
    };
    jdm_core::progress_fraction(
        downloaded,
        live.as_ref().and_then(|l| l.total).or(item.size),
        st,
    )
}

unsafe fn paint_bar_d2d(hwnd: HWND, rect: RECT, fraction: Option<f32>) -> bool {
    let pal = palette();
    D2D_BAR.with(|slot| {
        let mut slot = slot.borrow_mut();
        let needs_create = slot
            .as_ref()
            .map(|(raw, _, _)| *raw != hwnd.0 as isize)
            .unwrap_or(true);
        if needs_create {
            *slot = None;
            let factory: ID2D1Factory =
                match D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) {
                    Ok(f) => f,
                    Err(_) => return false,
                };
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                ..Default::default()
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: rect.right.max(1) as u32,
                    height: rect.bottom.max(1) as u32,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            match factory.CreateHwndRenderTarget(&props, &hwnd_props) {
                Ok(target) => *slot = Some((hwnd.0 as isize, factory, target)),
                Err(_) => return false,
            }
        }
        let Some((_, _, target)) = slot.as_ref() else {
            return false;
        };
        let _ = target.Resize(&D2D_SIZE_U {
            width: rect.right.max(1) as u32,
            height: rect.bottom.max(1) as u32,
        });
        let color = |rgb: u32| {
            let (r, g, b, a) = Palette::rgba_f32(rgb);
            D2D1_COLOR_F { r, g, b, a }
        };
        let draw = (|| -> windows::core::Result<()> {
            target.BeginDraw();
            target.Clear(Some(&color(pal.surface)));
            let track = target.CreateSolidColorBrush(&color(pal.muted), None)?;
            let fill = target.CreateSolidColorBrush(&color(pal.accent), None)?;
            let (w, h) = (rect.right as f32, rect.bottom as f32);
            target.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: w,
                    bottom: h,
                },
                &track,
            );
            // Unknown total: show a partial bar; stats line says so.
            let frac = fraction.unwrap_or(0.3);
            target.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: w * frac,
                    bottom: h,
                },
                &fill,
            );
            target.EndDraw(None, None)
        })();
        if draw.is_err() {
            *slot = None; // recreate next paint; GDI covers this one
            return false;
        }
        true
    })
}

unsafe fn paint_bar_gdi(hwnd: HWND, rect: RECT, fraction: Option<f32>) {
    let pal = palette();
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let track = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
        pal.muted,
    )));
    let _ = FillRect(hdc, &rect, track);
    let frac = fraction.unwrap_or(0.3);
    let fill_rect = RECT {
        left: 0,
        top: 0,
        right: (rect.right as f32 * frac) as i32,
        bottom: rect.bottom,
    };
    let fill = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
        pal.accent,
    )));
    let _ = FillRect(hdc, &fill_rect, fill);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(track.0));
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(fill.0));
    let _ = EndPaint(hwnd, &ps);
}

fn segment_cells() -> Vec<f32> {
    let id = PROGRESS_ID.load(Ordering::Relaxed);
    let Some((item, live)) = download_snapshot(id) else {
        return vec![];
    };
    let downloaded = live
        .as_ref()
        .map(|l| l.downloaded)
        .unwrap_or(item.downloaded);
    let status = live.as_ref().map(|l| l.status.as_str()).unwrap_or("");
    let complete = status == "Complete" || item.status == jdm_core::DownloadStatus::Complete;
    if let Some(l) = &live {
        if !l.segments.is_empty() {
            return l
                .segments
                .iter()
                .map(|(a, b, done)| {
                    if complete {
                        1.0
                    } else {
                        let len = (b - a + 1) as f64;
                        (*done as f64 / len).clamp(0.0, 1.0) as f32
                    }
                })
                .collect();
        }
    }
    let total = jdm_core::effective_total(
        downloaded,
        live.as_ref().and_then(|l| l.total).or(item.size),
        item.status,
    );
    match total {
        Some(t) if t > 0 => jdm_engine::plan_segments(t, item.connections)
            .iter()
            .map(|(a, b)| {
                if complete {
                    1.0
                } else {
                    ((downloaded.saturating_sub(*a)) as f64 / (b - a + 1) as f64).clamp(0.0, 1.0)
                        as f32
                }
            })
            .collect(),
        _ => vec![if complete { 1.0 } else { 0.0 }],
    }
}
unsafe extern "system" fn segment_grid_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let pal = palette();
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let track = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
                pal.muted,
            )));
            let _ = FillRect(hdc, &rect, track);
            let fill = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
                pal.accent,
            )));
            let cells = segment_cells();
            let n = cells.len().max(1) as i32;
            let gap = 2;
            let cw = ((rect.right - gap * (n + 1)) / n).max(4);
            for (i, frac) in cells.iter().enumerate() {
                let x = gap + i as i32 * (cw + gap);
                let cell = RECT {
                    left: x,
                    top: gap,
                    right: x + cw,
                    bottom: rect.bottom - gap,
                };
                let _ = FillRect(hdc, &cell, track);
                let fh = ((rect.bottom - gap * 2) as f32 * frac) as i32;
                if fh > 0 {
                    let fr = RECT {
                        left: x,
                        top: rect.bottom - gap - fh,
                        right: x + cw,
                        bottom: rect.bottom - gap,
                    };
                    let _ = FillRect(hdc, &fr, fill);
                }
            }
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(track.0));
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(fill.0));
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
unsafe extern "system" fn progress_bar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let fraction = progress_fraction();
            if paint_bar_d2d(hwnd, rect, fraction) {
                // Validate the update region; Direct2D already drew.
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            } else {
                paint_bar_gdi(hwnd, rect, fraction);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1), // bar paints itself; avoid flicker
        WM_DESTROY => {
            D2D_BAR.with(|slot| *slot.borrow_mut() = None);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Phase 3: generic dialog builder (catalog "Generic" entries)
// ---------------------------------------------------------------------

const ID_GEN_FIELD0: usize = 7100;
const ID_GEN_BTN0: usize = 7200;

static GENERIC_OPEN: AtomicBool = AtomicBool::new(false);
static GENERIC_SPEC: Mutex<Option<GenericDialogSpec>> = Mutex::new(None);
static GENERIC_RESULT: Mutex<Option<GenericResult>> = Mutex::new(None);

/// Outcome of `show_generic`: pressed button index (None = closed
/// with the X button / Esc) and field values in spec order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericResult {
    pub button: Option<usize>,
    pub fields: Vec<String>,
}

impl GenericResult {
    fn cancelled() -> Self {
        Self {
            button: None,
            fields: Vec::new(),
        }
    }
}

pub fn generic_open() -> bool {
    GENERIC_OPEN.load(Ordering::Relaxed)
}

/// Show a modal generic dialog (message + fields + buttons) and wait
/// for the answer. Runs its own message loop on the UI thread and
/// disables the main window meanwhile. If one is already open (timer
/// re-entry during the modal loop), returns cancelled immediately
/// instead of stacking dialogs.
pub unsafe fn show_generic(spec: GenericDialogSpec) -> GenericResult {
    if GENERIC_OPEN.swap(true, Ordering::Relaxed) {
        return GenericResult::cancelled();
    }
    register_dialog_class(w!("JDMGenericDialog"), Some(generic_proc));
    let title = wide(&spec.title);
    // Rough height: wrapped message lines + field rows + buttons.
    let msg_lines = spec
        .message
        .lines()
        .map(|l| (l.chars().count() / 68).max(1) + usize::from(l.chars().count() % 68 > 0))
        .sum::<usize>()
        .max(1);
    let msg_h = if spec.message.is_empty() {
        0
    } else {
        (msg_lines as i32 * 18 + 8).min(340)
    };
    let height = 56 + msg_h + spec.fields.len() as i32 * 36 + 52;
    if let Ok(mut slot) = GENERIC_SPEC.lock() {
        *slot = Some(spec.clone());
    }
    if let Ok(mut slot) = GENERIC_RESULT.lock() {
        *slot = None;
    }
    let parent = MAIN_HWND();
    let created = create_window_ex(
        WINDOW_EX_STYLE(0),
        w!("JDMGenericDialog"),
        PCWSTR(title.as_ptr()),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        520,
        height,
        Some(parent),
        None,
        Some(hinstance()),
        None,
    );
    let hwnd = match created {
        Ok(h) => h,
        Err(_) => {
            GENERIC_OPEN.store(false, Ordering::Relaxed);
            return GenericResult::cancelled();
        }
    };
    let mut y = 14;
    if !spec.message.is_empty() {
        label_h(hwnd, &spec.message, 16, y, 472, msg_h);
        y += msg_h + 8;
    }
    let mut first_edit = HWND::default();
    for (i, field) in spec.fields.iter().enumerate() {
        label(hwnd, &field.label, 16, y + 3, 110);
        let mut style = WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        if field.password {
            style |= WINDOW_STYLE(ES_PASSWORD as u32);
        }
        if field.read_only {
            style |= WINDOW_STYLE(ES_READONLY as u32);
        }
        let edit_hwnd = ctrl(
            hwnd,
            w!("EDIT"),
            &field.initial,
            style,
            ID_GEN_FIELD0 + i,
            132,
            y,
            356,
            24,
        );
        if i == 0 && !field.read_only {
            first_edit = edit_hwnd;
        }
        y += 36;
    }
    // Buttons right-aligned, spec order left-to-right. Width shrinks
    // so 4-button presets (#41/#71) still fit the 520px dialog.
    let btn_w = if spec.buttons.len() > 3 {
        (472 - (spec.buttons.len() as i32 - 1) * 8) / spec.buttons.len() as i32
    } else {
        150
    };
    let total_w = spec.buttons.len() as i32 * (btn_w + 8) - 8;
    let mut x = (504 - total_w).max(16);
    let default_btn = spec
        .default_button
        .min(spec.buttons.len().saturating_sub(1));
    let mut default_hwnd = HWND::default();
    for (i, text) in spec.buttons.iter().enumerate() {
        let style = if i == default_btn {
            BS_DEFPUSHBUTTON
        } else {
            BS_PUSHBUTTON
        };
        let btn = ctrl(
            hwnd,
            w!("BUTTON"),
            text,
            WINDOW_STYLE(style as u32) | WS_TABSTOP,
            ID_GEN_BTN0 + i,
            x,
            y + 6,
            btn_w,
            30,
        );
        if i == default_btn {
            default_hwnd = btn;
        }
        x += btn_w + 8;
    }
    let _ = SetFocus(if first_edit.is_invalid() {
        default_hwnd
    } else {
        first_edit
    });
    if !parent.is_invalid() {
        let _ = EnableWindow(parent, false);
    }
    // Modal loop. IsDialogMessage gives Tab/Enter/Esc behaviour;
    // Enter -> WM_COMMAND IDOK(1), Esc -> IDCANCEL(2).
    let mut quit = false;
    loop {
        let done = GENERIC_RESULT.lock().map(|r| r.is_some()).unwrap_or(true);
        if done || !IsWindow(hwnd).as_bool() {
            break;
        }
        let mut msg = MSG::default();
        let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
        if got.0 == 0 {
            quit = true; // WM_QUIT: repost after cleanup
            break;
        }
        if got.0 == -1 {
            break;
        }
        if !IsDialogMessageW(hwnd, &msg).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    if !parent.is_invalid() {
        let _ = EnableWindow(parent, true);
        let _ = SetForegroundWindow(parent);
    }
    if IsWindow(hwnd).as_bool() {
        let _ = DestroyWindow(hwnd);
    }
    if let Ok(mut slot) = GENERIC_SPEC.lock() {
        *slot = None;
    }
    GENERIC_OPEN.store(false, Ordering::Relaxed);
    if quit {
        PostQuitMessage(0);
    }
    GENERIC_RESULT
        .lock()
        .ok()
        .and_then(|mut r| r.take())
        .unwrap_or_else(GenericResult::cancelled)
}

unsafe fn generic_finish(hwnd: HWND, button: Option<usize>) {
    let field_count = GENERIC_SPEC
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| s.fields.len()))
        .unwrap_or(0);
    let fields = (0..field_count)
        .map(|i| get_text(dlg_item(hwnd, ID_GEN_FIELD0 + i)))
        .collect();
    if let Ok(mut slot) = GENERIC_RESULT.lock() {
        *slot = Some(GenericResult { button, fields });
    }
    let _ = DestroyWindow(hwnd);
}

unsafe extern "system" fn generic_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            if id >= ID_GEN_BTN0 {
                generic_finish(hwnd, Some(id - ID_GEN_BTN0));
            } else if id == 1 {
                // IDOK from IsDialogMessage (Enter) = default button.
                let default_btn = GENERIC_SPEC
                    .lock()
                    .ok()
                    .and_then(|s| s.as_ref().map(|s| s.default_button))
                    .unwrap_or(0);
                generic_finish(hwnd, Some(default_btn));
            } else if id == 2 {
                generic_finish(hwnd, None); // IDCANCEL (Esc)
            } else {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            generic_finish(hwnd, None);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
            ctl_color(msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Phase 3: Queue Properties (catalog #10)
// ---------------------------------------------------------------------

const ID_QUEUE_SAVE: usize = 6001;
const ID_QUEUE_CANCEL: usize = 6002;
const ID_QUEUE_NAME: usize = 6010;
const ID_QUEUE_ENABLED: usize = 6011;
const ID_QUEUE_PARALLEL: usize = 6012;
const ID_QUEUE_START: usize = 6013;
const ID_QUEUE_STOP: usize = 6014;
const ID_QUEUE_NO_STOP: usize = 6015;
const ID_QUEUE_DAY0: usize = 6020; // +0..6 Sunday..Saturday
const ID_QUEUE_SPEED: usize = 6030;
const ID_QUEUE_ACTION: usize = 6031;
const ID_QUEUE_PROGRAM: usize = 6032;
static QUEUE_HWND: AtomicUsize = AtomicUsize::new(0);

fn load_queue_properties() -> QueueProperties {
    let app = state();
    let sched = scheduler_settings();
    let loaded = match app.store.lock() {
        Ok(store) => QueueProperties::from_lookup(|k| store.get_setting(k).ok().flatten(), &sched),
        Err(_) => QueueProperties::from_lookup(|_| None, &sched),
    };
    loaded
}

pub unsafe fn show_queue_properties() {
    register_dialog_class(w!("JDMQueuePropertiesDialog"), Some(queue_proc));
    show_single(
        &QUEUE_HWND,
        w!("JDMQueuePropertiesDialog"),
        w!("Queue Properties"),
        560,
        540,
        build_queue,
    );
}

unsafe fn build_queue(hwnd: HWND) {
    let q = load_queue_properties();
    label(hwnd, "Queue name:", 18, 18, 150);
    edit(hwnd, &q.name, ID_QUEUE_NAME, 176, 14, 340);
    check(
        hwnd,
        "Run this queue on a schedule",
        ID_QUEUE_ENABLED,
        18,
        54,
        360,
    );
    set_check(dlg_item(hwnd, ID_QUEUE_ENABLED), q.enabled);
    label(hwnd, "Max parallel downloads:", 18, 92, 240);
    edit(
        hwnd,
        &q.max_parallel.to_string(),
        ID_QUEUE_PARALLEL,
        270,
        88,
        70,
    );
    label(hwnd, "Start queue at (HH:MM, 24-hour):", 18, 128, 290);
    edit(
        hwnd,
        &format_time_hhmm(q.start_minute),
        ID_QUEUE_START,
        320,
        124,
        80,
    );
    label(hwnd, "Stop queue at (HH:MM):", 18, 164, 290);
    edit(
        hwnd,
        &q.stop_minute.map(format_time_hhmm).unwrap_or_default(),
        ID_QUEUE_STOP,
        320,
        160,
        80,
    );
    check(hwnd, "No stop time", ID_QUEUE_NO_STOP, 412, 162, 130);
    set_check(dlg_item(hwnd, ID_QUEUE_NO_STOP), q.stop_minute.is_none());
    label(hwnd, "Run on these days:", 18, 204, 240);
    for (i, day) in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        .iter()
        .enumerate()
    {
        let c = check(hwnd, day, ID_QUEUE_DAY0 + i, 18 + i as i32 * 72, 230, 68);
        set_check(c, q.days_mask & (1u8 << i) != 0);
    }
    label(
        hwnd,
        "Queue speed limit KB/s (0 = unlimited):",
        18,
        272,
        330,
    );
    edit(
        hwnd,
        &q.speed_limit_kbps.to_string(),
        ID_QUEUE_SPEED,
        360,
        268,
        90,
    );
    label(hwnd, "When the queue finishes:", 18, 312, 220);
    combo(
        hwnd,
        &QueueCompleteAction::LABELS,
        q.on_complete as usize,
        ID_QUEUE_ACTION,
        246,
        308,
        270,
    );
    label(hwnd, "Program to run:", 18, 352, 150);
    edit(hwnd, &q.run_program, ID_QUEUE_PROGRAM, 176, 348, 340);
    label_h(
        hwnd,
        "Start/stop times, days and parallel limit drive the scheduler immediately. When the queue finishes, Run-program / Exit run at once; Shut down PC first shows a 30-second cancellable countdown — JDM never powers off silently.",
        18,
        390,
        520,
        52,
    );
    button(hwnd, "Save", ID_QUEUE_SAVE, 346, 462, 90);
    button(hwnd, "Cancel", ID_QUEUE_CANCEL, 446, 462, 90);
}

unsafe extern "system" fn queue_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COMMAND {
        match wparam.0 & 0xffff {
            ID_QUEUE_SAVE => {
                let start = parse_time_hhmm(&get_text(dlg_item(hwnd, ID_QUEUE_START)));
                let no_stop = get_check(dlg_item(hwnd, ID_QUEUE_NO_STOP));
                let stop = if no_stop {
                    None
                } else {
                    parse_time_hhmm(&get_text(dlg_item(hwnd, ID_QUEUE_STOP)))
                };
                if start.is_none() || (!no_stop && stop.is_none()) {
                    message(
                        hwnd,
                        "Queue Properties",
                        "Times must look like HH:MM (24-hour), for example 02:30.",
                    );
                    return LRESULT(0);
                }
                let mut days = 0u8;
                for i in 0..7 {
                    if get_check(dlg_item(hwnd, ID_QUEUE_DAY0 + i)) {
                        days |= 1u8 << i;
                    }
                }
                let q = QueueProperties {
                    name: get_text(dlg_item(hwnd, ID_QUEUE_NAME)),
                    enabled: get_check(dlg_item(hwnd, ID_QUEUE_ENABLED)),
                    max_parallel: get_text(dlg_item(hwnd, ID_QUEUE_PARALLEL))
                        .parse()
                        .unwrap_or(3),
                    start_minute: start.unwrap_or(0),
                    stop_minute: stop,
                    days_mask: days,
                    speed_limit_kbps: get_text(dlg_item(hwnd, ID_QUEUE_SPEED))
                        .parse()
                        .unwrap_or(0),
                    on_complete: QueueCompleteAction::from_u32(
                        send_msg(dlg_item(hwnd, ID_QUEUE_ACTION), CB_GETCURSEL, None, None)
                            .0
                            .max(0) as u32,
                    ),
                    run_program: get_text(dlg_item(hwnd, ID_QUEUE_PROGRAM)),
                }
                .sanitized();
                let problems = q.validate();
                if !problems.is_empty() {
                    message(hwnd, "Queue Properties", &problems.join("\n"));
                    return LRESULT(0);
                }
                let app = state();
                if let Ok(store) = app.store.lock() {
                    for (key, value) in q.to_pairs() {
                        let _ = store.set_setting(key, &value);
                    }
                }
                // Timing fields drive the real scheduler timer.
                save_scheduler(q.to_scheduler());
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            ID_QUEUE_CANCEL => {
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        return LRESULT(0);
    }
    dialog_tail(&QUEUE_HWND, hwnd, msg, wparam, lparam)
        .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}

// ---------------------------------------------------------------------
// Phase 3: Category Properties (catalog #6)
// ---------------------------------------------------------------------

const ID_CAT_COMBO: usize = 6100;
const ID_CAT_FOLDER: usize = 6101;
const ID_CAT_EXT: usize = 6102;
const ID_CAT_SAVE: usize = 6103;
const ID_CAT_CANCEL: usize = 6104;
static CAT_HWND: AtomicUsize = AtomicUsize::new(0);
static CAT_CURRENT: Mutex<String> = Mutex::new(String::new());
static CAT_CACHE: Mutex<Option<HashMap<String, CategoryProperties>>> = Mutex::new(None);

fn load_all_categories() -> HashMap<String, CategoryProperties> {
    let app = state();
    let mut out = HashMap::new();
    for name in CATEGORY_NAMES {
        let cat = match app.store.lock() {
            Ok(store) => {
                CategoryProperties::from_lookup(name, |k| store.get_setting(k).ok().flatten())
            }
            Err(_) => CategoryProperties::defaults_for(name),
        };
        out.insert(name.to_string(), cat);
    }
    out
}

pub unsafe fn show_category_properties(initial: &str) {
    register_dialog_class(w!("JDMCategoryPropertiesDialog"), Some(category_proc));
    let initial = if CATEGORY_NAMES.contains(&initial) {
        initial.to_string()
    } else {
        "General".to_string()
    };
    let existing = HWND(CAT_HWND.load(Ordering::Relaxed) as *mut _);
    if !existing.is_invalid() && IsWindow(existing).as_bool() {
        let _ = ShowWindow(existing, SW_SHOW);
        let _ = SetForegroundWindow(existing);
        return;
    }
    if let Ok(mut cache) = CAT_CACHE.lock() {
        *cache = Some(load_all_categories());
    }
    if let Ok(mut current) = CAT_CURRENT.lock() {
        *current = initial;
    }
    show_single(
        &CAT_HWND,
        w!("JDMCategoryPropertiesDialog"),
        w!("Category Properties"),
        580,
        360,
        build_category,
    );
}

unsafe fn category_fields_into_cache(hwnd: HWND) {
    let current = CAT_CURRENT.lock().map(|c| c.clone()).unwrap_or_default();
    if let Ok(mut cache) = CAT_CACHE.lock() {
        if let Some(map) = cache.as_mut() {
            map.insert(
                current.clone(),
                CategoryProperties {
                    name: current,
                    folder: get_text(dlg_item(hwnd, ID_CAT_FOLDER)),
                    extensions: crate::grabber::normalize_extensions(&get_text(dlg_item(
                        hwnd, ID_CAT_EXT,
                    ))),
                }
                .sanitized(),
            );
        }
    }
}

unsafe fn category_load_into_fields(hwnd: HWND, name: &str) {
    let cat = CAT_CACHE
        .lock()
        .ok()
        .and_then(|cache| cache.as_ref().and_then(|m| m.get(name).cloned()))
        .unwrap_or_else(|| CategoryProperties::defaults_for(name));
    set_text(dlg_item(hwnd, ID_CAT_FOLDER), &cat.folder);
    set_text(dlg_item(hwnd, ID_CAT_EXT), &cat.extensions_text());
    if let Ok(mut current) = CAT_CURRENT.lock() {
        *current = name.to_string();
    }
}

unsafe fn build_category(hwnd: HWND) {
    let current = CAT_CURRENT.lock().map(|c| c.clone()).unwrap_or_default();
    let sel = CATEGORY_NAMES
        .iter()
        .position(|n| *n == current)
        .unwrap_or(0);
    label(hwnd, "Category:", 18, 18, 110);
    combo(hwnd, &CATEGORY_NAMES, sel, ID_CAT_COMBO, 136, 14, 220);
    label(
        hwnd,
        "Save folder (empty = default download folder):",
        18,
        62,
        520,
    );
    edit(hwnd, "", ID_CAT_FOLDER, 18, 86, 528);
    label(
        hwnd,
        "File extensions in this category (space separated):",
        18,
        130,
        520,
    );
    edit(hwnd, "", ID_CAT_EXT, 18, 154, 528);
    label_h(
        hwnd,
        "New downloads whose extension matches are filed into this category and saved to its folder. General is the catch-all for everything else. Switching category keeps your unsaved edits; Save writes all categories.",
        18,
        194,
        528,
        52,
    );
    button(hwnd, "Save", ID_CAT_SAVE, 366, 268, 90);
    button(hwnd, "Cancel", ID_CAT_CANCEL, 466, 268, 90);
    category_load_into_fields(hwnd, &current);
}

unsafe extern "system" fn category_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COMMAND {
        let id = wparam.0 & 0xffff;
        let notify = (wparam.0 >> 16) & 0xffff;
        match id {
            // CBN_SELCHANGE = 1
            ID_CAT_COMBO if notify == 1 => {
                let sel = send_msg(dlg_item(hwnd, ID_CAT_COMBO), CB_GETCURSEL, None, None).0;
                if let Some(name) = usize::try_from(sel)
                    .ok()
                    .and_then(|i| CATEGORY_NAMES.get(i))
                {
                    category_fields_into_cache(hwnd);
                    category_load_into_fields(hwnd, name);
                }
            }
            ID_CAT_SAVE => {
                category_fields_into_cache(hwnd);
                let cache = CAT_CACHE
                    .lock()
                    .ok()
                    .and_then(|c| c.clone())
                    .unwrap_or_default();
                let mut problems = Vec::new();
                for name in CATEGORY_NAMES {
                    if let Some(cat) = cache.get(name) {
                        for p in cat.validate() {
                            problems.push(format!("{name}: {p}"));
                        }
                    }
                }
                if !problems.is_empty() {
                    message(hwnd, "Category Properties", &problems.join("\n"));
                    return LRESULT(0);
                }
                let app = state();
                if let Ok(store) = app.store.lock() {
                    for cat in cache.values() {
                        for (key, value) in cat.to_pairs() {
                            let _ = store.set_setting(&key, &value);
                        }
                    }
                }
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            ID_CAT_CANCEL => {
                let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        return LRESULT(0);
    }
    dialog_tail(&CAT_HWND, hwnd, msg, wparam, lparam)
        .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}

// ---------------------------------------------------------------------
// Phase 3: Site Grabber (catalog #107-110, one dialog)
// ---------------------------------------------------------------------

const ID_GRAB_URL: usize = 6200;
const ID_GRAB_DEPTH: usize = 6201;
const ID_GRAB_EXT: usize = 6202;
const ID_GRAB_SAME_HOST: usize = 6203;
const ID_GRAB_EXPLORE: usize = 6204;
const ID_GRAB_STATUS: usize = 6205;
const ID_GRAB_LIST: usize = 6206;
const ID_GRAB_DOWNLOAD_SEL: usize = 6207;
const ID_GRAB_DOWNLOAD_ALL: usize = 6208;
const ID_GRAB_CLOSE: usize = 6209;
const GRAB_TIMER: usize = 8;
static GRAB_HWND: AtomicUsize = AtomicUsize::new(0);
static GRAB_SHOWN_VERSION: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
struct GrabState {
    running: bool,
    status: String,
    results: Vec<String>,
    version: usize,
}
static GRAB_STATE: Mutex<Option<GrabState>> = Mutex::new(None);

fn grab_update(f: impl FnOnce(&mut GrabState)) {
    if let Ok(mut slot) = GRAB_STATE.lock() {
        let state = slot.get_or_insert_with(GrabState::default);
        f(state);
        state.version += 1;
    }
}

pub unsafe fn show_grabber() {
    register_dialog_class(w!("JDMGrabberDialog"), Some(grabber_proc));
    show_single(
        &GRAB_HWND,
        w!("JDMGrabberDialog"),
        w!("Site Grabber"),
        720,
        560,
        build_grabber,
    );
}

unsafe fn build_grabber(hwnd: HWND) {
    label(hwnd, "Site address:", 18, 16, 120);
    edit(hwnd, "https://", ID_GRAB_URL, 146, 12, 540);
    label(hwnd, "Depth (1-5):", 18, 54, 120);
    edit(hwnd, "1", ID_GRAB_DEPTH, 146, 50, 50);
    label(hwnd, "Only these extensions (empty = all):", 216, 54, 260);
    edit(hwnd, "", ID_GRAB_EXT, 486, 50, 200);
    check(
        hwnd,
        "Only links from the same site",
        ID_GRAB_SAME_HOST,
        18,
        88,
        300,
    );
    set_check(dlg_item(hwnd, ID_GRAB_SAME_HOST), true);
    button(hwnd, "Explore", ID_GRAB_EXPLORE, 566, 84, 120);
    let status = ctrl(
        hwnd,
        w!("STATIC"),
        "Enter a site address and press Explore. Depth 1 lists links on that page; higher depth also follows page links.",
        WINDOW_STYLE(0),
        ID_GRAB_STATUS,
        18,
        124,
        668,
        20,
    );
    let _ = status;
    ctrl(
        hwnd,
        w!("LISTBOX"),
        "",
        WINDOW_STYLE((LBS_EXTENDEDSEL | LBS_NOTIFY) as u32) | WS_VSCROLL | WS_BORDER | WS_TABSTOP,
        ID_GRAB_LIST,
        18,
        152,
        668,
        300,
    );
    button(
        hwnd,
        "Download Selected",
        ID_GRAB_DOWNLOAD_SEL,
        18,
        466,
        170,
    );
    button(hwnd, "Download All", ID_GRAB_DOWNLOAD_ALL, 198, 466, 140);
    button(hwnd, "Close", ID_GRAB_CLOSE, 596, 466, 90);
    SetTimer(hwnd, GRAB_TIMER, 300, None);
    GRAB_SHOWN_VERSION.store(0, Ordering::Relaxed);
    refresh_grabber(hwnd);
}

unsafe fn refresh_grabber(hwnd: HWND) {
    let snapshot = GRAB_STATE.lock().ok().and_then(|slot| {
        slot.as_ref()
            .map(|s| (s.version, s.status.clone(), s.results.clone()))
    });
    let Some((version, status, results)) = snapshot else {
        return;
    };
    if version == GRAB_SHOWN_VERSION.load(Ordering::Relaxed) {
        return;
    }
    GRAB_SHOWN_VERSION.store(version, Ordering::Relaxed);
    if !status.is_empty() {
        set_text(dlg_item(hwnd, ID_GRAB_STATUS), &status);
    }
    let list = dlg_item(hwnd, ID_GRAB_LIST);
    send_msg(list, LB_RESETCONTENT, None, None);
    for url in &results {
        let t = wide(url);
        send_msg(list, LB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
    }
}

/// Fetch one page's HTML through the engine (probe + download to a
/// temp file). The engine has no grabber/fetch API yet; reusing its
/// HTTPS download keeps TLS verification identical to downloads.
fn fetch_page(url: &str) -> Result<String, String> {
    let probe = jdm_engine::probe(url).map_err(|e| e.to_string())?;
    if let Some(len) = probe.content_length {
        if len > 8 * 1024 * 1024 {
            return Err(format!("page is too large to explore ({len} bytes)"));
        }
    }
    if let Some(ct) = &probe.content_type {
        let ct = ct.to_ascii_lowercase();
        if !ct.contains("html") && !ct.starts_with("text/") {
            return Err(format!("not a web page (content type {ct})"));
        }
    }
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dest = std::env::temp_dir().join(format!("jdm-grabber-{}-{n}.html", std::process::id()));
    let opts = jdm_engine::DownloadOptions {
        connections: 1,
        cancel: std::sync::Arc::new(AtomicBool::new(false)),
        ..Default::default()
    };
    let result = jdm_engine::download(url, &dest, &opts, |_, _, _| {});
    let html = result
        .map_err(|e| e.to_string())
        .and_then(|_| {
            // Chunked pages have no probe length; cap what we read.
            let len = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            if len > 8 * 1024 * 1024 {
                return Err(format!("page is too large to explore ({len} bytes)"));
            }
            std::fs::read(&dest).map_err(|e| e.to_string())
        })
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let _ = std::fs::remove_file(&dest);
    let _ = std::fs::remove_file(jdm_engine::state_path_for(&dest));
    html
}

fn run_grabber(config: GrabberConfig) {
    grab_update(|s| {
        s.running = true;
        s.results.clear();
        s.status = format!("Exploring {} …", config.url);
    });
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut frontier = vec![config.url.clone()];
    let mut results: Vec<String> = Vec::new();
    let mut pages = 0usize;
    let mut last_error = String::new();
    for _level in 0..config.depth {
        let mut next: Vec<String> = Vec::new();
        for page in frontier {
            if pages >= 50 || results.len() >= config.max_links {
                break;
            }
            if !visited.insert(page.clone()) {
                continue;
            }
            pages += 1;
            match fetch_page(&page) {
                Ok(html) => {
                    let links = extract_links(&html, &page);
                    for link in filter_links(links.clone(), &config) {
                        if !results.contains(&link) {
                            results.push(link);
                        }
                    }
                    // Follow page-like links one level deeper.
                    for link in links {
                        if looks_like_page(&link) && !visited.contains(&link) {
                            let same = crate::grabber::host_of(&link)
                                == crate::grabber::host_of(&config.url);
                            if !config.same_host_only || same {
                                next.push(link);
                            }
                        }
                    }
                }
                Err(e) => last_error = e,
            }
            let (found, done_pages) = (results.len(), pages);
            grab_update(|s| {
                s.status = format!("Exploring… {done_pages} page(s) read, {found} link(s) found");
                s.results = results.clone();
            });
        }
        frontier = next;
        if frontier.is_empty() {
            break;
        }
    }
    results.truncate(config.max_links);
    grab_update(|s| {
        s.running = false;
        s.results = results.clone();
        s.status = if results.is_empty() && !last_error.is_empty() {
            format!("No links found. Last error: {last_error}")
        } else {
            format!(
                "Found {} link(s) from {pages} page(s). Select links (Ctrl+click for several), then Download Selected.",
                results.len()
            )
        };
    });
}

unsafe fn grabber_download(hwnd: HWND, selected_only: bool) {
    let results = GRAB_STATE
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|s| s.results.clone()))
        .unwrap_or_default();
    if results.is_empty() {
        message(
            hwnd,
            "Site Grabber",
            "Explore a site first — the list is empty.",
        );
        return;
    }
    let chosen: Vec<String> = if selected_only {
        let list = dlg_item(hwnd, ID_GRAB_LIST);
        let count = send_msg(list, LB_GETSELCOUNT, None, None).0;
        if count <= 0 {
            message(
                hwnd,
                "Site Grabber",
                "Select at least one link first (Ctrl+click for several), or use Download All.",
            );
            return;
        }
        let mut indices = vec![0i32; count as usize];
        send_msg(
            list,
            LB_GETSELITEMS,
            Some(WPARAM(count as usize)),
            Some(LPARAM(indices.as_mut_ptr() as isize)),
        );
        indices
            .iter()
            .filter_map(|i| {
                usize::try_from(*i)
                    .ok()
                    .and_then(|i| results.get(i).cloned())
            })
            .collect()
    } else {
        results
    };
    let total = chosen.len();
    let mut added = 0usize;
    for url in &chosen {
        if add_download_url(url) {
            added += 1;
        }
    }
    message(
        hwnd,
        "Site Grabber",
        &format!("Added {added} of {total} link(s) to the download list."),
    );
}

unsafe extern "system" fn grabber_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            refresh_grabber(hwnd);
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_GRAB_EXPLORE => {
                    let running = GRAB_STATE
                        .lock()
                        .map(|slot| slot.as_ref().map(|s| s.running).unwrap_or(false))
                        .unwrap_or(false);
                    if running {
                        return LRESULT(0);
                    }
                    let config = GrabberConfig {
                        url: get_text(dlg_item(hwnd, ID_GRAB_URL)),
                        depth: get_text(dlg_item(hwnd, ID_GRAB_DEPTH)).parse().unwrap_or(1),
                        extensions: crate::grabber::normalize_extensions(&get_text(dlg_item(
                            hwnd,
                            ID_GRAB_EXT,
                        ))),
                        same_host_only: get_check(dlg_item(hwnd, ID_GRAB_SAME_HOST)),
                        ..Default::default()
                    }
                    .sanitized();
                    let problems = config.validate();
                    if !problems.is_empty() {
                        message(hwnd, "Site Grabber", &problems.join("\n"));
                        return LRESULT(0);
                    }
                    std::thread::spawn(move || run_grabber(config));
                }
                ID_GRAB_DOWNLOAD_SEL => grabber_download(hwnd, true),
                ID_GRAB_DOWNLOAD_ALL => grabber_download(hwnd, false),
                ID_GRAB_CLOSE => {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, GRAB_TIMER);
            GRAB_HWND.store(0, Ordering::Relaxed);
            LRESULT(0)
        }
        _ => dialog_tail(&GRAB_HWND, hwnd, msg, wparam, lparam)
            .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam)),
    }
}

// ---------------------------------------------------------------------
// Phase 4: queue on-complete execution helpers (#50/#51/#85/#86)
// ---------------------------------------------------------------------

const ID_COUNTDOWN_TEXT: usize = 7301;
const ID_COUNTDOWN_NOW: usize = 7302;
const ID_COUNTDOWN_CANCEL: usize = 7303;
const COUNTDOWN_TIMER: usize = 9;

static COUNTDOWN_OPEN: AtomicBool = AtomicBool::new(false);
static COUNTDOWN_LEFT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
/// None = still counting, Some(true) = shut down now / time ran out,
/// Some(false) = user cancelled (button, Esc, or closing the dialog).
static COUNTDOWN_RESULT: Mutex<Option<bool>> = Mutex::new(None);

pub fn countdown_open() -> bool {
    COUNTDOWN_OPEN.load(Ordering::Relaxed)
}

/// #51 dedicated cancellable countdown. Returns true only when the
/// user pressed "Shut down now" or let the full countdown run out;
/// Cancel / Esc / closing the window all return false. The default
/// focus is Cancel, so pressing Enter never shuts the PC down.
/// Shutdown itself is `shutdown_pc`, called by the caller only on
/// a true return — JDM never powers off silently.
pub unsafe fn show_shutdown_countdown(seconds: u32) -> bool {
    if COUNTDOWN_OPEN.swap(true, Ordering::Relaxed) {
        return false;
    }
    register_dialog_class(w!("JDMShutdownCountdown"), Some(countdown_proc));
    COUNTDOWN_LEFT.store(seconds as i32, Ordering::Relaxed);
    if let Ok(mut slot) = COUNTDOWN_RESULT.lock() {
        *slot = None;
    }
    let parent = MAIN_HWND();
    let created = create_window_ex(
        WINDOW_EX_STYLE(0),
        w!("JDMShutdownCountdown"),
        w!("Shutting Down"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        480,
        210,
        Some(parent),
        None,
        Some(hinstance()),
        None,
    );
    let hwnd = match created {
        Ok(h) => h,
        Err(_) => {
            COUNTDOWN_OPEN.store(false, Ordering::Relaxed);
            return false;
        }
    };
    ctrl(
        hwnd,
        w!("STATIC"),
        &countdown_text(seconds as i32),
        WINDOW_STYLE(0),
        ID_COUNTDOWN_TEXT,
        18,
        18,
        428,
        64,
    );
    button(hwnd, "Shut down now", ID_COUNTDOWN_NOW, 128, 112, 150);
    let cancel = ctrl(
        hwnd,
        w!("BUTTON"),
        "Cancel shutdown",
        WINDOW_STYLE(BS_DEFPUSHBUTTON as u32) | WS_TABSTOP,
        ID_COUNTDOWN_CANCEL,
        288,
        112,
        158,
        30,
    );
    let _ = SetFocus(cancel);
    let _ = SetForegroundWindow(hwnd);
    SetTimer(hwnd, COUNTDOWN_TIMER, 1000, None);
    if !parent.is_invalid() {
        let _ = EnableWindow(parent, false);
    }
    // Modal loop, same pattern as show_generic.
    let mut quit = false;
    loop {
        let done = COUNTDOWN_RESULT.lock().map(|r| r.is_some()).unwrap_or(true);
        if done || !IsWindow(hwnd).as_bool() {
            break;
        }
        let mut msg = MSG::default();
        let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
        if got.0 == 0 {
            quit = true;
            break;
        }
        if got.0 == -1 {
            break;
        }
        if !IsDialogMessageW(hwnd, &msg).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = KillTimer(hwnd, COUNTDOWN_TIMER);
    if !parent.is_invalid() {
        let _ = EnableWindow(parent, true);
        let _ = SetForegroundWindow(parent);
    }
    if IsWindow(hwnd).as_bool() {
        let _ = DestroyWindow(hwnd);
    }
    COUNTDOWN_OPEN.store(false, Ordering::Relaxed);
    if quit {
        PostQuitMessage(0);
        return false; // app is quitting anyway; do not shut down
    }
    COUNTDOWN_RESULT
        .lock()
        .ok()
        .and_then(|mut r| r.take())
        .unwrap_or(false)
}

fn countdown_text(left: i32) -> String {
    format!(
        "The download queue has finished.\nJDM will shut down this PC in {left} second(s).\nPress Cancel shutdown to keep using the PC."
    )
}

unsafe fn countdown_finish(hwnd: HWND, shut_down: bool) {
    if let Ok(mut slot) = COUNTDOWN_RESULT.lock() {
        if slot.is_none() {
            *slot = Some(shut_down);
        }
    }
    let _ = DestroyWindow(hwnd);
}

unsafe extern "system" fn countdown_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            let left = COUNTDOWN_LEFT.fetch_sub(1, Ordering::Relaxed) - 1;
            if left <= 0 {
                countdown_finish(hwnd, true);
            } else {
                set_text(dlg_item(hwnd, ID_COUNTDOWN_TEXT), &countdown_text(left));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_COUNTDOWN_NOW => countdown_finish(hwnd, true),
                // Cancel button, and IDCANCEL (2) from Esc.
                ID_COUNTDOWN_CANCEL | 2 => countdown_finish(hwnd, false),
                // IDOK (1) from Enter = default button = Cancel.
                1 => countdown_finish(hwnd, false),
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            countdown_finish(hwnd, false);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
            ctl_color(msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// #86: launch the queue-finish program via ShellExecute (handles
/// .exe/.bat/shortcuts and quoted paths with arguments). Returns a
/// human-readable result for the #50 dialog.
pub unsafe fn run_program(command: &str) -> Result<String, String> {
    let (program, args) = crate::dialog_logic::split_program_command(command)
        .ok_or_else(|| "No program is configured in Queue Properties.".to_string())?;
    let program_w = wide(&program);
    let args_w = wide(&args);
    let result = ShellExecuteW(
        MAIN_HWND(),
        w!("open"),
        PCWSTR(program_w.as_ptr()),
        if args.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(args_w.as_ptr())
        },
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
    // ShellExecute returns a value > 32 on success (legacy HINSTANCE).
    if result.0 as usize > 32 {
        Ok(format!("Started: {command}"))
    } else {
        Err(format!(
            "Windows could not start \"{program}\" (ShellExecute code {}). Check the path in Queue Properties.",
            result.0 as usize
        ))
    }
}

/// #85: shut the PC down now. Only ever called after the user let
/// the #51 countdown finish or pressed "Shut down now". Adjusts
/// SeShutdownPrivilege on our own token first (required by
/// ExitWindowsEx for a normal user session), then requests a
/// shutdown that lets hung apps be forced after the system timeout
/// (EWX_FORCEIFHUNG) instead of force-killing everything.
pub unsafe fn shutdown_pc() -> Result<(), String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Shutdown::{
        ExitWindowsEx, EWX_FORCEIFHUNG, EWX_SHUTDOWN, SHUTDOWN_REASON,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = HANDLE::default();
    OpenProcessToken(
        GetCurrentProcess(),
        TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
        &mut token,
    )
    .map_err(|e| format!("opening the process token failed: {e}"))?;
    let privilege_name = wide("SeShutdownPrivilege");
    let mut luid = LUID::default();
    let lookup = LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(privilege_name.as_ptr()), &mut luid);
    let adjusted = lookup.and_then(|()| {
        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None)
    });
    let _ = CloseHandle(token);
    adjusted.map_err(|e| format!("enabling the shutdown privilege failed: {e}"))?;
    ExitWindowsEx(EWX_SHUTDOWN | EWX_FORCEIFHUNG, SHUTDOWN_REASON(0))
        .map_err(|e| format!("ExitWindowsEx failed: {e}"))
}
