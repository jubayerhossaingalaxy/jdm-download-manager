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
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontIndirectW, CreatePen, CreateSolidBrush, DeleteObject,
    DrawTextW, EndPaint, FillRect, FrameRect, GetObjectW, InvalidateRect, LineTo, MoveToEx,
    SelectObject, SetBkMode, SetTextColor, DEFAULT_CHARSET, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, FW_BOLD, HFONT, LOGFONTW, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    BST_CHECKED, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS,
    LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETBKCOLOR,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVM_SETTEXTBKCOLOR,
    LVM_SETTEXTCOLOR, LVNI_SELECTED, LVS_EX_FULLROWSELECT, LVS_NOCOLUMNHEADER, LVS_REPORT,
    LVS_SHOWSELALWAYS, LVS_SINGLESEL, NMHDR, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_GETITEMCOUNT,
    TCM_GETITEMW, TCM_INSERTITEMW, TCM_SETCURSEL, TCN_SELCHANGE, TCS_MULTILINE, TCS_OWNERDRAWFIXED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{
    add_download_url, apply_theme, create_child, create_window_ex, ctl_color, download_snapshot,
    message, message_error, register_dialog_class, resume_download, save_scheduler,
    save_ui_settings, scheduler_settings, send_msg, set_font, settings, state, stop_download,
    update_settings, wide, HOMEPAGE_URL, MAIN_HWND,
};
use crate::catalog::GenericDialogSpec;
use crate::grabber::{extract_links, filter_links, looks_like_page, GrabberConfig};
use crate::props::{CategoryProperties, QueueCompleteAction, QueueProperties, CATEGORY_NAMES};
use crate::settings::{
    format_time_hhmm, parse_time_hhmm, Palette, RegistrationForm, SchedulerSettings, UiSettings,
};

// Control IDs (main window uses 101-303).
// Options fields start at 1100 (see build_options_pages).
const ID_PROG_BAR: usize = 5001;
const ID_PROG_PAUSE: usize = 5002;
const ID_PROG_CANCEL: usize = 5003;
const ID_PROG_HIDE: usize = 5005;
/// IDM-style "Download status" controls.
const ID_PROG_INFO: usize = 5010;
const ID_PROG_SEG: usize = 5011;
const ID_PROG_LIST: usize = 5012;
const ID_PROG_TAB: usize = 5013;
const ID_PROG_CAPTION: usize = 5014;
const ID_PROG_LIMIT_CHK: usize = 5015;
const ID_PROG_LIMIT_EDIT: usize = 5016;
const ID_PROG_OPEN_CHK: usize = 5017;
const ID_PROG_FOLDER_CHK: usize = 5018;
static PROG_DETAILS: AtomicBool = AtomicBool::new(true);
static PROG_TAB: AtomicUsize = AtomicUsize::new(0);
/// Progress bar colours measured from the reference: light track, green fill.
const PROG_TRACK: u32 = 0xE6E6E6;
const PROG_FILL: u32 = 0x06B025;
/// Segment bar colours: white cells with a grey edge and blue fill.
const SEG_TRACK: u32 = 0xFFFFFF;
const SEG_EDGE: u32 = 0xA0A0A0;
const SEG_FILL: u32 = 0x1156BE;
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
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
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
    // w/h are the CLIENT size: grow by the caption/border so bottom
    // buttons are never clipped (owner: no clipping in any popup).
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let _ = AdjustWindowRectEx(
        &mut rc,
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
        false,
        WINDOW_EX_STYLE(0),
    );
    if let Ok(hwnd) = create_window_ex(
        WINDOW_EX_STYLE(0),
        class,
        title,
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        rc.right - rc.left,
        rc.bottom - rc.top,
        Some(MAIN_HWND()),
        None,
        Some(hinstance()),
        None,
    ) {
        slot.store(hwnd.0 as usize, Ordering::Relaxed);
        build(hwnd);
        super::flow::theme_children(hwnd);
        let _ = InvalidateRect(hwnd, None, true);
    }
}

/// Common dialog message tail: dark-mode colours + close destroys.
/// Flat dialog background: palette surface in both themes (owner:
/// no white popup windows in dark mode, no old-style buttons).
pub(crate) unsafe fn erase_palette(hwnd: HWND, wparam: WPARAM) -> LRESULT {
    let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(super::palette().surface)));
    let _ = FillRect(hdc, &rc, brush);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
    LRESULT(1)
}

