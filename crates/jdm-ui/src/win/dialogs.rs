//! Phase 2 dialogs: Options (tabbed), Scheduler, Registration, About,
//! and the per-download Progress dialog. All native Win32 controls;
//! the progress bar is custom-drawn with Direct2D (GDI fallback).
//! Settings logic lives in `crate::settings` (pure, unit-tested);
//! this module only binds controls to it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::Mutex;

use jdm_core::{format_eta, format_size, format_speed};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    BST_CHECKED, NMHDR, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCN_SELCHANGE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{
    apply_theme, create_child, create_window_ex, ctl_color, download_snapshot, message, palette,
    register_dialog_class, resume_download, save_scheduler, save_ui_settings, scheduler_settings,
    send_msg, set_font, settings, state, stop_download, wide, MAIN_HWND,
};
use crate::settings::{
    format_time_hhmm, parse_time_hhmm, Palette, RegistrationForm, SchedulerSettings, UiSettings,
};

// Control IDs (main window uses 101-303).
const ID_OPT_TAB: usize = 1000;
const ID_OPT_OK: usize = 1001;
const ID_OPT_APPLY: usize = 1002;
const ID_OPT_CANCEL: usize = 1003;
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
// Options dialog (tabbed)
// ---------------------------------------------------------------------

const OPT_TABS: [&str; 10] = [
    "General",
    "Downloads",
    "Connection",
    "Browser",
    "Categories",
    "Scheduler",
    "Proxy",
    "Notifications",
    "Appearance",
    "Advanced",
];
const CATEGORY_NAMES: [&str; 6] = [
    "General",
    "Compressed",
    "Documents",
    "Music",
    "Programs",
    "Video",
];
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
const F_CAP_CHROME: usize = 1130;
const F_CAP_EDGE: usize = 1131;
const F_CAP_FIREFOX: usize = 1132;
const F_CAT_FOLDER0: usize = 1140; // +0..5
const F_SCHED_ENABLED: usize = 1150;
const F_PROXY_MODE: usize = 1160;
const F_PROXY_HOST: usize = 1161;
const F_PROXY_PORT: usize = 1162;
const F_TOAST_COMPLETE: usize = 1170;
const F_TOAST_ERROR: usize = 1171;
const F_DARK: usize = 1180;
const F_UPDATES: usize = 1190;

pub unsafe fn show_options() {
    register_dialog_class(w!("JDMOptionsDialog"), Some(options_proc));
    register_dialog_class(w!("JDMOptionsPage"), Some(page_proc));
    show_single(
        &OPTIONS_HWND,
        w!("JDMOptionsDialog"),
        w!("Options"),
        660,
        540,
        build_options,
    );
}