unsafe fn dialog_tail(
    slot: &AtomicUsize,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    if msg == WM_DRAWITEM {
        return Some(super::flow::draw_button(lparam));
    }
    if msg == WM_ERASEBKGND {
        return Some(erase_palette(hwnd, wparam));
    }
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
// Configuration dialog: two-row tab strip like the reference. The
// reference keeps this dialog light in every theme, so it does too.
// ---------------------------------------------------------------------

const OPT_TABS: [&str; 10] = [
    "General",
    "File types",
    "Save to",
    "Downloads",
    "Connection",
    "Proxy / Socks",
    "Sites Logins",
    "Sounds",
    "Appearance",
    "Advanced",
];
/// Right-aligned page titles under the tab strip (bold; General regular).
const OPT_TITLES: [&str; 10] = [
    "Browser/System Integration",
    "Downloaded file types",
    "Save to",
    "Default download settings",
    "Connections and Limits",
    "Proxy / socks configuration",
    "Sites and logins",
    "Sound settings",
    "Appearance",
    "Advanced settings",
];
const OPT_PAGE_W: i32 = 381;
const OPT_PAGE_H: i32 = 422;
static OPT_TITLE_FONT: AtomicUsize = AtomicUsize::new(0);

const ID_OPT_TAB: usize = 1000;
const ID_OPT_OK: usize = 1001;
const ID_OPT_HELP: usize = 1002;
const ID_OPT_RESET: usize = 1003;
const ID_OPT_BROWSE_FOLDER: usize = 1004;
const ID_OPT_DEFAULT_TYPES: usize = 1005;
const ID_OPT_DEFAULT_EXCLUDED: usize = 1006;
const ID_OPT_CAT_BROWSE0: usize = 1010; // +0..5

// Field IDs, grouped by page.
const F_START_WIN: usize = 1100;
const F_MIN_TRAY: usize = 1101;
const F_CLOSE_TRAY: usize = 1102;
const F_CONFIRM_DEL: usize = 1103;
const F_SOUNDS: usize = 1104;
const F_CLIPBOARD: usize = 1105;
const F_LANGUAGE: usize = 1106;
const F_SHOW_TIPS: usize = 1107;
const F_SHOW_COMPLETE: usize = 1108;
const F_DUP_ACTION: usize = 1109;
const F_CONNECTIONS: usize = 1110;
const F_SPEED_LIMIT: usize = 1111;
const F_RETRY: usize = 1112;
const F_TIMEOUT: usize = 1113;
const F_FOLDER: usize = 1114;
const F_FILE_TYPES: usize = 1115;
const F_EXCLUDED: usize = 1116;
const F_USER_AGENT: usize = 1120;
const F_CAP_CHROME: usize = 1130;
const F_CAP_EDGE: usize = 1131;
const F_CAP_FIREFOX: usize = 1132;
const F_CAT_FOLDER0: usize = 1140; // +0..5
const F_PROXY_NONE: usize = 1160;
const F_PROXY_SYSTEM: usize = 1161;
const F_PROXY_MANUAL: usize = 1162;
const F_PROXY_HOST: usize = 1163;
const F_PROXY_PORT: usize = 1164;
const F_TOAST_COMPLETE: usize = 1170;
const F_TOAST_ERROR: usize = 1171;
const F_SOUND_COMPLETE: usize = 1172;
const F_SOUND_ERROR: usize = 1173;
const F_THEME: usize = 1180;
// R15: Sites Logins page (real feature: per-host credentials that the
// download engine uses when the site asks for authentication).
const F_SITE_HOST: usize = 1191;
const F_SITE_USER: usize = 1192;
const F_SITE_PASS: usize = 1193;
const F_SITE_LIST: usize = 1194;
const ID_OPT_SITE_ADD: usize = 1007;
const ID_OPT_SITE_DEL: usize = 1008;
/// The page edits a working copy; OK persists it to the store.
static OPT_SITE_LOGINS: std::sync::Mutex<Vec<crate::dialog_logic::SiteLogin>> =
    std::sync::Mutex::new(Vec::new());
const F_UPDATES: usize = 1190;

pub unsafe fn show_options() {
    register_dialog_class(w!("JDMOptionsDialog"), Some(options_proc));
    register_dialog_class(w!("JDMOptionsPage"), Some(page_proc));
    show_single(
        &OPTIONS_HWND,
        w!("JDMOptionsDialog"),
        w!("Jubayer Download Manager Configuration"),
        430,
        531,
        build_options,
    );
}

/// Keyboard navigation (Tab / Enter / Esc) for the modeless dialogs.
/// Returns true when the message was consumed.
pub(crate) unsafe fn dialog_message(msg: &MSG) -> bool {
    // R5 (BUG-UI-08): Esc closes the active modeless dialog; Enter
    // presses its default button (OK / Save / Go). The windows are not
    // real dialog templates, so IsDialogMessageW alone never did this.
    if msg.message == WM_KEYDOWN {
        let key = msg.wParam.0 as u32;
        let defaults: [(&AtomicUsize, usize); 6] = [
            (&OPTIONS_HWND, ID_OPT_OK),
            (&SCHEDULER_HWND, ID_SCHED_SAVE),
            (&REGISTRATION_HWND, ID_REG_OK),
            (&ABOUT_HWND, ID_ABOUT_CLOSE),
            (&PROGRESS_HWND, ID_PROG_HIDE),
            (&QUICK_HWND, ID_QUICK_GO),
        ];
        for (slot, default_cmd) in defaults {
            let hwnd = HWND(slot.load(Ordering::Relaxed) as *mut _);
            if hwnd.is_invalid() || !IsWindow(hwnd).as_bool() {
                continue;
            }
            if msg.hwnd != hwnd && !IsChild(hwnd, msg.hwnd).as_bool() {
                continue;
            }
            if key == 0x1B {
                // VK_ESCAPE
                let _ = DestroyWindow(hwnd);
                return true;
            }
            if key == 0x0D {
                // VK_RETURN
                SendMessageW(hwnd, WM_COMMAND, WPARAM(default_cmd), LPARAM(0));
                return true;
            }
        }
    }
    for slot in [
        &OPTIONS_HWND,
        &SCHEDULER_HWND,
        &REGISTRATION_HWND,
        &ABOUT_HWND,
        &PROGRESS_HWND,
        &QUICK_HWND,
    ] {
        let hwnd = HWND(slot.load(Ordering::Relaxed) as *mut _);
        if !hwnd.is_invalid() && IsWindow(hwnd).as_bool() && IsDialogMessageW(hwnd, msg).as_bool() {
            return true;
        }
    }
    false
}

/// Open one of JDM's own HTML help pages (next to the exe, or the
/// workspace copy when running from a build directory).
pub(crate) unsafe fn open_help_file(name: &str) {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("help").join(name));
        }
    }
    candidates.push(std::path::PathBuf::from("resources/help").join(name));
    let path = candidates
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| std::path::PathBuf::from(name));
    let Some(text) = path.to_str() else { return };
    let w = wide(text);
    let _ = ShellExecuteW(
        MAIN_HWND(),
        w!("open"),
        PCWSTR(w.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
}

/// The system UI font with a bold weight, created once.
unsafe fn title_font() -> HFONT {
    let raw = OPT_TITLE_FONT.load(Ordering::Relaxed);
    if raw != 0 {
        return HFONT(raw as *mut _);
    }
    let mut lf = LOGFONTW::default();
    let got = GetObjectW(
        super::ui_font(),
        std::mem::size_of::<LOGFONTW>() as i32,
        Some(&mut lf as *mut _ as *mut core::ffi::c_void),
    );
    if got == 0 {
        lf = LOGFONTW {
            lfHeight: -12,
            lfWeight: FW_BOLD.0 as i32,
            lfCharSet: DEFAULT_CHARSET,
            ..Default::default()
        };
        let face: Vec<u16> = "Segoe UI".encode_utf16().collect();
        for (i, c) in face.iter().enumerate() {
            lf.lfFaceName[i] = *c;
        }
    } else {
        lf.lfWeight = FW_BOLD.0 as i32;
    }
    let font = CreateFontIndirectW(&lf);
    OPT_TITLE_FONT.store(font.0 as usize, Ordering::Relaxed);
    font
}

unsafe fn paint_page(hwnd: HWND) {
    let index = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as usize;
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let _ = DrawIconEx(hdc, 34, 4, super::app_icon(), 32, 32, 0, None, DI_NORMAL);
    // Title: General in the regular UI font, the rest bold; right-aligned.
    let font = if index == 0 {
        super::ui_font()
    } else {
        title_font()
    };
    let old = SelectObject(hdc, font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, COLORREF(Palette::colorref(super::palette().text)));
    let mut text = wide(OPT_TITLES.get(index).copied().unwrap_or(""));
    let mut rc = RECT {
        left: 80,
        top: 5,
        right: 374,
        bottom: 27,
    };
    let _ = DrawTextW(
        hdc,
        &mut text,
        &mut rc,
        DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    let _ = SelectObject(hdc, old);
    let pen = CreatePen(PS_SOLID, 1, COLORREF(0xA0A0A0));
    let old_pen = SelectObject(hdc, pen);
    let mut lines = vec![32];
    if index == 5 {
        lines.extend([76, 112]);
    }
    for y in lines {
        let _ = MoveToEx(hdc, 80, y, None);
        let _ = LineTo(hdc, 374, y);
    }
    let _ = SelectObject(hdc, old_pen);
    let _ = DeleteObject(pen);
    let _ = EndPaint(hwnd, &ps);
}

unsafe extern "system" fn page_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let brush = CreateSolidBrush(COLORREF(Palette::colorref(super::palette().surface)));
            let _ = FillRect(hdc, &rc, brush);
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
            LRESULT(1)
        }
        WM_PAINT => {
            paint_page(hwnd);
            LRESULT(0)
        }
        // Edits and lists keep their own colours; labels and check boxes
        // sit on the white page.
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => ctl_color(msg, wparam, lparam),
        WM_COMMAND => {
            // Button clicks and edit notifications go to the dialog.
            if let Ok(parent) = GetParent(hwnd) {
                return SendMessageW(parent, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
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

/// Controls on the pages use the system UI font (9pt Segoe UI on
/// Windows 10), like the reference's Configuration pages.
unsafe fn f9(hwnd: HWND) -> HWND {
    super::set_ui_font(hwnd);
    hwnd
}
#[allow(clippy::too_many_arguments)]
unsafe fn page_ctrl(
    page: HWND,
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> HWND {
    f9(ctrl(page, class, text, style, id, x, y, w, h))
}
unsafe fn page_label(page: HWND, text: &str, x: i32, y: i32, w: i32) -> HWND {
    f9(label(page, text, x, y, w))
}
/// Right-aligned label (ends at x + w).
unsafe fn page_label_r(page: HWND, text: &str, x: i32, y: i32, w: i32) -> HWND {
    page_ctrl(page, w!("STATIC"), text, WINDOW_STYLE(2), 0, x, y, w, 20)
}
unsafe fn page_check(page: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    f9(check(page, text, id, x, y, w))
}
unsafe fn page_edit(page: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    f9(edit(page, text, id, x, y, w))
}
unsafe fn page_mledit(page: HWND, text: &str, id: usize, x: i32, y: i32, w: i32, h: i32) -> HWND {
    page_ctrl(
        page,
        w!("EDIT"),
        text,
        WS_BORDER
            | WS_VSCROLL
            | WS_TABSTOP
            | WINDOW_STYLE(ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32),
        id,
        x,
        y,
        w,
        h,
    )
}
unsafe fn page_radio(
    page: HWND,
    text: &str,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
    first: bool,
) -> HWND {
    let mut style = WINDOW_STYLE(BS_AUTORADIOBUTTON as u32) | WS_TABSTOP;
    if first {
        style |= WS_GROUP;
    }
    page_ctrl(page, w!("BUTTON"), text, style, id, x, y, w, 20)
}
unsafe fn page_group(page: HWND, text: &str, x: i32, y: i32, w: i32, h: i32) -> HWND {
    page_ctrl(
        page,
        w!("BUTTON"),
        text,
        WINDOW_STYLE(BS_GROUPBOX as u32),
        0,
        x,
        y,
        w,
        h,
    )
}
unsafe fn page_button(page: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    f9(button(page, text, id, x, y, w))
}
unsafe fn page_combo(
    page: HWND,
    items: &[&str],
    sel: usize,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
) -> HWND {
    f9(combo(page, items, sel, id, x, y, w))
}

unsafe fn build_options(hwnd: HWND) {
    let s = settings();
    // R15: load the saved site logins into the working copy.
    if let Ok(store) = state().store.lock() {
        let text = store
            .get_setting("sites.logins")
            .ok()
            .flatten()
            .unwrap_or_default();
        if let Ok(mut slot) = OPT_SITE_LOGINS.lock() {
            *slot = crate::dialog_logic::parse_site_logins(&text);
        }
    }
    let tab = page_ctrl(
        hwnd,
        w!("SysTabControl32"),
        "",
        WS_TABSTOP | WINDOW_STYLE(TCS_MULTILINE | TCS_OWNERDRAWFIXED),
        ID_OPT_TAB,
        1,
        0,
        414,
        46,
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
    let _ = send_msg(tab, TCM_SETCURSEL, Some(WPARAM(0)), None);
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
            15,
            46,
            OPT_PAGE_W,
            OPT_PAGE_H,
            Some(hwnd),
            None,
            Some(hinstance()),
            None,
        ) {
            let _ = SetWindowLongPtrW(page, GWLP_USERDATA, i as isize);
            pages.push(page.0 as isize);
            build_options_page(page, i, &s);
        }
    }
    if let Ok(mut slot) = OPT_PAGES.lock() {
        *slot = pages;
    }
    // OK is the default button; Help opens the manual.
    let ok = page_ctrl(
        hwnd,
        w!("BUTTON"),
        "OK",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_OPT_OK,
        264,
        477,
        70,
        22,
    );
    let _ = ok;
    page_ctrl(
        hwnd,
        w!("BUTTON"),
        "Help",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_OPT_HELP,
        341,
        477,
        72,
        22,
    );
}

unsafe fn build_options_page(page: HWND, index: usize, s: &UiSettings) {
    match index {
        0 => {
            // General: startup, clipboard, browser capture, tray, language.
            opt_register(
                F_START_WIN,
                page_check(
                    page,
                    "Launch Jubayer Download Manager on startup",
                    F_START_WIN,
                    20,
                    46,
                    340,
                ),
            );
            opt_register(
                F_CLIPBOARD,
                page_check(
                    page,
                    "Automatically start downloading of URLs placed to clipboard",
                    F_CLIPBOARD,
                    20,
                    72,
                    340,
                ),
            );
            page_group(
                page,
                "Capture downloads from the following browsers:",
                16,
                100,
                349,
                112,
            );
            page_ctrl(page, w!("STATIC"), "", WS_BORDER, 0, 28, 122, 325, 84);
            opt_register(
                F_CAP_CHROME,
                page_check(page, "Google Chrome", F_CAP_CHROME, 36, 126, 220),
            );
            opt_register(
                F_CAP_EDGE,
                page_check(page, "Microsoft Edge", F_CAP_EDGE, 36, 150, 220),
            );
            opt_register(
                F_CAP_FIREFOX,
                page_check(page, "Mozilla Firefox", F_CAP_FIREFOX, 36, 174, 220),
            );
            opt_register(
                F_SHOW_TIPS,
                page_check(
                    page,
                    "Show 'Tip of the Day' on startup",
                    F_SHOW_TIPS,
                    20,
                    224,
                    340,
                ),
            );
            opt_register(
                F_MIN_TRAY,
                page_check(
                    page,
                    "Minimize JDM to the tray icon",
                    F_MIN_TRAY,
                    20,
                    250,
                    340,
                ),
            );
            opt_register(
                F_CLOSE_TRAY,
                page_check(
                    page,
                    "Close button hides JDM to the tray",
                    F_CLOSE_TRAY,
                    20,
                    276,
                    345,
                ),
            );
            page_label(page, "Language:", 20, 314, 80);
            opt_register(
                F_LANGUAGE,
                page_combo(
                    page,
                    &["English", "বাংলা"],
                    if s.language == "বাংলা" {
                        1
                    } else {
                        0
                    },
                    F_LANGUAGE,
                    100,
                    310,
                    180,
                ),
            );
            set_check(opt_ctrl(F_START_WIN), s.start_with_windows);
            set_check(opt_ctrl(F_CLIPBOARD), s.capture_clipboard);
            set_check(opt_ctrl(F_CAP_CHROME), s.capture_chrome);
            set_check(opt_ctrl(F_CAP_EDGE), s.capture_edge);
            set_check(opt_ctrl(F_CAP_FIREFOX), s.capture_firefox);
            set_check(opt_ctrl(F_SHOW_TIPS), s.show_tips);
            set_check(opt_ctrl(F_MIN_TRAY), s.minimize_to_tray);
            set_check(opt_ctrl(F_CLOSE_TRAY), s.close_to_tray);
        }
        1 => {
            // File types
            page_label(
                page,
                "Automatically start downloading the following file types:",
                20,
                44,
                345,
            );
            opt_register(
                F_FILE_TYPES,
                page_mledit(page, &s.file_types, F_FILE_TYPES, 22, 64, 316, 96),
            );
            page_button(page, "Default", ID_OPT_DEFAULT_TYPES, 276, 166, 72);
            page_label(
                page,
                "Don't start downloading for the following file types:",
                20,
                200,
                345,
            );
            opt_register(
                F_EXCLUDED,
                page_mledit(page, &s.excluded_types, F_EXCLUDED, 22, 220, 316, 56),
            );
            page_label(page, "(separate names by spaces)", 22, 280, 300);
            page_button(page, "Default", ID_OPT_DEFAULT_EXCLUDED, 276, 244, 72);
        }
        2 => {
            // Save to: default folder + one folder per category
            page_label(
                page,
                "Default download directory (empty = Downloads\\JDM):",
                20,
                44,
                345,
            );
            opt_register(
                F_FOLDER,
                page_edit(page, &s.download_folder, F_FOLDER, 22, 64, 290),
            );
            page_button(page, "...", ID_OPT_BROWSE_FOLDER, 318, 62, 42);
            page_label(page, "Save files of each category to:", 20, 104, 345);
            let app = state();
            for (i, name) in CATEGORY_NAMES.iter().enumerate() {
                let y = 128 + i as i32 * 28;
                page_label(page, name, 22, y + 3, 88);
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
                    page_edit(page, &saved, F_CAT_FOLDER0 + i, 112, y, 200),
                );
                page_button(page, "...", ID_OPT_CAT_BROWSE0 + i, 318, y - 1, 42);
            }
            page_label(
                page,
                "(Leave a category empty to use the default directory.)",
                20,
                306,
                345,
            );
        }
        3 => {
            // Downloads: dialogs, duplicates, user-agent
            opt_register(
                F_SHOW_COMPLETE,
                page_check(
                    page,
                    "Show download complete dialog",
                    F_SHOW_COMPLETE,
                    20,
                    46,
                    340,
                ),
            );
            opt_register(
                F_CONFIRM_DEL,
                page_check(
                    page,
                    "Ask before deleting a download",
                    F_CONFIRM_DEL,
                    20,
                    72,
                    340,
                ),
            );
            page_label(page, "If a duplicate download link is added:", 20, 110, 345);
            opt_register(
                F_DUP_ACTION,
                page_combo(
                    page,
                    &[
                        "Show a dialog and ask what to do.",
                        "Download the file with a different name",
                        "Overwrite the existing file",
                        "Resume the existing download",
                    ],
                    s.duplicate_action as usize,
                    F_DUP_ACTION,
                    22,
                    130,
                    337,
                ),
            );
            page_label(
                page,
                "User-Agent for manually added downloads:",
                20,
                170,
                345,
            );
            opt_register(
                F_USER_AGENT,
                page_edit(page, &s.user_agent, F_USER_AGENT, 22, 190, 337),
            );
            page_label(page, "(Leave empty to use JDM's own value.)", 22, 218, 345);
            set_check(opt_ctrl(F_SHOW_COMPLETE), s.show_complete_dialog);
            set_check(opt_ctrl(F_CONFIRM_DEL), s.confirm_delete);
        }
        4 => {
            // Connection: max connections, speed limiter, retry
            page_group(page, "Max. connections number", 16, 44, 349, 66);
            page_label_r(page, "Default max. connection number", 30, 80, 190);
            let items: Vec<String> = (1..=jdm_core::MAX_CONNECTIONS)
                .map(|n| n.to_string())
                .collect();
            let refs: Vec<&str> = items.iter().map(String::as_str).collect();
            opt_register(
                F_CONNECTIONS,
                page_combo(
                    page,
                    &refs,
                    (s.connections as usize).saturating_sub(1),
                    F_CONNECTIONS,
                    228,
                    76,
                    120,
                ),
            );
            page_group(page, "Speed Limiter", 16, 120, 349, 86);
            page_label_r(page, "Limit the download speed to", 30, 150, 190);
            opt_register(
                F_SPEED_LIMIT,
                page_edit(
                    page,
                    &s.speed_limit_kbps.to_string(),
                    F_SPEED_LIMIT,
                    228,
                    146,
                    70,
                ),
            );
            page_label(page, "KB/sec (0 = unlimited)", 22, 176, 300);
            page_group(page, "Retry", 16, 216, 349, 100);
            page_label_r(page, "Retry count on error:", 30, 242, 190);
            opt_register(
                F_RETRY,
                page_edit(page, &s.retry_count.to_string(), F_RETRY, 228, 238, 60),
            );
            page_label_r(page, "Connection timeout (seconds):", 30, 272, 190);
            opt_register(
                F_TIMEOUT,
                page_edit(page, &s.timeout_secs.to_string(), F_TIMEOUT, 228, 268, 60),
            );
        }
        5 => {
            // Proxy / Socks
            opt_register(
                F_PROXY_NONE,
                page_radio(page, "No proxy/socks", F_PROXY_NONE, 22, 46, 300, true),
            );
            opt_register(
                F_PROXY_SYSTEM,
                page_radio(
                    page,
                    "Use system settings",
                    F_PROXY_SYSTEM,
                    22,
                    82,
                    300,
                    false,
                ),
            );
            opt_register(
                F_PROXY_MANUAL,
                page_radio(
                    page,
                    "Manual proxy/socks configuration",
                    F_PROXY_MANUAL,
                    22,
                    118,
                    300,
                    false,
                ),
            );
            set_check(opt_ctrl(F_PROXY_NONE), s.proxy_mode == 0);
            set_check(opt_ctrl(F_PROXY_SYSTEM), s.proxy_mode == 1);
            set_check(opt_ctrl(F_PROXY_MANUAL), s.proxy_mode >= 2);
            page_label(page, "Proxy server address", 22, 146, 160);
            page_label(page, "Port", 232, 146, 40);
            opt_register(
                F_PROXY_HOST,
                page_edit(page, &s.proxy_host, F_PROXY_HOST, 22, 166, 200),
            );
            opt_register(
                F_PROXY_PORT,
                page_edit(page, &s.proxy_port.to_string(), F_PROXY_PORT, 232, 166, 60),
            );
            page_label(
                page,
                "JDM uses this proxy for every download.",
                22,
                204,
                340,
            );
        }
        // R15: Sites Logins page (index 6) — host/user/password list.
        6 => {
            let page_list = page_ctrl(
                page,
                w!("LISTBOX"),
                "",
                WS_TABSTOP | WINDOW_STYLE((LBS_NOTIFY | LBS_HASSTRINGS) as u32 | WS_VSCROLL.0),
                F_SITE_LIST,
                22,
                118,
                316,
                150,
            );
            if let Ok(logins) = OPT_SITE_LOGINS.lock() {
                for l in logins.iter() {
                    let mut line = wide(&format!("{}  —  {}", l.host, l.username));
                    send_msg(
                        page_list,
                        LB_ADDSTRING,
                        None,
                        Some(LPARAM(line.as_mut_ptr() as isize)),
                    );
                }
            }
            page_label(page, "Site (host):", 22, 284, 120);
            page_edit(page, "", F_SITE_HOST, 140, 280, 198);
            page_label(page, "User name:", 22, 312, 120);
            page_edit(page, "", F_SITE_USER, 140, 308, 198);
            page_label(page, "Password:", 22, 340, 120);
            page_edit(page, "", F_SITE_PASS, 140, 336, 198);
            page_button(page, "Add", ID_OPT_SITE_ADD, 140, 368, 90);
            page_button(page, "Remove selected", ID_OPT_SITE_DEL, 240, 368, 120);
            page_label(
                page,
                "Logins are used when a site asks for a user name and password. They stay in the local settings store.",
                22,
                396,
                340,
            );
        }
        // Sounds (renumbered from 6 for the Sites Logins page).
        7 => {
            // Sounds
            page_group(page, "Select sounds for JDM events", 16, 44, 349, 100);
            opt_register(
                F_SOUNDS,
                page_check(page, "Play sounds for events", F_SOUNDS, 32, 62, 300),
            );
            opt_register(
                F_SOUND_COMPLETE,
                page_check(page, "Download complete", F_SOUND_COMPLETE, 48, 88, 300),
            );
            opt_register(
                F_SOUND_ERROR,
                page_check(page, "Download failed", F_SOUND_ERROR, 48, 112, 300),
            );
            page_label(
                page,
                "JDM plays its own short tones; no external sound files are needed.",
                22,
                166,
                345,
            );
            set_check(opt_ctrl(F_SOUNDS), s.play_sounds);
            set_check(opt_ctrl(F_SOUND_COMPLETE), s.sound_on_complete);
            set_check(opt_ctrl(F_SOUND_ERROR), s.sound_on_error);
        }
        // Appearance (renumbered from 7).
        8 => {
            // Appearance
            page_label(page, "Theme:", 22, 52, 60);
            let names = crate::settings::THEME_NAMES;
            opt_register(
                F_THEME,
                page_combo(page, &names, s.theme as usize, F_THEME, 86, 48, 240),
            );
            page_label(
                page,
                "The theme applies when you press OK. The View menu can switch it as well.",
                22,
                86,
                345,
            );
        }
        _ => {
            // Advanced
            opt_register(
                F_UPDATES,
                page_check(
                    page,
                    "Check for updates automatically",
                    F_UPDATES,
                    22,
                    50,
                    340,
                ),
            );
            opt_register(
                F_TOAST_COMPLETE,
                page_check(
                    page,
                    "Show a tray notification when a download completes",
                    F_TOAST_COMPLETE,
                    22,
                    76,
                    345,
                ),
            );
            opt_register(
                F_TOAST_ERROR,
                page_check(
                    page,
                    "Show a tray notification when a download fails",
                    F_TOAST_ERROR,
                    22,
                    102,
                    345,
                ),
            );
            page_button(
                page,
                "Reset all settings to defaults",
                ID_OPT_RESET,
                22,
                150,
                220,
            );
            page_label(
                page,
                &format!("Jubayer Download Manager v{}", jdm_core::VERSION),
                22,
                190,
                340,
            );
            set_check(opt_ctrl(F_UPDATES), s.check_updates);
            set_check(opt_ctrl(F_TOAST_COMPLETE), s.toast_on_complete);
            set_check(opt_ctrl(F_TOAST_ERROR), s.toast_on_error);
        }
    }
}

unsafe fn read_options() -> UiSettings {
    let old = settings();
    let num = |id: usize, fallback: u32| get_text(opt_ctrl(id)).parse().unwrap_or(fallback);
    let sel = |id: usize| send_msg(opt_ctrl(id), CB_GETCURSEL, None, None).0;
    let radio = |ids: &[usize]| {
        ids.iter()
            .position(|id| get_check(opt_ctrl(*id)))
            .map(|i| i as u32)
            .unwrap_or(0)
    };
    let theme = sel(F_THEME).max(0) as u32;
    UiSettings {
        start_with_windows: get_check(opt_ctrl(F_START_WIN)),
        minimize_to_tray: get_check(opt_ctrl(F_MIN_TRAY)),
        close_to_tray: get_check(opt_ctrl(F_CLOSE_TRAY)),
        confirm_delete: get_check(opt_ctrl(F_CONFIRM_DEL)),
        play_sounds: get_check(opt_ctrl(F_SOUNDS)),
        capture_clipboard: get_check(opt_ctrl(F_CLIPBOARD)),
        connections: if sel(F_CONNECTIONS) >= 0 {
            sel(F_CONNECTIONS) as u32 + 1
        } else {
            old.connections
        },
        speed_limit_kbps: num(F_SPEED_LIMIT, old.speed_limit_kbps),
        retry_count: num(F_RETRY, old.retry_count),
        timeout_secs: num(F_TIMEOUT, old.timeout_secs),
        download_folder: get_text(opt_ctrl(F_FOLDER)),
        file_types: get_text(opt_ctrl(F_FILE_TYPES)),
        excluded_types: get_text(opt_ctrl(F_EXCLUDED)),
        proxy_mode: radio(&[F_PROXY_NONE, F_PROXY_SYSTEM, F_PROXY_MANUAL]),
        proxy_host: get_text(opt_ctrl(F_PROXY_HOST)),
        proxy_port: num(F_PROXY_PORT, old.proxy_port),
        user_agent: get_text(opt_ctrl(F_USER_AGENT)),
        connection_type: old.connection_type,
        capture_chrome: get_check(opt_ctrl(F_CAP_CHROME)),
        capture_edge: get_check(opt_ctrl(F_CAP_EDGE)),
        capture_firefox: get_check(opt_ctrl(F_CAP_FIREFOX)),
        browser_prompt_done: old.browser_prompt_done,
        toast_on_complete: get_check(opt_ctrl(F_TOAST_COMPLETE)),
        toast_on_error: get_check(opt_ctrl(F_TOAST_ERROR)),
        dark_mode: Palette::theme_is_dark(theme),
        theme,
        language: if sel(F_LANGUAGE) == 1 {
            "বাংলা".into()
        } else {
            "English".into()
        },
        check_updates: get_check(opt_ctrl(F_UPDATES)),
        show_tips: get_check(opt_ctrl(F_SHOW_TIPS)),
        sound_on_complete: get_check(opt_ctrl(F_SOUND_COMPLETE)),
        sound_on_error: get_check(opt_ctrl(F_SOUND_ERROR)),
        // Fields edited by their own dialogs keep their stored values.
        hotkey_add: old.hotkey_add.clone(),
        hotkey_delete: old.hotkey_delete,
        video_capture: old.video_capture,
        video_min_mb: old.video_min_mb,
        video_formats: old.video_formats.clone(),
        timed_limit_enabled: old.timed_limit_enabled,
        timed_limit_start: old.timed_limit_start,
        timed_limit_stop: old.timed_limit_stop,
        timed_limit_kbps: old.timed_limit_kbps,
        show_complete_dialog: get_check(opt_ctrl(F_SHOW_COMPLETE)),
        duplicate_action: sel(F_DUP_ACTION).max(0) as u32,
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
    // Category folders.
    let app = state();
    if let Ok(store) = app.store.lock() {
        for (i, name) in CATEGORY_NAMES.iter().enumerate() {
            let _ = store.set_setting(
                &format!("cat.folder.{name}"),
                &get_text(opt_ctrl(F_CAT_FOLDER0 + i)),
            );
        }
    }
    apply_theme();
}

unsafe fn draw_tab(lparam: LPARAM) -> LRESULT {
    let base = lparam.0 as *const u8;
    let item_id = *(base.add(8) as *const u32) as usize;
    let state_bits = *(base.add(16) as *const u32);
    let ctl = HWND(*(base.add(24) as *const isize) as *mut _);
    let hdc = windows::Win32::Graphics::Gdi::HDC(*(base.add(32) as *const isize) as *mut _);
    let rc = *(base.add(40) as *const RECT);
    let pal = super::palette();
    let selected = state_bits & 0x0001 != 0;
    let bg = if selected { pal.surface } else { pal.bg };
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(bg)));
    let _ = FillRect(hdc, &rc, brush);
    let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
    let mut buf = [0u16; 64];
    let mut item = TCITEMW {
        mask: TCIF_TEXT,
        pszText: windows::core::PWSTR(buf.as_mut_ptr()),
        cchTextMax: 64,
        ..Default::default()
    };
    send_msg(
        ctl,
        TCM_GETITEMW,
        Some(WPARAM(item_id)),
        Some(LPARAM(&mut item as *mut _ as isize)),
    );
    let _ = SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, COLORREF(Palette::colorref(pal.text)));
    let mut rc2 = rc;
    let _ = DrawTextW(
        hdc,
        &mut buf,
        &mut rc2,
        windows::Win32::Graphics::Gdi::DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    LRESULT(1)
}

unsafe extern "system" fn options_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DRAWITEM => {
            if wparam.0 == ID_OPT_TAB {
                draw_tab(lparam)
            } else {
                super::flow::draw_button(lparam)
            }
        }
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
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
            let id = wparam.0 & 0xffff;
            match id {
                ID_OPT_SITE_ADD => {
                    // R15: append a login from the three edits.
                    let host = get_text(opt_ctrl(F_SITE_HOST));
                    let user = get_text(opt_ctrl(F_SITE_USER));
                    let pass = get_text(opt_ctrl(F_SITE_PASS));
                    let login = crate::dialog_logic::SiteLogin {
                        host: host.trim().to_string(),
                        username: user.trim().to_string(),
                        password: pass,
                    };
                    if login.host.is_empty() || login.username.is_empty() {
                        message_error(hwnd, "Sites Logins", "Site and user name are required.");
                        return LRESULT(0);
                    }
                    let list = opt_ctrl(F_SITE_LIST);
                    if let Ok(mut slot) = OPT_SITE_LOGINS.lock() {
                        slot.push(login.clone());
                        let mut line = wide(&format!("{}  —  {}", login.host, login.username));
                        send_msg(
                            list,
                            LB_ADDSTRING,
                            None,
                            Some(LPARAM(line.as_mut_ptr() as isize)),
                        );
                    }
                    set_text(opt_ctrl(F_SITE_HOST), "");
                    set_text(opt_ctrl(F_SITE_USER), "");
                    set_text(opt_ctrl(F_SITE_PASS), "");
                }
                ID_OPT_SITE_DEL => {
                    let list = opt_ctrl(F_SITE_LIST);
                    let sel = send_msg(list, LB_GETCURSEL, None, None).0;
                    if sel >= 0 {
                        let _ = send_msg(list, LB_DELETESTRING, Some(WPARAM(sel as usize)), None);
                        if let Ok(mut slot) = OPT_SITE_LOGINS.lock() {
                            slot.remove(sel as usize);
                        }
                    }
                }
                ID_OPT_OK => {
                    // R15: persist the Sites Logins working copy first.
                    if let (Ok(logins), Ok(store)) = (OPT_SITE_LOGINS.lock(), state().store.lock())
                    {
                        let text = crate::dialog_logic::site_logins_to_text(&logins);
                        let _ = store.set_setting("sites.logins", &text);
                    }
                    apply_options();
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                ID_OPT_HELP => open_help_file("jdm.html"),
                ID_OPT_BROWSE_FOLDER => {
                    let current = get_text(opt_ctrl(F_FOLDER));
                    if let Some(folder) = super::flow::browse_folder(hwnd, &current) {
                        set_text(opt_ctrl(F_FOLDER), &folder);
                    }
                }
                ID_OPT_DEFAULT_TYPES => {
                    set_text(opt_ctrl(F_FILE_TYPES), &UiSettings::default().file_types);
                }
                ID_OPT_DEFAULT_EXCLUDED => {
                    set_text(opt_ctrl(F_EXCLUDED), &UiSettings::default().excluded_types);
                }
                id if (ID_OPT_CAT_BROWSE0..ID_OPT_CAT_BROWSE0 + 6).contains(&id) => {
                    let i = id - ID_OPT_CAT_BROWSE0;
                    let current = get_text(opt_ctrl(F_CAT_FOLDER0 + i));
                    if let Some(folder) = super::flow::browse_folder(hwnd, &current) {
                        set_text(opt_ctrl(F_CAT_FOLDER0 + i), &folder);
                    }
                }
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
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            OPTIONS_HWND.store(0, Ordering::Relaxed);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            OPTIONS_HWND.store(0, Ordering::Relaxed);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Scheduler window (reference layout: queues list on the left, the
// selected entry's settings on the right; light surface, own words)
// ---------------------------------------------------------------------

/// LVM_SETITEMSTATE (LVM_FIRST + 43): imported from the bindings —
/// the old local 0x1100+43 constant sat in the wrong message range and
/// the selection call silently did nothing.
// (imported as LVM_SETITEMSTATE below)
const ID_SCHED_SAVE: usize = 2001;
const ID_SCHED_START_NOW: usize = 2002;
const ID_SCHED_STOP_NOW: usize = 2003;
const ID_SCHED_HELP: usize = 2004;
const ID_SCHED_NEW_QUEUE: usize = 2005;
const ID_SCHED_ENABLED: usize = 2010;
const ID_SCHED_START: usize = 2011;
const ID_SCHED_STOP: usize = 2012;
const ID_SCHED_PARALLEL: usize = 2014;
const ID_SCHED_SHUTDOWN: usize = 2015;
const ID_SCHED_DAY0: usize = 2020; // +0..6 Sunday..Saturday
const ID_SCHED_LIST: usize = 2030;
const ID_SCHED_TL_ENABLED: usize = 2040;
const ID_SCHED_TL_KBPS: usize = 2041;
const ID_SCHED_TL_START: usize = 2042;
const ID_SCHED_TL_STOP: usize = 2043;
static SCHED_SEL: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn show_scheduler() {
    register_dialog_class(w!("JDMSchedulerDialog"), Some(scheduler_proc));
    show_single(
        &SCHEDULER_HWND,
        w!("JDMSchedulerDialog"),
        w!("Scheduler"),
        560,
        420,
        build_scheduler,
    );
}

/// Show the controls of the selected entry (0 = main queue, 1 = limits).
unsafe fn sched_layout(hwnd: HWND) {
    let sel = SCHED_SEL.load(Ordering::Relaxed);
    let queue = if sel == 0 { SW_SHOW } else { SW_HIDE };
    for id in [
        ID_SCHED_ENABLED,
        ID_SCHED_START,
        ID_SCHED_STOP,
        ID_SCHED_PARALLEL,
        ID_SCHED_SHUTDOWN,
    ] {
        let _ = ShowWindow(dlg_item(hwnd, id), queue);
    }
    for i in 0..7 {
        let _ = ShowWindow(dlg_item(hwnd, ID_SCHED_DAY0 + i), queue);
    }
    let limits = if sel == 1 { SW_SHOW } else { SW_HIDE };
    for id in [
        ID_SCHED_TL_ENABLED,
        ID_SCHED_TL_KBPS,
        ID_SCHED_TL_START,
        ID_SCHED_TL_STOP,
    ] {
        let _ = ShowWindow(dlg_item(hwnd, id), limits);
    }
    // Static labels are tagged with the page they belong to.
    let _ = EnumChildWindows(hwnd, Some(sched_show_label), LPARAM(sel as isize));
}

unsafe extern "system" fn sched_show_label(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // Label IDs 2060..2069 belong to the queue page, 2070..2079 to the
    // limits page.
    let id = GetWindowLongPtrW(hwnd, GWLP_ID) as usize;
    let sel = lparam.0 as usize;
    let page = match id {
        2060..=2069 => 0,
        2070..=2079 => 1,
        _ => return BOOL(1),
    };
    let _ = ShowWindow(hwnd, if page == sel { SW_SHOW } else { SW_HIDE });
    BOOL(1)
}

unsafe fn build_scheduler(hwnd: HWND) {
    let s = scheduler_settings();
    let ui = settings();
    // Left column: icon, "Queues" title, list, New queue / Delete.
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        "Queues",
        WINDOW_STYLE(1), // SS_CENTER
        0,
        60,
        16,
        196,
        18,
    ));
    let list = f9(ctrl(
        hwnd,
        w!("SysListView32"),
        "",
        WINDOW_STYLE(LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER)
            | WS_TABSTOP
            | WS_BORDER,
        ID_SCHED_LIST,
        14,
        44,
        248,
        284,
    ));
    let pal = super::palette();
    send_msg(
        list,
        LVM_SETBKCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.surface) as isize)),
    );
    send_msg(
        list,
        LVM_SETTEXTBKCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.surface) as isize)),
    );
    send_msg(
        list,
        LVM_SETTEXTCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.text) as isize)),
    );
    send_msg(
        list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        None,
        Some(LPARAM(LVS_EX_FULLROWSELECT as isize)),
    );
    let mut text = wide("");
    let col = LVCOLUMNW {
        mask: LVCF_WIDTH,
        cx: 240,
        pszText: windows::core::PWSTR(text.as_mut_ptr()),
        ..Default::default()
    };
    send_msg(
        list,
        LVM_INSERTCOLUMNW,
        Some(WPARAM(0)),
        Some(LPARAM(&col as *const _ as isize)),
    );
    for (i, name) in ["Main download queue", "Download limits"]
        .iter()
        .enumerate()
    {
        let mut t = wide(name);
        let lv = LVITEMW {
            mask: LVIF_TEXT,
            iItem: i as i32,
            pszText: windows::core::PWSTR(t.as_mut_ptr()),
            ..Default::default()
        };
        send_msg(
            list,
            LVM_INSERTITEMW,
            None,
            Some(LPARAM(&lv as *const _ as isize)),
        );
    }
    let _ = send_msg(
        list,
        LVM_SETITEMSTATE,
        Some(WPARAM(0)),
        Some(LPARAM(&LVITEMW {
            stateMask: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(0x2),
            state: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(0x2),
            ..Default::default()
        } as *const _ as isize)),
    );
    f9(button(hwnd, "New queue", ID_SCHED_NEW_QUEUE, 14, 338, 100));
    let delete = f9(button(hwnd, "Delete", 2006, 120, 338, 100));
    let _ = EnableWindow(delete, false);
    // Right pane, page 0: main queue schedule.
    let page_label = |id: usize, text: &str, x: i32, y: i32, w: i32| {
        f9(ctrl(
            hwnd,
            w!("STATIC"),
            text,
            WINDOW_STYLE(0),
            id,
            x,
            y,
            w,
            18,
        ))
    };
    f9(check(
        hwnd,
        "Start the main queue automatically",
        ID_SCHED_ENABLED,
        288,
        20,
        250,
    ));
    set_check(dlg_item(hwnd, ID_SCHED_ENABLED), s.enabled);
    page_label(2060, "Start at (HH:MM, 24-hour):", 288, 54, 178);
    f9(edit(
        hwnd,
        &format_time_hhmm(s.start_minute),
        ID_SCHED_START,
        470,
        50,
        62,
    ));
    page_label(2061, "Stop at (HH:MM, empty = never):", 288, 84, 178);
    f9(edit(
        hwnd,
        &s.stop_minute.map(format_time_hhmm).unwrap_or_default(),
        ID_SCHED_STOP,
        470,
        80,
        62,
    ));
    page_label(2062, "Run on these days:", 288, 118, 200);
    for (i, day) in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        .iter()
        .enumerate()
    {
        let c = f9(check(
            hwnd,
            day,
            ID_SCHED_DAY0 + i,
            288 + (i % 4) as i32 * 60,
            142 + (i / 4) as i32 * 24,
            56,
        ));
        set_check(c, s.days_mask & (1u8 << i) != 0);
    }
    page_label(2063, "Maximum parallel downloads:", 288, 204, 200);
    f9(edit(
        hwnd,
        &s.max_parallel.to_string(),
        ID_SCHED_PARALLEL,
        470,
        200,
        60,
    ));
    f9(check(
        hwnd,
        "Shut down PC when queue finishes",
        ID_SCHED_SHUTDOWN,
        288,
        240,
        250,
    ));
    set_check(dlg_item(hwnd, ID_SCHED_SHUTDOWN), s.shutdown_after_queue);
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        "(Shutdown always asks first with a countdown that can be cancelled.)",
        WINDOW_STYLE(0),
        2064,
        300,
        264,
        234,
        36,
    ));
    // Right pane, page 1: download limits.
    f9(check(
        hwnd,
        "Limit the download speed in a time window",
        ID_SCHED_TL_ENABLED,
        288,
        20,
        250,
    ));
    set_check(dlg_item(hwnd, ID_SCHED_TL_ENABLED), ui.timed_limit_enabled);
    page_label(2070, "Download no faster than (KB/sec):", 288, 54, 178);
    f9(edit(
        hwnd,
        &ui.timed_limit_kbps.to_string(),
        ID_SCHED_TL_KBPS,
        470,
        50,
        62,
    ));
    page_label(2071, "From (HH:MM):", 288, 84, 120);
    f9(edit(
        hwnd,
        &format_time_hhmm(ui.timed_limit_start),
        ID_SCHED_TL_START,
        470,
        80,
        62,
    ));
    page_label(2072, "To (HH:MM):", 288, 114, 120);
    f9(edit(
        hwnd,
        &format_time_hhmm(ui.timed_limit_stop),
        ID_SCHED_TL_STOP,
        470,
        110,
        62,
    ));
    // Bottom buttons.
    f9(button(hwnd, "Start now", ID_SCHED_START_NOW, 284, 372, 100));
    f9(button(hwnd, "Stop", ID_SCHED_STOP_NOW, 392, 372, 70));
    f9(button(hwnd, "Help", ID_SCHED_HELP, 470, 372, 60));
    let apply = f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "Apply",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_SCHED_SAVE,
        284,
        346,
        100,
        22,
    ));
    let _ = apply;
    SCHED_SEL.store(0, Ordering::Relaxed);
    sched_layout(hwnd);
}

/// Apply the visible page; returns false (with a message shown) when
/// the input is invalid.
unsafe fn sched_apply(hwnd: HWND) -> bool {
    match SCHED_SEL.load(Ordering::Relaxed) {
        1 => {
            let start = parse_time_hhmm(&get_text(dlg_item(hwnd, ID_SCHED_TL_START)));
            let stop = parse_time_hhmm(&get_text(dlg_item(hwnd, ID_SCHED_TL_STOP)));
            if start.is_none() || stop.is_none() {
                message(
                    hwnd,
                    "Scheduler",
                    "Times must look like HH:MM (24-hour), for example 02:30.",
                );
                return false;
            }
            let enabled = get_check(dlg_item(hwnd, ID_SCHED_TL_ENABLED));
            let kbps = get_text(dlg_item(hwnd, ID_SCHED_TL_KBPS))
                .parse()
                .unwrap_or(256);
            update_settings(|s| {
                s.timed_limit_enabled = enabled;
                s.timed_limit_start = start.unwrap_or(0);
                s.timed_limit_stop = stop.unwrap_or(0);
                s.timed_limit_kbps = kbps;
            });
            true
        }
        _ => {
            let start = parse_time_hhmm(&get_text(dlg_item(hwnd, ID_SCHED_START)));
            let stop_text = get_text(dlg_item(hwnd, ID_SCHED_STOP));
            let stop = if stop_text.trim().is_empty() {
                Some(None)
            } else {
                parse_time_hhmm(&stop_text).map(Some)
            };
            let mut days = 0u8;
            for i in 0..7 {
                if get_check(dlg_item(hwnd, ID_SCHED_DAY0 + i)) {
                    days |= 1u8 << i;
                }
            }
            let enabled = get_check(dlg_item(hwnd, ID_SCHED_ENABLED));
            if start.is_none() || stop.is_none() {
                message(
                    hwnd,
                    "Scheduler",
                    "Times must look like HH:MM (24-hour), for example 02:30.",
                );
                return false;
            }
            if enabled && days == 0 {
                message(
                    hwnd,
                    "Scheduler",
                    "Pick at least one day, or turn the scheduler off.",
                );
                return false;
            }
            save_scheduler(
                SchedulerSettings {
                    enabled,
                    start_minute: start.unwrap_or(0),
                    stop_minute: stop.flatten(),
                    days_mask: days,
                    max_parallel: get_text(dlg_item(hwnd, ID_SCHED_PARALLEL))
                        .parse()
                        .unwrap_or(3),
                    shutdown_after_queue: get_check(dlg_item(hwnd, ID_SCHED_SHUTDOWN)),
                }
                .sanitized(),
            );
            true
        }
    }
}