unsafe extern "system" fn page_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(
        msg,
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX
    ) {
        return ctl_color(msg, wparam, lparam);
    }
    // Forward button clicks (e.g. Open Scheduler) to the dialog.
    if msg == WM_COMMAND {
        if let Ok(parent) = GetParent(hwnd) {
            return SendMessageW(parent, msg, wparam, lparam);
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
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
    let s = settings();
    let tab = ctrl(
        hwnd,
        w!("SysTabControl32"),
        "",
        WS_TABSTOP,
        ID_OPT_TAB,
        10,
        10,
        624,
        440,
    );
    for (i, name) in OPT_TABS.iter().enumerate() {
        let mut text = wide(name);
        let item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: windows::core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        send_msg(
            tab,
            TCM_INSERTITEMW,
            Some(WPARAM(i)),
            Some(LPARAM(&item as *const _ as isize)),
        );
    }
    if let Ok(mut map) = OPT_CONTROLS.lock() {
        *map = Some(HashMap::new());
    }
    let mut pages = Vec::new();
    for i in 0..OPT_TABS.len() {
        if let Ok(page) = create_window_ex(
            WINDOW_EX_STYLE(0),
            w!("JDMOptionsPage"),
            PCWSTR::null(),
            WS_CHILD | if i == 0 { WS_VISIBLE } else { WINDOW_STYLE(0) },
            16,
            42,
            612,
            400,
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
    button(hwnd, "OK", ID_OPT_OK, 396, 462, 76);
    button(hwnd, "Apply", ID_OPT_APPLY, 480, 462, 76);
    button(hwnd, "Cancel", ID_OPT_CANCEL, 564, 462, 76);
}

unsafe fn build_options_page(page: HWND, index: usize, s: &UiSettings) {
    let x = 16;
    match index {
        0 => {
            // General
            opt_register(F_START_WIN, check(page, "Start JDM when Windows starts (saved; autostart entry is set by the installer)", F_START_WIN, x, 14, 580));
            opt_register(
                F_MIN_TRAY,
                check(page, "Minimize to tray icon", F_MIN_TRAY, x, 46, 320),
            );
            opt_register(
                F_CLOSE_TRAY,
                check(
                    page,
                    "Close button hides JDM to tray (Exit from tray menu quits)",
                    F_CLOSE_TRAY,
                    x,
                    78,
                    520,
                ),
            );
            opt_register(
                F_CONFIRM_DEL,
                check(
                    page,
                    "Ask before deleting a download",
                    F_CONFIRM_DEL,
                    x,
                    110,
                    380,
                ),
            );
            opt_register(
                F_SOUNDS,
                check(
                    page,
                    "Play sounds on download events",
                    F_SOUNDS,
                    x,
                    142,
                    380,
                ),
            );
            opt_register(
                F_CLIPBOARD,
                check(
                    page,
                    "Watch clipboard for download links",
                    F_CLIPBOARD,
                    x,
                    174,
                    420,
                ),
            );
            label(page, "Language:", x, 214, 90);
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
                    210,
                    180,
                ),
            );
            label_h(
                page,
                "(Interface translation arrives with the language pack; choice is saved now.)",
                x,
                248,
                560,
                36,
            );
            set_check(opt_ctrl(F_START_WIN), s.start_with_windows);
            set_check(opt_ctrl(F_MIN_TRAY), s.minimize_to_tray);
            set_check(opt_ctrl(F_CLOSE_TRAY), s.close_to_tray);
            set_check(opt_ctrl(F_CONFIRM_DEL), s.confirm_delete);
            set_check(opt_ctrl(F_SOUNDS), s.play_sounds);
            set_check(opt_ctrl(F_CLIPBOARD), s.capture_clipboard);
        }
        1 => {
            // Downloads (includes File Types)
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
            label(page, "(engine cap: later unit)", x + 410, 52, 200);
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
            label(
                page,
                "Default download folder (empty = Downloads\\JDM):",
                x,
                164,
                560,
            );
            opt_register(
                F_FOLDER,
                edit(page, &s.download_folder, F_FOLDER, x, 188, 570),
            );
            label(
                page,
                "File types to capture (space separated):",
                x,
                228,
                560,
            );
            opt_register(
                F_FILE_TYPES,
                edit(page, &s.file_types, F_FILE_TYPES, x, 252, 570),
            );
            label(page, "Never capture these types:", x, 292, 560);
            opt_register(
                F_EXCLUDED,
                edit(page, &s.excluded_types, F_EXCLUDED, x, 316, 570),
            );
        }
        2 => {
            // Connection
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
            label(page, "User-Agent (empty = JDM default):", x, 56, 400);
            opt_register(
                F_USER_AGENT,
                edit(page, &s.user_agent, F_USER_AGENT, x, 80, 570),
            );
            label(page, "Proxy settings are on the Proxy tab.", x, 124, 420);
        }
        3 => {
            // Browser integration
            label(page, "Capture downloads from these browsers:", x, 14, 480);
            opt_register(
                F_CAP_CHROME,
                check(page, "Google Chrome", F_CAP_CHROME, x, 46, 260),
            );
            opt_register(
                F_CAP_EDGE,
                check(page, "Microsoft Edge", F_CAP_EDGE, x, 78, 260),
            );
            opt_register(
                F_CAP_FIREFOX,
                check(page, "Mozilla Firefox", F_CAP_FIREFOX, x, 110, 260),
            );
            label_h(
                page,
                "(Choices are saved now; extension capture is wired in the browser unit.)",
                x,
                150,
                580,
                36,
            );
            set_check(opt_ctrl(F_CAP_CHROME), s.capture_chrome);
            set_check(opt_ctrl(F_CAP_EDGE), s.capture_edge);
            set_check(opt_ctrl(F_CAP_FIREFOX), s.capture_firefox);
        }
        4 => {
            // Categories / Save To
            label(
                page,
                "Save folder per category (empty = default folder):",
                x,
                12,
                560,
            );
            let app = state();
            for (i, name) in CATEGORY_NAMES.iter().enumerate() {
                let y = 44 + i as i32 * 40;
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
                    edit(page, &saved, F_CAT_FOLDER0 + i, x + 120, y, 450),
                );
            }
        }
        5 => {
            // Scheduler summary
            let sched = scheduler_settings();
            opt_register(
                F_SCHED_ENABLED,
                check(
                    page,
                    "Enable scheduler (start/stop the queue automatically)",
                    F_SCHED_ENABLED,
                    x,
                    16,
                    520,
                ),
            );
            set_check(opt_ctrl(F_SCHED_ENABLED), sched.enabled);
            label(
                page,
                &format!(
                    "Start {}  |  Stop {}  |  Max parallel {}",
                    format_time_hhmm(sched.start_minute),
                    sched
                        .stop_minute
                        .map(format_time_hhmm)
                        .unwrap_or_else(|| "never".into()),
                    sched.max_parallel
                ),
                x,
                54,
                560,
            );
            button(page, "Open Scheduler...", ID_OPT_OPEN_SCHEDULER, x, 90, 180);
        }
        6 => {
            // Proxy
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
                edit(page, &s.proxy_host, F_PROXY_HOST, x + 130, 52, 300),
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
                "(Saved now; proxy routing is wired in the engine unit.)",
                x,
                132,
                560,
            );
        }
        7 => {
            // Notifications
            opt_register(
                F_TOAST_COMPLETE,
                check(
                    page,
                    "Show tray notification when a download completes",
                    F_TOAST_COMPLETE,
                    x,
                    16,
                    520,
                ),
            );
            opt_register(
                F_TOAST_ERROR,
                check(
                    page,
                    "Show tray notification when a download fails",
                    F_TOAST_ERROR,
                    x,
                    48,
                    520,
                ),
            );
            set_check(opt_ctrl(F_TOAST_COMPLETE), s.toast_on_complete);
            set_check(opt_ctrl(F_TOAST_ERROR), s.toast_on_error);
        }
        8 => {
            // Appearance
            opt_register(F_DARK, check(page, "Dark mode", F_DARK, x, 16, 220));
            set_check(opt_ctrl(F_DARK), s.dark_mode);
            label(
                page,
                "Applies on OK/Apply. You can also toggle it from the View menu.",
                x,
                52,
                560,
            );
            label(
                page,
                "Toolbar buttons keep the native Windows look in both modes.",
                x,
                78,
                560,
            );
        }
        _ => {
            // Advanced
            opt_register(
                F_UPDATES,
                check(
                    page,
                    "Check for updates automatically",
                    F_UPDATES,
                    x,
                    16,
                    420,
                ),
            );
            set_check(opt_ctrl(F_UPDATES), s.check_updates);
            label(
                page,
                &format!("Jubayer Download Manager v{}", jdm_core::VERSION),
                x,
                54,
                480,
            );
            button(
                page,
                "Reset all settings to defaults",
                ID_OPT_RESET,
                x,
                90,
                260,
            );
        }
    }
}