unsafe extern "system" fn scheduler_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DRAWITEM => super::flow::draw_button(lparam),
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let _ = DrawIconEx(hdc, 26, 12, super::app_icon(), 32, 32, 0, None, DI_NORMAL);
            let pen = CreatePen(PS_SOLID, 1, COLORREF(0xADADAD));
            let old = SelectObject(hdc, pen);
            let _ = MoveToEx(hdc, 272, 12, None);
            let _ = LineTo(hdc, 272, 364);
            let _ = SelectObject(hdc, old);
            let _ = DeleteObject(pen);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            ctl_color(msg, wparam, lparam)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
            if hdr.idFrom == ID_SCHED_LIST {
                let list = dlg_item(hwnd, ID_SCHED_LIST);
                let sel = send_msg(
                    list,
                    LVM_GETNEXTITEM,
                    Some(WPARAM(u32::MAX as usize)),
                    Some(LPARAM(LVNI_SELECTED as isize)),
                )
                .0 as usize;
                if sel != u32::MAX as usize {
                    SCHED_SEL.store(sel, Ordering::Relaxed);
                    sched_layout(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_SCHED_SAVE => {
                    sched_apply(hwnd);
                }
                ID_SCHED_START_NOW => {
                    let _ = sched_apply(hwnd);
                    super::on_command(MAIN_HWND(), super::ID_RESUME_ALL);
                }
                ID_SCHED_STOP_NOW => super::on_command(MAIN_HWND(), super::ID_STOP_QUEUE),
                ID_SCHED_HELP => open_help_file("scheduler.html"),
                ID_SCHED_NEW_QUEUE => super::on_command(MAIN_HWND(), super::ID_NEW_QUEUE),
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            SCHEDULER_HWND.store(0, Ordering::Relaxed);
            if msg == WM_CLOSE {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Registration and About dialogs (reference layout; light surface,
// system UI font, our own words)
// ---------------------------------------------------------------------

const ID_REG_OK: usize = 3001;
const ID_REG_CLOSE: usize = 3002;
const ID_REG_FIRST: usize = 3010;
const ID_REG_LAST: usize = 3011;
const ID_REG_EMAIL: usize = 3012;
const ID_REG_SERIAL: usize = 3013;
const ID_REG_HOW: usize = 3015;
const ID_REG_WHAT: usize = 3016;
static ABOUT_TITLE_FONT: AtomicUsize = AtomicUsize::new(0);

/// Larger bold font for the About title (system UI font, bold, 15pt).
unsafe fn about_title_font() -> HFONT {
    let raw = ABOUT_TITLE_FONT.load(Ordering::Relaxed);
    if raw != 0 {
        return HFONT(raw as *mut _);
    }
    let mut lf = LOGFONTW::default();
    let got = GetObjectW(
        super::ui_font(),
        std::mem::size_of::<LOGFONTW>() as i32,
        Some(&mut lf as *mut _ as *mut core::ffi::c_void),
    );
    if got == 0 {
        lf = LOGFONTW {
            lfHeight: -20,
            lfWeight: FW_BOLD.0 as i32,
            lfCharSet: DEFAULT_CHARSET,
            ..Default::default()
        };
        let face: Vec<u16> = "Segoe UI".encode_utf16().collect();
        for (i, c) in face.iter().enumerate() {
            lf.lfFaceName[i] = *c;
        }
    } else {
        lf.lfHeight = -20;
        lf.lfWeight = FW_BOLD.0 as i32;
    }
    let font = CreateFontIndirectW(&lf);
    ABOUT_TITLE_FONT.store(font.0 as usize, Ordering::Relaxed);
    font
}

/// Light-dialog colour handling: edits/lists keep their own colours,
/// links are blue, everything else is black on the dialog face.
unsafe fn light_color(
    _hwnd: HWND,
    _msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    links: &[usize],
) -> LRESULT {
    let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
    let child = HWND(lparam.0 as *mut _);
    let id = GetWindowLongPtrW(child, GWLP_ID) as usize;
    let pal = super::palette();
    let _ = SetBkMode(hdc, TRANSPARENT);
    SetTextColor(
        hdc,
        COLORREF(if links.contains(&id) {
            0x0000FF
        } else {
            Palette::colorref(pal.text)
        }),
    );
    let brush = CreateSolidBrush(COLORREF(Palette::colorref(pal.surface)));
    LRESULT(brush.0 as isize)
}

unsafe fn open_url(url: &str) {
    let w = wide(url);
    let _ = ShellExecuteW(
        MAIN_HWND(),
        w!("open"),
        PCWSTR(w.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
}

/// The licensing design document of the project (how serials work).
const LICENSING_DOC_URL: &str = "https://github.com/jubayerhossaingalaxy/jdm-download-manager/blob/main/docs/jdm-licensing-design.md";

unsafe fn registration_status_text() -> String {
    let app = state();
    let name = app.store.lock().ok().and_then(|store| {
        let first = store.get_setting("reg.first_name").ok().flatten()?;
        let last = store
            .get_setting("reg.last_name")
            .ok()
            .flatten()
            .unwrap_or_default();
        let email = store
            .get_setting("reg.email")
            .ok()
            .flatten()
            .unwrap_or_default();
        Some(if email.is_empty() {
            format!("{first} {last}").trim().to_string()
        } else {
            format!("{} {}\n{email}", first.trim(), last.trim())
        })
    });
    match name {
        Some(n) if !n.is_empty() => n,
        _ => "Unregistered version".to_string(),
    }
}

pub unsafe fn show_registration() {
    register_dialog_class(w!("JDMRegistrationDialog"), Some(registration_proc));
    show_single(
        &REGISTRATION_HWND,
        w!("JDMRegistrationDialog"),
        w!("Jubayer Download Manager Registration"),
        373,
        247,
        build_registration,
    );
}

unsafe fn build_registration(hwnd: HWND) {
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        "Enter your registration details in the fields below and press OK.",
        WINDOW_STYLE(1), // SS_CENTER
        0,
        20,
        14,
        317,
        32,
    ));
    let app = state();
    let saved = |key: &str| {
        app.store
            .lock()
            .ok()
            .and_then(|store| store.get_setting(key).ok().flatten())
            .unwrap_or_default()
    };
    let rows = [
        ("First Name", ID_REG_FIRST, saved("reg.first_name")),
        ("Last name", ID_REG_LAST, saved("reg.last_name")),
        ("Email", ID_REG_EMAIL, saved("reg.email")),
        ("Serial number", ID_REG_SERIAL, String::new()),
    ];
    for (i, (text, id, value)) in rows.iter().enumerate() {
        let y = 72 + i as i32 * 25;
        f9(ctrl(
            hwnd,
            w!("STATIC"),
            text,
            WINDOW_STYLE(2), // SS_RIGHT
            0,
            40,
            y + 3,
            82,
            18,
        ));
        f9(ctrl(
            hwnd,
            w!("EDIT"),
            value,
            WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            *id,
            130,
            y,
            219,
            22,
        ));
    }
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        "What is a serial number?",
        WINDOW_STYLE(2), // SS_RIGHT
        ID_REG_WHAT,
        150,
        168,
        199,
        16,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "OK",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_REG_OK,
        14,
        194,
        99,
        21,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "How to License",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_REG_HOW,
        122,
        194,
        127,
        21,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "Cancel",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_REG_CLOSE,
        258,
        194,
        97,
        21,
    ));
}

unsafe extern "system" fn registration_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DRAWITEM => super::flow::draw_button(lparam),
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let brush = CreateSolidBrush(COLORREF(0xADADAD));
            let _ = FrameRect(
                hdc,
                &RECT {
                    left: 28,
                    top: 56,
                    right: 344,
                    bottom: 184,
                },
                brush,
            );
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => light_color(hwnd, msg, wparam, lparam, &[ID_REG_WHAT]),
        WM_LBUTTONUP => {
            // Clicking the "What is a serial number?" link opens the
            // licensing document.
            let link = dlg_item(hwnd, ID_REG_WHAT);
            let mut rc = RECT::default();
            let _ = GetWindowRect(link, &mut rc);
            let mut pt = POINT {
                x: (lparam.0 & 0xffff) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
            };
            let _ = ClientToScreen(hwnd, &mut pt);
            if pt.x >= rc.left && pt.x <= rc.right && pt.y >= rc.top && pt.y <= rc.bottom {
                open_url(LICENSING_DOC_URL);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_REG_OK => {
                    let form = RegistrationForm {
                        first_name: get_text(dlg_item(hwnd, ID_REG_FIRST)),
                        last_name: get_text(dlg_item(hwnd, ID_REG_LAST)),
                        email: get_text(dlg_item(hwnd, ID_REG_EMAIL)),
                        serial: get_text(dlg_item(hwnd, ID_REG_SERIAL)),
                    };
                    let problems = form.validate();
                    if !problems.is_empty() {
                        // R7 (BUG-FN-15): validation failures get the
                        // error icon.
                        message_error(hwnd, "Registration", &problems.join("\n"));
                        return LRESULT(0);
                    }
                    // R7 (BUG-FN-12): verify with JDM's own licensing
                    // algorithm when the app was built with the secret
                    // in the environment (compile-time; never committed
                    // to the repo and never printed). Without the
                    // secret this build keeps the honest format-only
                    // check and says so.
                    let secret: Option<&'static str> = option_env!("JDM_LICENSE_SECRET");
                    let verified: Result<Option<String>, String> = match secret {
                        Some(secret) => {
                            let registration = jdm_license::Registration {
                                first_name: form.first_name.trim().to_string(),
                                last_name: form.last_name.trim().to_string(),
                                email: form.email.trim().to_string(),
                            };
                            let now = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0);
                            match jdm_license::verify_serial(
                                secret.as_bytes(),
                                &registration,
                                form.serial.trim(),
                                now,
                            ) {
                                Ok(info) => {
                                    let detail = match info.expiry_unix {
                                        Some(unix) => format!(
                                            "Edition: {:?}. The key expires on {} (UTC).",
                                            info.edition,
                                            jdm_core::format_unix_dt(unix)
                                        ),
                                        None => format!("Edition: {:?}. No expiry.", info.edition),
                                    };
                                    Ok(Some(detail))
                                }
                                Err(e) => Err(match e {
                                    jdm_license::LicenseError::MalformedSerial => {
                                        "The serial key is malformed.".to_string()
                                    }
                                    jdm_license::LicenseError::SerialMismatch => {
                                        "This serial key does not match this name and email. Check for typos.".to_string()
                                    }
                                    jdm_license::LicenseError::UnsupportedVersion => {
                                        "This serial key version is not supported by this build.".to_string()
                                    }
                                    jdm_license::LicenseError::Expired { .. } => {
                                        "This serial key has expired.".to_string()
                                    }
                                    _ => "The registration data is not valid.".to_string(),
                                }),
                            }
                        }
                        None => Ok(None),
                    };
                    let detail = match verified {
                        Ok(detail) => detail,
                        Err(text) => {
                            message_error(MAIN_HWND(), "Registration", &text);
                            return LRESULT(0);
                        }
                    };
                    let app = state();
                    if let Ok(store) = app.store.lock() {
                        let _ = store.set_setting("reg.first_name", form.first_name.trim());
                        let _ = store.set_setting("reg.last_name", form.last_name.trim());
                        let _ = store.set_setting("reg.email", form.email.trim());
                        // Fingerprint only — never the serial itself.
                        let _ =
                            store.set_setting("reg.serial_fingerprint", &form.serial_fingerprint());
                        let _ = store
                            .set_setting("reg.verified", if detail.is_some() { "1" } else { "0" });
                    }
                    set_text(dlg_item(hwnd, ID_REG_SERIAL), "");
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    // R6 (BUG-UI-07): the dialog is destroyed by the
                    // WM_CLOSE above — parent the box to the main
                    // window, not to the dead handle.
                    let text = match detail {
                        Some(detail) => format!(
                            "Thank you for registering Jubayer Download Manager.\n\n{detail}"
                        ),
                        None => "Thank you for registering Jubayer Download Manager.\n\nThis build checks the key format only; it was built without the verification secret (JDM_LICENSE_SECRET), so the key could not be checked against JDM's own licensing algorithm.".to_string(),
                    };
                    message(MAIN_HWND(), "Registration", &text);
                }
                ID_REG_HOW => open_url(LICENSING_DOC_URL),
                ID_REG_CLOSE => {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            REGISTRATION_HWND.store(0, Ordering::Relaxed);
            if msg == WM_CLOSE {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Quick Update dialog (own words): points at the project's releases
// page; JDM has no update server of its own.
// ---------------------------------------------------------------------

const ID_QUICK_GO: usize = 6001;
const ID_QUICK_CANCEL: usize = 6002;
static QUICK_HWND: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn show_quick_update() {
    register_dialog_class(w!("JDMQuickUpdate"), Some(quick_proc));
    show_single(
        &QUICK_HWND,
        w!("JDMQuickUpdate"),
        w!("JDM Quick Update"),
        340,
        150,
        build_quick_update,
    );
}

unsafe fn build_quick_update(hwnd: HWND) {
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        "JDM publishes new versions on the project's releases page. Press Update to open that page in your browser, then download and install the newest version.",
        WINDOW_STYLE(0),
        0,
        16,
        12,
        300,
        52,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "Update",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_QUICK_GO,
        16,
        74,
        90,
        22,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "Cancel",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_QUICK_CANCEL,
        116,
        74,
        90,
        22,
    ));
}

unsafe extern "system" fn quick_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DRAWITEM => super::flow::draw_button(lparam),
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
        WM_CTLCOLORSTATIC => light_color(hwnd, msg, wparam, lparam, &[]),
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_QUICK_GO => {
                    open_url(&format!("{HOMEPAGE_URL}/releases"));
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                ID_QUICK_CANCEL => {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            QUICK_HWND.store(0, Ordering::Relaxed);
            if msg == WM_CLOSE {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// About dialog
// ---------------------------------------------------------------------

const ID_ABOUT_CLOSE: usize = 4001;
const ID_ABOUT_REG: usize = 4002;
const ID_ABOUT_CHECK: usize = 4003;
const ID_ABOUT_LICENSED: usize = 4004;
const ID_ABOUT_NOTICE: usize = 4005;
const ID_ABOUT_HOME: usize = 4006;
const ID_ABOUT_SUPPORT: usize = 4007;
const ID_ABOUT_HOW: usize = 4008;
const ID_ABOUT_TITLE: usize = 4009;

pub unsafe fn show_about() {
    register_dialog_class(w!("JDMAboutDialog"), Some(about_proc));
    show_single(
        &ABOUT_HWND,
        w!("JDMAboutDialog"),
        w!("About Jubayer Download Manager"),
        390,
        441,
        build_about,
    );
}

unsafe fn build_about(hwnd: HWND) {
    let title = f9(ctrl(
        hwnd,
        w!("STATIC"),
        "Jubayer Download Manager",
        WINDOW_STYLE(1), // SS_CENTER
        ID_ABOUT_TITLE,
        76,
        10,
        300,
        32,
    ));
    let _ = send_msg(
        title,
        WM_SETFONT,
        Some(WPARAM(about_title_font().0 as usize)),
        Some(LPARAM(1)),
    );
    let registered = registration_status_text() != "Unregistered version";
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        &format!(
            "Version: {}{}",
            jdm_core::VERSION,
            if registered { "" } else { " Trial" }
        ),
        WINDOW_STYLE(1),
        0,
        90,
        44,
        264,
        18,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "Check for Update",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_ABOUT_CHECK,
        132,
        74,
        147,
        22,
    ));
    f9(label(hwnd, "This product is licensed to:", 28, 104, 300));
    let licensed = f9(ctrl(
        hwnd,
        w!("EDIT"),
        &registration_status_text(),
        WS_BORDER | WINDOW_STYLE(ES_MULTILINE as u32 | ES_READONLY as u32),
        ID_ABOUT_LICENSED,
        13,
        122,
        348,
        74,
    ));
    let _ = licensed;
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "How to License",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_ABOUT_HOW,
        178,
        204,
        94,
        22,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "Registration",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_ABOUT_REG,
        273,
        204,
        100,
        22,
    ));
    f9(ctrl(
        hwnd,
        w!("EDIT"),
        "This program is protected by copyright law and international treaties. \
Copying or distributing it, or any part of it, without permission may lead to \
civil and criminal penalties, and offenders will be prosecuted to the maximum \
extent allowed by law.",
        WS_BORDER
            | WS_VSCROLL
            | WINDOW_STYLE(ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32),
        ID_ABOUT_NOTICE,
        13,
        234,
        348,
        76,
    ));
    f9(label(hwnd, "Home Site:", 13, 320, 120));
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        HOMEPAGE_URL,
        WINDOW_STYLE(0),
        ID_ABOUT_HOME,
        140,
        320,
        221,
        16,
    ));
    f9(label(hwnd, "Support Team:", 13, 340, 120));
    f9(ctrl(
        hwnd,
        w!("STATIC"),
        &format!("{HOMEPAGE_URL}/issues"),
        WINDOW_STYLE(0),
        ID_ABOUT_SUPPORT,
        140,
        340,
        221,
        16,
    ));
    f9(label(
        hwnd,
        "Copyright \u{00a9} 2026 jubayerhossaingalaxy. All rights reserved.",
        13,
        362,
        340,
    ));
    f9(ctrl(
        hwnd,
        w!("BUTTON"),
        "Close",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_ABOUT_CLOSE,
        147,
        384,
        80,
        22,
    ));
}

unsafe extern "system" fn about_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DRAWITEM => super::flow::draw_button(lparam),
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let _ = DrawIconEx(hdc, 20, 12, super::app_icon(), 48, 48, 0, None, DI_NORMAL);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => light_color(
            hwnd,
            msg,
            wparam,
            lparam,
            &[ID_ABOUT_HOME, ID_ABOUT_SUPPORT],
        ),
        WM_LBUTTONUP => {
            let mut pt = POINT {
                x: (lparam.0 & 0xffff) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
            };
            let _ = ClientToScreen(hwnd, &mut pt);
            for (id, url) in [(ID_ABOUT_HOME, HOMEPAGE_URL), (ID_ABOUT_SUPPORT, "issues")] {
                let mut rc = RECT::default();
                let _ = GetWindowRect(dlg_item(hwnd, id), &mut rc);
                if pt.x >= rc.left && pt.x <= rc.right && pt.y >= rc.top && pt.y <= rc.bottom {
                    if url == "issues" {
                        open_url(&format!("{HOMEPAGE_URL}/issues"));
                    } else {
                        open_url(url);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_ABOUT_CLOSE => {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                ID_ABOUT_REG => show_registration(),
                ID_ABOUT_CHECK => show_quick_update(),
                ID_ABOUT_HOW => open_url(LICENSING_DOC_URL),
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            ABOUT_HWND.store(0, Ordering::Relaxed);
            if msg == WM_CLOSE {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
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
    PROG_DETAILS.store(true, Ordering::Relaxed);
    PROG_TAB.store(0, Ordering::Relaxed);
    show_single(
        &PROGRESS_HWND,
        w!("JDMProgressDialog"),
        w!("Download status"),
        543,
        445,
        build_progress,
    );
}

/// Show only the controls of the selected tab page; tab 0 also honours
/// the details toggle. Returns the client height wanted.
unsafe fn prog_layout(hwnd: HWND) -> i32 {
    let tab = PROG_TAB.load(Ordering::Relaxed);
    let details = PROG_DETAILS.load(Ordering::Relaxed);
    let page0 = if tab == 0 { SW_SHOW } else { SW_HIDE };
    for id in [
        ID_PROG_INFO,
        ID_PROG_BAR,
        ID_PROG_PAUSE,
        ID_PROG_CANCEL,
        ID_PROG_HIDE,
    ] {
        let _ = ShowWindow(dlg_item(hwnd, id), page0);
    }
    let extra = if tab == 0 && details {
        SW_SHOW
    } else {
        SW_HIDE
    };
    for id in [ID_PROG_CAPTION, ID_PROG_SEG, ID_PROG_LIST] {
        let _ = ShowWindow(dlg_item(hwnd, id), extra);
    }
    for (ids, show) in [
        ([ID_PROG_LIMIT_CHK, ID_PROG_LIMIT_EDIT], tab == 1),
        ([ID_PROG_OPEN_CHK, ID_PROG_FOLDER_CHK], tab == 2),
    ] {
        for id in ids {
            let _ = ShowWindow(dlg_item(hwnd, id), if show { SW_SHOW } else { SW_HIDE });
        }
    }
    set_text(
        dlg_item(hwnd, ID_PROG_HIDE),
        if details {
            "<< Hide details"
        } else {
            ">> Show details"
        },
    );
    if tab == 0 && details {
        406
    } else {
        233
    }
}

/// Resize a top-level window so its client area is w x h.
unsafe fn resize_client(hwnd: HWND, w: i32, h: i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
    let _ = AdjustWindowRectEx(&mut rc, WINDOW_STYLE(style), false, WINDOW_EX_STYLE(0));
    let _ = SetWindowPos(
        hwnd,
        HWND::default(),
        0,
        0,
        rc.right - rc.left,
        rc.bottom - rc.top,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

/// Pad a label column with spaces like the reference info box.
fn pad(label: &str, width: usize) -> String {
    let mut s = label.to_string();
    while s.chars().count() < width {
        s.push(' ');
    }
    s
}

unsafe fn build_progress(hwnd: HWND) {
    let tab = ctrl(
        hwnd,
        w!("SysTabControl32"),
        "",
        WS_TABSTOP,
        ID_PROG_TAB,
        7,
        3,
        513,
        27,
    );
    let _ = windows::Win32::UI::Controls::SetWindowTheme(tab, w!("Explorer"), PCWSTR::null());
    for name in ["Download status", "Speed Limiter", "Options on completion"] {
        let mut text = wide(name);
        let item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: windows::core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        let count = send_msg(tab, TCM_GETITEMCOUNT, None, None).0;
        send_msg(
            tab,
            TCM_INSERTITEMW,
            Some(WPARAM(count as usize)),
            Some(LPARAM(&item as *const _ as isize)),
        );
    }
    let _ = send_msg(tab, TCM_SETCURSEL, Some(WPARAM(0)), None);
    // Info box: read-only multi-line edit without a border; the dialog
    // paints the 1px frame (white in dark mode) in WM_PAINT.
    ctrl(
        hwnd,
        w!("EDIT"),
        "",
        WINDOW_STYLE(ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32),
        ID_PROG_INFO,
        12,
        34,
        503,
        138,
    );
    ctrl(
        hwnd,
        w!("JDMProgressBar"),
        "",
        WINDOW_STYLE(0),
        ID_PROG_BAR,
        11,
        180,
        505,
        13,
    );
    ctrl(
        hwnd,
        w!("BUTTON"),
        "<< Hide details",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_PROG_HIDE,
        23,
        205,
        137,
        22,
    );
    ctrl(
        hwnd,
        w!("BUTTON"),
        "Pause",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_PROG_PAUSE,
        298,
        205,
        81,
        22,
    );
    ctrl(
        hwnd,
        w!("BUTTON"),
        "Cancel",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_PROG_CANCEL,
        406,
        205,
        86,
        22,
    );
    ctrl(
        hwnd,
        w!("STATIC"),
        "Start positions and download progress by connections",
        WINDOW_STYLE(2), // SS_RIGHT (R6 BUG-UI-02: 1 is SS_CENTER)
        ID_PROG_CAPTION,
        11,
        231,
        505,
        16,
    );
    ctrl(
        hwnd,
        w!("JDMSegmentGrid"),
        "",
        WINDOW_STYLE(0),
        ID_PROG_SEG,
        11,
        249,
        505,
        12,
    );
    let list = ctrl(
        hwnd,
        w!("SysListView32"),
        "",
        WINDOW_STYLE(LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS) | WS_TABSTOP | WS_BORDER,
        ID_PROG_LIST,
        11,
        273,
        505,
        128,
    );
    let pal = super::palette();
    send_msg(
        list,
        LVM_SETBKCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.surface) as isize)),
    );
    send_msg(
        list,
        LVM_SETTEXTBKCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.surface) as isize)),
    );
    send_msg(
        list,
        LVM_SETTEXTCOLOR,
        None,
        Some(LPARAM(Palette::colorref(pal.text) as isize)),
    );
    send_msg(
        list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        None,
        Some(LPARAM(LVS_EX_FULLROWSELECT as isize)),
    );
    for (i, (title, width)) in [("N.", 40), ("Downloaded", 110), ("Info", 345)]
        .iter()
        .enumerate()
    {
        let mut text = wide(title);
        let col = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: *width,
            pszText: windows::core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        send_msg(
            list,
            LVM_INSERTCOLUMNW,
            Some(WPARAM(i)),
            Some(LPARAM(&col as *const _ as isize)),
        );
    }
    // Speed Limiter page.
    check(
        hwnd,
        "Limit the download speed to",
        ID_PROG_LIMIT_CHK,
        30,
        50,
        220,
    );
    edit(
        hwnd,
        &settings().speed_limit_kbps.to_string(),
        ID_PROG_LIMIT_EDIT,
        260,
        48,
        90,
    );
    label(
        hwnd,
        "KB/sec (0 = unlimited). Applies the next time this download is resumed.",
        30,
        80,
        470,
    );
    // Options on completion page. R7 (BUG-FN-10): the checkboxes are
    // wired — state persists per download; on completion the app
    // opens the file and/or folder (open_on_completion).
    let id = PROGRESS_ID.load(Ordering::Relaxed);
    let (open_file_saved, open_folder_saved) = {
        let app = state();
        let read = |key: String| -> bool {
            app.store
                .lock()
                .ok()
                .and_then(|s| s.get_setting(&key).ok().flatten())
                .as_deref()
                == Some("1")
        };
        (
            read(format!("dl.openfile.{id}")),
            read(format!("dl.openfolder.{id}")),
        )
    };
    check(
        hwnd,
        "Open the file when the download is complete",
        ID_PROG_OPEN_CHK,
        30,
        50,
        440,
    );
    check(
        hwnd,
        "Open the folder with the file when the download is complete",
        ID_PROG_FOLDER_CHK,
        30,
        76,
        470,
    );
    set_check(dlg_item(hwnd, ID_PROG_OPEN_CHK), open_file_saved);
    set_check(dlg_item(hwnd, ID_PROG_FOLDER_CHK), open_folder_saved);
    SetTimer(hwnd, PROG_TIMER, 500, None);
    let want = prog_layout(hwnd);
    resize_client(hwnd, 527, want);
    refresh_progress(hwnd);
}

unsafe fn refresh_progress(hwnd: HWND) {
    let id = PROGRESS_ID.load(Ordering::Relaxed);
    let Some((item, live)) = download_snapshot(id) else {
        // R6 (BUG-FN-17): the download was removed while the dialog
        // is open — close it instead of freezing on stale data.
        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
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
    let pct = match total {
        Some(t) if t > 0 => downloaded as f64 / t as f64 * 100.0,
        _ => 0.0,
    };
    let shown_status = if st == jdm_core::DownloadStatus::Complete {
        "Complete".to_string()
    } else if status == "Downloading" {
        "Receiving data...".to_string()
    } else {
        status.clone()
    };
    let eta = match total {
        Some(t) if t > downloaded && speed > 0.0 => format_eta(t - downloaded, speed),
        Some(_) => "0 sec".to_string(),
        None => "unknown".to_string(),
    };
    // Label column padded to 18 characters like the reference box.
    let info = format!(
        "{}\r\n{}{}\r\n\r\n{}{}\r\n{}{} ( {:.2} % )\r\n{}{}\r\n{}{}\r\n{}{}",
        item.url,
        pad("Status", 18),
        shown_status,
        pad("File size", 18),
        total.map(format_size).unwrap_or_else(|| "unknown".into()),
        pad("Downloaded", 18),
        format_size(downloaded),
        pct,
        pad("Transfer rate", 18),
        format_speed(speed),
        pad("Time left", 18),
        eta,
        pad("Resume capability", 18),
        if item.resumable { "Yes" } else { "No" },
    );
    set_text(dlg_item(hwnd, ID_PROG_INFO), &info);
    let title = wide(&format!("{pct:.0}% {}", item.file_name));
    let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
    let running = status == "Downloading" || status == "Probing";
    set_text(
        dlg_item(hwnd, ID_PROG_PAUSE),
        if running { "Pause" } else { "Resume" },
    );
    let _ = InvalidateRect(dlg_item(hwnd, ID_PROG_BAR), None, false);
    let _ = InvalidateRect(dlg_item(hwnd, ID_PROG_SEG), None, false);
    let _ = InvalidateRect(hwnd, None, false);
    // Connections list: one row per segment.
    let list = dlg_item(hwnd, ID_PROG_LIST);
    if PROG_TAB.load(Ordering::Relaxed) == 0 && PROG_DETAILS.load(Ordering::Relaxed) {
        let _ = send_msg(list, LVM_DELETEALLITEMS, None, None);
        let segments: Vec<(u64, u64, u64)> = live
            .as_ref()
            .map(|l| l.segments.clone())
            .unwrap_or_default();
        for (i, (a, b, done)) in segments.iter().enumerate() {
            let len = b - a + 1;
            let info = if *done >= len {
                "Downloaded"
            } else if *done == 0 {
                "Connecting..."
            } else {
                "Receiving data..."
            };
            let cells = [(i + 1).to_string(), format_size(*done), info.to_string()];
            let mut first = wide(&cells[0]);
            let lv = LVITEMW {
                mask: LVIF_TEXT,
                iItem: i as i32,
                iSubItem: 0,
                pszText: windows::core::PWSTR(first.as_mut_ptr()),
                ..Default::default()
            };
            send_msg(
                list,
                LVM_INSERTITEMW,
                None,
                Some(LPARAM(&lv as *const _ as isize)),
            );
            for (col, cell) in cells.iter().enumerate().skip(1) {
                let mut text = wide(cell);
                let sub = LVITEMW {
                    iItem: i as i32,
                    iSubItem: col as i32,
                    pszText: windows::core::PWSTR(text.as_mut_ptr()),
                    ..Default::default()
                };
                send_msg(
                    list,
                    LVM_SETITEMTEXTW,
                    Some(WPARAM(i)),
                    Some(LPARAM(&sub as *const _ as isize)),
                );
            }
        }
    }
}

unsafe extern "system" fn progress_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        // Owner 2026-12-30: every popup flat dark/light, no white.
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            ctl_color(msg, wparam, lparam)
        }
        WM_DRAWITEM => super::flow::draw_button(lparam),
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
                ID_PROG_OPEN_CHK | ID_PROG_FOLDER_CHK => {
                    // R7 (BUG-FN-10): persist per-download completion
                    // options as they are ticked.
                    let cmd = wparam.0 & 0xffff;
                    let on = get_check(dlg_item(hwnd, cmd)) as i32;
                    let key = if cmd == ID_PROG_OPEN_CHK {
                        format!("dl.openfile.{id}")
                    } else {
                        format!("dl.openfolder.{id}")
                    };
                    let app = state();
                    let saved = app
                        .store
                        .lock()
                        .map(|store| store.set_setting(&key, &on.to_string()).is_ok());
                    let _ = saved;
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
                ID_PROG_HIDE => {
                    let v = !PROG_DETAILS.load(Ordering::Relaxed);
                    PROG_DETAILS.store(v, Ordering::Relaxed);
                    let want = prog_layout(hwnd);
                    resize_client(hwnd, 527, want);
                }
                _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
            }
            LRESULT(0)
        }
        WM_NOTIFY => {
            let hdr = &*(lparam.0 as *const NMHDR);
            if hdr.idFrom == ID_PROG_TAB && hdr.code == TCN_SELCHANGE {
                let tab = dlg_item(hwnd, ID_PROG_TAB);
                let sel = send_msg(tab, TCM_GETCURSEL, None, None).0 as usize;
                // Leaving the limiter page applies its value.
                // R7 (BUG-FN-10): unchecking the limit now also works
                // (0 KB/s = unlimited) instead of being ignored.
                if PROG_TAB.load(Ordering::Relaxed) == 1 {
                    let on = get_check(dlg_item(hwnd, ID_PROG_LIMIT_CHK));
                    if on {
                        let kbps: u32 = get_text(dlg_item(hwnd, ID_PROG_LIMIT_EDIT))
                            .parse()
                            .unwrap_or(0);
                        super::update_settings(|s| s.speed_limit_kbps = kbps);
                    } else {
                        super::update_settings(|s| s.speed_limit_kbps = 0);
                    }
                }
                PROG_TAB.store(sel, Ordering::Relaxed);
                let want = prog_layout(hwnd);
                resize_client(hwnd, 527, want);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            // Frame around the info box (this dialog stays light).
            let rgb = 0x7A7A7A_u32;
            let brush =
                CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(rgb)));
            let _ = FrameRect(
                hdc,
                &RECT {
                    left: 11,
                    top: 33,
                    right: 516,
                    bottom: 173,
                },
                brush,
            );
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0));
            let _ = EndPaint(hwnd, &ps);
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
            // The bar sits on the light dialog surface (R-D4).
            target.Clear(Some(&color(0xF0F0F0)));
            let track = target.CreateSolidColorBrush(&color(PROG_TRACK), None)?;
            let fill = target.CreateSolidColorBrush(&color(PROG_FILL), None)?;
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
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let track = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
        PROG_TRACK,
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
        PROG_FILL,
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
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let track = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
                SEG_TRACK,
            )));
            let _ = FillRect(hdc, &rect, track);
            let fill = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
                SEG_FILL,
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
                // Horizontal fill: the downloaded part of the segment
                // grows from the left edge of its cell.
                let fw = ((cw as f32) * frac) as i32;
                if fw > 0 {
                    let fr = RECT {
                        left: x,
                        top: gap,
                        right: x + fw,
                        bottom: rect.bottom - gap,
                    };
                    let _ = FillRect(hdc, &fr, fill);
                }
            }
            let edge = CreateSolidBrush(windows::Win32::Foundation::COLORREF(Palette::colorref(
                SEG_EDGE,
            )));
            let _ = FrameRect(
                hdc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: rect.right,
                    bottom: rect.bottom,
                },
                edge,
            );
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(edge.0));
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
/// R5 (BUG-FN-29): true while any modal loop (MessageBox, flow modal
/// dialogs, generic dialogs) is pumping messages, so the 500 ms timer
/// work never re-enters under an open dialog.
static MODAL_OPEN: AtomicBool = AtomicBool::new(false);