unsafe fn read_options() -> UiSettings {
    let old = settings();
    let num = |id: usize, fallback: u32| get_text(opt_ctrl(id)).parse().unwrap_or(fallback);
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
        capture_chrome: get_check(opt_ctrl(F_CAP_CHROME)),
        capture_edge: get_check(opt_ctrl(F_CAP_EDGE)),
        capture_firefox: get_check(opt_ctrl(F_CAP_FIREFOX)),
        toast_on_complete: get_check(opt_ctrl(F_TOAST_COMPLETE)),
        toast_on_error: get_check(opt_ctrl(F_TOAST_ERROR)),
        dark_mode: get_check(opt_ctrl(F_DARK)),
        language: if send_msg(opt_ctrl(F_LANGUAGE), CB_GETCURSEL, None, None).0 == 1 {
            "বাংলা".into()
        } else {
            "English".into()
        },
        check_updates: get_check(opt_ctrl(F_UPDATES)),
    }
    .sanitized()
}

unsafe fn apply_options() {
    let new = read_options();
    save_ui_settings(new);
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

unsafe extern "system" fn options_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
            if hdr.idFrom == ID_OPT_TAB && hdr.code == TCN_SELCHANGE {
                let sel = send_msg(hdr.hwndFrom, TCM_GETCURSEL, None, None).0;
                if let Ok(pages) = OPT_PAGES.lock() {
                    for (i, raw) in pages.iter().enumerate() {
                        let page = HWND(*raw as *mut _);
                        let _ = ShowWindow(page, if i as isize == sel { SW_SHOW } else { SW_HIDE });
                    }
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_OPT_OK => {
                    apply_options();
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                ID_OPT_APPLY => apply_options(),
                ID_OPT_CANCEL => {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                ID_OPT_OPEN_SCHEDULER => show_scheduler(),
                ID_OPT_RESET => {
                    save_ui_settings(UiSettings::default());
                    save_scheduler(SchedulerSettings::default());
                    apply_theme();
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    message(MAIN_HWND(), "Options", "Settings were reset to defaults.");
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
    label_h(
        hwnd,
        "(Per-segment grid arrives when the engine exposes segment state to the UI.)",
        18,
        176,
        530,
        36,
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
    let total = live.as_ref().and_then(|l| l.total).or(item.size);
    let speed = live.as_ref().map(|l| l.speed).unwrap_or(0.0);
    let status = live
        .as_ref()
        .map(|l| l.status.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| item.status.as_str().to_string());
    let percent = match total {
        Some(t) if t > 0 => format!("{:.1}%", downloaded as f64 / t as f64 * 100.0),
        _ => "size unknown".to_string(),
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
                    stop_download(id);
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
    let total = live.as_ref().and_then(|l| l.total).or(item.size)?;
    if total == 0 {
        return None;
    }
    Some((downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32)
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