/// True while a modal message loop is pumping (R5).
pub fn modal_open() -> bool {
    MODAL_OPEN.load(Ordering::Relaxed)
}

/// RAII-free guard helpers for modal loops (R5).
pub(crate) fn modal_enter() {
    MODAL_OPEN.store(true, Ordering::Relaxed);
}
pub(crate) fn modal_leave() {
    MODAL_OPEN.store(false, Ordering::Relaxed);
}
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
        let style = BS_OWNERDRAW;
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
        WM_DRAWITEM => super::flow::draw_button(lparam),
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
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
// Video format picker: resolution / size / bitrate / audio-video list
// sent by the browser extension (YouTube player response, HLS, DASH).
// ---------------------------------------------------------------------

const ID_VF_LIST: usize = 7300;
const ID_VF_DOWNLOAD: usize = 7301;
const ID_VF_CANCEL: usize = 7302;
static VF_RESULT: Mutex<Option<Option<usize>>> = Mutex::new(None);

/// Modal format list. Returns the chosen index, or None on cancel.
/// Double-click / Enter downloads the selected format.
pub unsafe fn show_video_formats(title: &str, labels: &[String]) -> Option<usize> {
    if labels.is_empty() || GENERIC_OPEN.swap(true, Ordering::Relaxed) {
        return None;
    }
    register_dialog_class(w!("JDMVideoFormats"), Some(video_formats_proc));
    if let Ok(mut slot) = VF_RESULT.lock() {
        *slot = None;
    }
    let title_w = wide(&format!("Download video - {title}"));
    let parent = MAIN_HWND();
    let created = create_window_ex(
        WINDOW_EX_STYLE(0),
        w!("JDMVideoFormats"),
        PCWSTR(title_w.as_ptr()),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        640,
        460,
        Some(parent),
        None,
        Some(hinstance()),
        None,
    );
    let hwnd = match created {
        Ok(h) => h,
        Err(_) => {
            GENERIC_OPEN.store(false, Ordering::Relaxed);
            return None;
        }
    };
    label_h(
        hwnd,
        &format!("{title}\nChoose a resolution / size to download:"),
        16,
        12,
        592,
        36,
    );
    let list = ctrl(
        hwnd,
        w!("LISTBOX"),
        "",
        WINDOW_STYLE((LBS_NOTIFY | LBS_HASSTRINGS) as u32) | WS_VSCROLL | WS_BORDER | WS_TABSTOP,
        ID_VF_LIST,
        16,
        56,
        592,
        320,
    );
    for text in labels {
        let t = wide(text);
        send_msg(list, LB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
    }
    send_msg(list, LB_SETCURSEL, Some(WPARAM(0)), None);
    let download_btn = ctrl(
        hwnd,
        w!("BUTTON"),
        "Download",
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
        ID_VF_DOWNLOAD,
        372,
        390,
        110,
        30,
    );
    button(hwnd, "Cancel", ID_VF_CANCEL, 494, 390, 110);
    let _ = SetFocus(list);
    let _ = download_btn;
    if !parent.is_invalid() {
        let _ = EnableWindow(parent, false);
    }
    modal_enter();
    let mut quit = false;
    loop {
        let done = VF_RESULT.lock().map(|r| r.is_some()).unwrap_or(true);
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
    modal_leave();
    if !parent.is_invalid() {
        let _ = EnableWindow(parent, true);
        let _ = SetForegroundWindow(parent);
    }
    if IsWindow(hwnd).as_bool() {
        let _ = DestroyWindow(hwnd);
    }
    GENERIC_OPEN.store(false, Ordering::Relaxed);
    if quit {
        PostQuitMessage(0);
    }
    VF_RESULT.lock().ok().and_then(|mut r| r.take()).flatten()
}

unsafe fn video_formats_finish(hwnd: HWND, choice: Option<usize>) {
    if let Ok(mut slot) = VF_RESULT.lock() {
        *slot = Some(choice);
    }
    let _ = DestroyWindow(hwnd);
}

unsafe extern "system" fn video_formats_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DRAWITEM => super::flow::draw_button(lparam),
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let notify = (wparam.0 >> 16) & 0xffff;
            // LBN_DBLCLK = 2
            if id == ID_VF_DOWNLOAD || id == 1 || (id == ID_VF_LIST && notify == 2) {
                let sel = send_msg(dlg_item(hwnd, ID_VF_LIST), LB_GETCURSEL, None, None).0;
                video_formats_finish(hwnd, if sel >= 0 { Some(sel as usize) } else { None });
            } else if id == ID_VF_CANCEL || id == 2 {
                video_formats_finish(hwnd, None);
            } else {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            video_formats_finish(hwnd, None);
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
const ID_GRAB_STOP: usize = 6210;
const ID_GRAB_CLOSE: usize = 6209;
const GRAB_TIMER: usize = 8;
static GRAB_HWND: AtomicUsize = AtomicUsize::new(0);
/// R8 (BUG-FN-26): the explore worker checks this between pages so a
/// stopped grabber actually stops instead of running to its limits.
static GRAB_CANCEL: AtomicBool = AtomicBool::new(false);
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
    // R8 (BUG-FN-26): explore could never be stopped.
    button(hwnd, "Stop", ID_GRAB_STOP, 566, 124, 120);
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
            // R8 (BUG-FN-26): the Stop button sets the flag; the
            // explore loop leaves within one page.
            if GRAB_CANCEL.load(Ordering::Relaxed) {
                break;
            }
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
            if GRAB_CANCEL.load(Ordering::Relaxed) {
                break;
            }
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
        s.status = if GRAB_CANCEL.load(Ordering::Relaxed) {
            format!("Stopped. {} link(s) found so far.", results.len())
        } else if results.is_empty() && !last_error.is_empty() {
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
                    GRAB_CANCEL.store(false, Ordering::Relaxed);
                    std::thread::spawn(move || run_grabber(config));
                }
                ID_GRAB_STOP => {
                    // R8 (BUG-FN-26): ask the explore worker to stop.
                    GRAB_CANCEL.store(true, Ordering::Relaxed);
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
        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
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
        WM_DRAWITEM => super::flow::draw_button(lparam),
        WM_ERASEBKGND => erase_palette(hwnd, wparam),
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
