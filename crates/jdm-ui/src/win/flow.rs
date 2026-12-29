//! IDM-style download flow dialogs, laid out from the owner's video
//! references (docs/jdm-ui-measurements-v0.6.6.md): Download File Info,
//! Download status (progress), Download complete, Duplicate download
//! link, Tip of the Day. Own clean-room code: the observed structure
//! and spacing, our own words and icon.
//!
//! Dark theme (measured): dialog surface #393939 with white text,
//! owner-drawn dark buttons with a light border, read-only info boxes
//! dark with a white frame; single-line edits and combos stay white
//! like the reference. Light theme keeps standard controls.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, FrameRect,
    GetStockObject, InvalidateRect, MapWindowPoints, SelectObject, SetBkMode, SetTextColor,
    DEFAULT_GUI_FONT, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC,
    HGDIOBJ, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{SetWindowTheme, BST_CHECKED};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{
    add_download_with, app_icon, create_child, create_window_ex, ctl_color, palette,
    register_dialog_class, send_msg, set_font, settings, startup_log, wide, AddOptions, HINSTANCE,
    MAIN_HWND, WINDOW_STYLE,
};
use crate::settings::Palette;

// Static/edit styles the `windows` 0.58 bindings omit.
const SS_LEFT: u32 = 0;
const SS_RIGHT: u32 = 2; // 1 is SS_CENTER — R6 (BUG-UI-02)
const SS_WHITEFRAME: u32 = 9;
const EM_SETSEL: u32 = 0x00B1;
const BIF_RETURNONLYFSDIRS: u32 = 0x1;

const WM_PROBE_DONE: u32 = WM_APP + 7;
/// Control id of the dialog's default (bright-framed) button.
/// Default button per dialog window (R6 BUG-UI-20): one global id made
/// only the last-built dialog draw its default frame.
static DEFAULT_BTN: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<usize, usize>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));
static WHITE_BRUSH_RAW: AtomicUsize = AtomicUsize::new(0);

fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

fn hexc(rgb: u32) -> COLORREF {
    COLORREF(Palette::colorref(rgb))
}

unsafe fn dark() -> bool {
    Palette::theme_is_dark(settings().theme)
}

#[allow(clippy::too_many_arguments)]
unsafe fn ctl(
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
    let hwnd = create_child(
        class,
        text,
        WS_CHILD | WS_VISIBLE | style,
        id,
        parent,
        hinstance(),
    );
    let _ = MoveWindow(hwnd, x, y, w, h, true);
    set_font(hwnd);
    hwnd
}

unsafe fn lbl(parent: HWND, text: &str, x: i32, y: i32, w: i32, right: bool) -> HWND {
    ctl(
        parent,
        w!("STATIC"),
        text,
        WINDOW_STYLE(if right { SS_RIGHT } else { 0 }),
        0,
        x,
        y,
        w,
        16,
    )
}

unsafe fn chk(parent: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    ctl(
        parent,
        w!("BUTTON"),
        text,
        WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP,
        id,
        x,
        y,
        w,
        18,
    )
}

unsafe fn radio(parent: HWND, text: &str, id: usize, x: i32, y: i32, w: i32) -> HWND {
    ctl(
        parent,
        w!("BUTTON"),
        text,
        WINDOW_STYLE(BS_AUTORADIOBUTTON as u32) | WS_TABSTOP,
        id,
        x,
        y,
        w,
        18,
    )
}

/// Single-line edit (white in both themes like the reference).
unsafe fn edt(parent: HWND, text: &str, id: usize, x: i32, y: i32, w: i32, extra: u32) -> HWND {
    ctl(
        parent,
        w!("EDIT"),
        text,
        WS_BORDER | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WINDOW_STYLE(extra),
        id,
        x,
        y,
        w,
        16,
    )
}

/// Owner-drawn button: dark fill + light border in dark mode, light
/// fill otherwise; the default button carries a bright frame.
unsafe fn obtn(parent: HWND, text: &str, id: usize, x: i32, y: i32, w: i32, default: bool) -> HWND {
    let mut st = WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP;
    if default {
        st |= WINDOW_STYLE(BS_DEFPUSHBUTTON as u32);
    }
    let hwnd = create_child(
        w!("BUTTON"),
        text,
        WS_CHILD | WS_VISIBLE | st,
        id,
        parent,
        hinstance(),
    );
    let _ = MoveWindow(hwnd, x, y, w, 22, true);
    set_font(hwnd);
    if default {
        if let Ok(mut map) = DEFAULT_BTN.lock() {
            map.insert(parent.0 as usize, id);
        }
    }
    hwnd
}

unsafe fn text_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 4096];
    let len = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
        .trim()
        .to_string()
}

unsafe fn set_text(hwnd: HWND, text: &str) {
    let t = wide(text);
    let _ = SetWindowTextW(hwnd, PCWSTR(t.as_ptr()));
}

unsafe fn checked(hwnd: HWND) -> bool {
    send_msg(hwnd, BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize
}

unsafe fn set_checked(hwnd: HWND, on: bool) {
    send_msg(
        hwnd,
        BM_SETCHECK,
        Some(WPARAM(if on { BST_CHECKED.0 as usize } else { 0 })),
        None,
    );
}

unsafe fn item(hwnd: HWND, id: usize) -> HWND {
    GetDlgItem(hwnd, id as i32).unwrap_or_default()
}

/// Create a fixed dialog window (caption + system menu) with JDM's icon.
unsafe fn dialog_box(class: PCWSTR, title: &str, w: i32, h: i32) -> Option<HWND> {
    let title_w = wide(title);
    // w/h are the CLIENT size the layout coordinates assume; the
    // outer window must grow by frame + caption or the right/bottom
    // controls are clipped (owner video 2026-12-30, Download File
    // Info cut off at the right and bottom edges).
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let _ = AdjustWindowRectEx(&mut rc, style, false, WINDOW_EX_STYLE(0));
    let hwnd = create_window_ex(
        WINDOW_EX_STYLE(0),
        class,
        PCWSTR(title_w.as_ptr()),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        rc.right - rc.left,
        rc.bottom - rc.top,
        Some(MAIN_HWND()),
        None,
        Some(hinstance()),
        None,
    )
    .ok()?;
    let icon = app_icon();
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
    Some(hwnd)
}

unsafe extern "system" fn child_enum(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let f = &mut *(lparam.0 as *mut &mut dyn FnMut(HWND));
    f(hwnd);
    BOOL(1)
}

/// Apply the Explorer / DarkMode_Explorer theme to every child so
/// checkboxes, radios, combos, tabs, list views and scrollbars follow
/// the theme (called once after building the dialog).
unsafe fn theme_children(hwnd: HWND) {
    let theme = if dark() {
        w!("DarkMode_Explorer")
    } else {
        w!("Explorer")
    };
    let mut f = |child: HWND| {
        let _ = SetWindowTheme(child, theme, PCWSTR::null());
    };
    let _ = EnumChildWindows(hwnd, Some(child_enum), LPARAM(&mut f as *mut _ as isize));
}

/// WM_DRAWITEM for our owner-drawn dialog buttons.
pub(crate) unsafe fn draw_button(lparam: LPARAM) -> LRESULT {
    // DRAWITEMSTRUCT x64: CtlType4 CtlID4 itemID4 itemAction4 itemState4
    // pad4 hwndItem8 hDC8 rcItem16 itemData8
    let base = lparam.0 as *const u8;
    let ctl_id = *(base.add(4) as *const u32) as usize;
    let state_bits = *(base.add(16) as *const u32);
    let ctl_hwnd = HWND(*(base.add(24) as *const isize) as *mut _);
    let hdc = HDC(*(base.add(32) as *const isize) as *mut _);
    let rc = *(base.add(40) as *const RECT);
    let pal = palette();
    let disabled = state_bits & 0x0004 != 0;
    let pressed = state_bits & 0x0001 != 0;
    let parent = GetParent(ctl_hwnd).unwrap_or_default();
    let is_default = DEFAULT_BTN
        .lock()
        .ok()
        .and_then(|m| m.get(&(parent.0 as usize)).copied())
        == Some(ctl_id);
    let fill_rgb = if dark() {
        if pressed && !disabled {
            0x2A2A2A
        } else {
            0x333333
        }
    } else if pressed && !disabled {
        0xCCE4F7
    } else {
        0xE1E1E1
    };
    let fill = CreateSolidBrush(hexc(fill_rgb));
    let _ = FillRect(hdc, &rc, fill);
    let _ = DeleteObject(HGDIOBJ(fill.0));
    let border = if is_default {
        if dark() {
            0xFFFFFF
        } else {
            0x0078D7
        }
    } else if dark() {
        0x9A9899
    } else {
        0xADADAD
    };
    let brush = CreateSolidBrush(hexc(border));
    let _ = FrameRect(hdc, &rc, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
    let mut buf = [0u16; 128];
    let len = GetWindowTextW(ctl_hwnd, &mut buf).max(0) as usize;
    let font = GetStockObject(DEFAULT_GUI_FONT);
    let old = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, hexc(if disabled { pal.muted } else { pal.text }));
    let mut trc = RECT {
        left: rc.left + 2,
        top: rc.top,
        right: rc.right - 2,
        bottom: rc.bottom,
    };
    if len > 0 {
        let _ = DrawTextW(
            hdc,
            &mut buf[..len],
            &mut trc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
    let _ = SelectObject(hdc, old);
    LRESULT(1)
}

/// R-D4: light-styled owner-drawn button for dialogs that stay light
/// in every theme (Download status) — the palette version would draw
/// dark fills on them.
pub(crate) unsafe fn draw_button_light(lparam: LPARAM) -> LRESULT {
    let base = lparam.0 as *const u8;
    let ctl_id = *(base.add(4) as *const u32) as usize;
    let state_bits = *(base.add(16) as *const u32);
    let ctl_hwnd = HWND(*(base.add(24) as *const isize) as *mut _);
    let hdc = HDC(*(base.add(32) as *const isize) as *mut _);
    let rc = *(base.add(40) as *const RECT);
    let _ = ctl_id;
    let disabled = state_bits & 0x0004 != 0;
    let pressed = state_bits & 0x0001 != 0;
    let parent = GetParent(ctl_hwnd).unwrap_or_default();
    let is_default = DEFAULT_BTN
        .lock()
        .ok()
        .and_then(|m| m.get(&(parent.0 as usize)).copied())
        == Some(ctl_id);
    let fill_rgb = if pressed && !disabled {
        0xCCE4F7
    } else {
        0xE1E1E1
    };
    let fill = CreateSolidBrush(hexc(fill_rgb));
    let _ = FillRect(hdc, &rc, fill);
    let _ = DeleteObject(HGDIOBJ(fill.0));
    let border = if is_default { 0x0078D7 } else { 0xADADAD };
    let brush = CreateSolidBrush(hexc(border));
    let _ = FrameRect(hdc, &rc, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
    let mut buf = [0u16; 128];
    let len = GetWindowTextW(ctl_hwnd, &mut buf).max(0) as usize;
    let font = GetStockObject(DEFAULT_GUI_FONT);
    let old = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, hexc(if disabled { 0xA0A0A0 } else { 0x000000 }));
    let mut trc = RECT {
        left: rc.left + 2,
        top: rc.top,
        right: rc.right - 2,
        bottom: rc.bottom,
    };
    if len > 0 {
        let _ = DrawTextW(
            hdc,
            &mut buf[..len],
            &mut trc,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
    let _ = SelectObject(hdc, old);
    LRESULT(1)
}

/// 1px frame around a borderless control, painted by the dialog in
/// WM_PAINT (dark: white frame around dark read-only boxes; light:
/// #7A7A7A frame around white boxes).
unsafe fn paint_frame(hdc: HDC, dialog: HWND, ctl_hwnd: HWND) {
    if ctl_hwnd.is_invalid() {
        return;
    }
    let mut pts = [POINT::default(); 2];
    let mut rc = RECT::default();
    let _ = GetWindowRect(ctl_hwnd, &mut rc);
    pts[0] = POINT {
        x: rc.left,
        y: rc.top,
    };
    pts[1] = POINT {
        x: rc.right,
        y: rc.bottom,
    };
    let _ = MapWindowPoints(HWND::default(), dialog, &mut pts);
    let rc = RECT {
        left: pts[0].x,
        top: pts[0].y,
        right: pts[1].x,
        bottom: pts[1].y,
    };
    let rgb = if dark() { 0xFFFFFF } else { 0x7A7A7A };
    let brush = CreateSolidBrush(hexc(rgb));
    let _ = FrameRect(hdc, &rc, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

/// Standard tail for every flow dialog: colours, button drawing, close
/// destroys the window.
unsafe fn flow_tail(
    slot: &AtomicUsize,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    match msg {
        WM_ERASEBKGND => {
            let hdc = HDC(wparam.0 as *mut _);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let brush = CreateSolidBrush(hexc(palette().bg));
            let _ = FillRect(hdc, &rc, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
            Some(LRESULT(1))
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
            Some(ctl_color(msg, wparam, lparam))
        }
        WM_DRAWITEM => Some(draw_button(lparam)),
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

/// Bring an existing instance forward or create one and build it.
unsafe fn open_built(
    slot: &AtomicUsize,
    class: PCWSTR,
    title: &str,
    w: i32,
    h: i32,
    build: unsafe fn(HWND),
) -> HWND {
    let existing = HWND(slot.load(Ordering::Relaxed) as *mut _);
    if !existing.is_invalid() && IsWindow(existing).as_bool() {
        let _ = ShowWindow(existing, SW_SHOW);
        let _ = SetForegroundWindow(existing);
        return existing;
    }
    let Some(hwnd) = dialog_box(class, title, w, h) else {
        return HWND::default();
    };
    slot.store(hwnd.0 as usize, Ordering::Relaxed);
    startup_log(&format!("dialog open: {title} {w}x{h}"));
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(hwnd)));
    if built.is_err() {
        startup_log(&format!("dialog build PANIC: {title} (see crash.log)"));
    }
    theme_children(hwnd);
    let _ = InvalidateRect(hwnd, None, true);
    hwnd
}

/// Open a file or reveal it in Explorer (Open / Open Folder buttons).
pub(crate) unsafe fn open_path(path: &str, reveal: bool) {
    unsafe {
        if reveal {
            let arg = wide(&format!("/select,\"{path}\""));
            let _ = ShellExecuteW(
                MAIN_HWND(),
                None,
                w!("explorer.exe"),
                PCWSTR(arg.as_ptr()),
                None,
                SW_SHOWNORMAL,
            );
        } else {
            let p = wide(path);
            let _ = ShellExecuteW(
                MAIN_HWND(),
                w!("open"),
                PCWSTR(p.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    }
}

// ---------------------------------------------------------------------
// Download File Info (Add URL)
// ---------------------------------------------------------------------

const FI_URL: usize = 9101;
const FI_CAT: usize = 9102;
const FI_SAVE: usize = 9103;
const FI_BROWSE: usize = 9104;
const FI_REMEMBER: usize = 9105;
const FI_PATH: usize = 9106;
const FI_SIZE: usize = 9107;
const FI_DESC: usize = 9108;
const FI_LATER: usize = 9109;
const FI_START: usize = 9110;
const FI_CANCEL: usize = 9111;
const FI_PLUS: usize = 9112;
static FI_SLOT: AtomicUsize = AtomicUsize::new(0);
static FI_URL_TEXT: Mutex<String> = Mutex::new(String::new());

/// The dialog's "Download File Info": URL, category, save path,
/// description, then Download Later / Start Download / Cancel. The
/// file size is probed in the background and posted back.
pub(crate) unsafe fn show_file_info(url: &str) {
    startup_log(&format!(
        "add-url: opening Download File Info (url {} chars)",
        url.trim().len()
    ));
    register_dialog_class(w!("JDMFileInfo"), Some(file_info_proc));
    if let Ok(mut slot) = FI_URL_TEXT.lock() {
        *slot = url.trim().to_string();
    }
    let hwnd = open_built(
        &FI_SLOT,
        w!("JDMFileInfo"),
        "Download File Info",
        570,
        235,
        build_file_info,
    );
    let _ = SetForegroundWindow(hwnd);
}

/// Borderless edit: the dialog paints its frame (WM_PAINT).
unsafe fn bare_edit(
    parent: HWND,
    text: &str,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
    extra: u32,
) -> HWND {
    ctl(
        parent,
        w!("EDIT"),
        text,
        WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WINDOW_STYLE(extra),
        id,
        x,
        y,
        w,
        16,
    )
}

unsafe fn combo(
    parent: HWND,
    items: &[String],
    sel: usize,
    id: usize,
    x: i32,
    y: i32,
    w: i32,
) -> HWND {
    let hwnd = ctl(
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
    for entry in items {
        let t = wide(entry);
        let _ = send_msg(hwnd, CB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
    }
    let _ = send_msg(hwnd, CB_SETCURSEL, Some(WPARAM(sel)), None);
    hwnd
}

unsafe fn current_category(hwnd: HWND) -> String {
    let cb = item(hwnd, FI_CAT);
    let idx = send_msg(cb, CB_GETCURSEL, None, None).0;
    if idx < 0 {
        return "General".to_string();
    }
    let mut buf = [0u16; 128];
    let len = send_msg(
        cb,
        CB_GETLBTEXT,
        Some(WPARAM(idx as usize)),
        Some(LPARAM(buf.as_mut_ptr() as isize)),
    )
    .0;
    let len = (len.max(0) as usize).min(buf.len() - 1);
    String::from_utf16_lossy(&buf[..len]).to_string()
}

/// File-name part of the Save As field (text after the last '\').
fn file_part(save: &str) -> String {
    save.rsplit('\\').next().unwrap_or(save).to_string()
}

/// Category changed: refresh the Save As folder prefix, the
/// "Remember this path" caption and the category's default folder.
unsafe fn apply_category(hwnd: HWND) {
    let category = current_category(hwnd);
    let folder = super::download_dir_for(&category)
        .to_string_lossy()
        .into_owned();
    let save = item(hwnd, FI_SAVE);
    set_text(save, &format!("{folder}\\{}", file_part(&text_of(save))));
    let remember = item(hwnd, FI_REMEMBER);
    let caption = format!("Remember this path for \"{category}\" category");
    let t = wide(&caption);
    let _ = SetWindowTextW(remember, PCWSTR(t.as_ptr()));
    let path = item(hwnd, FI_PATH);
    set_text(path, &format!("{folder}\\"));
    let on = checked(remember);
    let _ = EnableWindow(path, on);
    let _ = InvalidateRect(path, None, true);
}

unsafe fn build_file_info(hwnd: HWND) {
    let url = FI_URL_TEXT.lock().map(|s| s.clone()).unwrap_or_default();
    let file_name = jdm_core::file_name_from_url(&url);
    let category = super::default_category_for(&file_name);
    let folder = super::download_dir_for(&category)
        .to_string_lossy()
        .into_owned();
    lbl(hwnd, "URL", 0, 6, 86, true);
    edt(hwnd, &url, FI_URL, 89, 4, 430, 0);
    lbl(hwnd, "Category", 0, 31, 86, true);
    let cats = super::all_category_names();
    let sel = cats.iter().position(|c| *c == category).unwrap_or(0);
    combo(hwnd, &cats, sel, FI_CAT, 89, 29, 168);
    obtn(hwnd, "+", FI_PLUS, 262, 28, 24, false);
    lbl(hwnd, "Save As", 0, 61, 86, true);
    edt(
        hwnd,
        &format!("{folder}\\{file_name}"),
        FI_SAVE,
        89,
        58,
        332,
        0,
    );
    obtn(hwnd, "...", FI_BROWSE, 429, 58, 26, false);
    lbl(hwnd, "Description", 0, 146, 86, true);
    bare_edit(hwnd, "", FI_DESC, 90, 144, 364, 0);
    let size = lbl(hwnd, "", 471, 88, 83, false);
    let _ = SetWindowLongPtrW(size, GWL_ID, FI_SIZE as isize);
    set_text(
        size,
        if url.is_empty() {
            "unknown size"
        } else {
            "probing..."
        },
    );
    chk(
        hwnd,
        &format!("Remember this path for \"{category}\" category"),
        FI_REMEMBER,
        97,
        84,
        340,
    );
    let path = bare_edit(
        hwnd,
        &format!("{folder}\\"),
        FI_PATH,
        98,
        106,
        348,
        ES_READONLY as u32,
    );
    let _ = EnableWindow(path, false);
    obtn(hwnd, "Download Later", FI_LATER, 89, 172, 110, false);
    obtn(hwnd, "Start Download", FI_START, 217, 172, 108, true);
    obtn(hwnd, "Cancel", FI_CANCEL, 344, 172, 109, false);
    let _ = SetFocus(item(hwnd, FI_URL));
}

/// Folder picker for the "..." button (SHBrowseForFolder).
pub(crate) unsafe fn browse_folder(hwnd: HWND, start: &str) -> Option<String> {
    use windows::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, BROWSEINFOW};
    let _ = start;
    let opts = BROWSEINFOW {
        hwndOwner: hwnd,
        pidlRoot: std::ptr::null_mut(),
        pszDisplayName: windows::core::PWSTR(std::ptr::null_mut()),
        lpszTitle: w!("Select the folder to save the file in"),
        ulFlags: BIF_RETURNONLYFSDIRS,
        lpfn: None,
        lParam: LPARAM(0),
        iImage: 0,
    };
    let pidl = SHBrowseForFolderW(&opts);
    if pidl.is_null() {
        return None;
    }
    let mut buf = [0u16; 260];
    let ok = SHGetPathFromIDListW(pidl, &mut buf).as_bool();
    windows::Win32::System::Com::CoTaskMemFree(Some(pidl.cast()));
    ok.then(|| {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).to_string()
    })
}

unsafe extern "system" fn file_info_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CTLCOLOREDIT {
        // URL / Save As stay white with black text in both themes
        // (measured); the read-only path and Description boxes follow
        // the dark palette.
        let target = HWND(lparam.0 as *mut _);
        let id = GetWindowLongPtrW(target, GWL_ID) as usize;
        if matches!(id, FI_URL | FI_SAVE) && dark() {
            let hdc = HDC(wparam.0 as *mut _);
            let _ = SetTextColor(hdc, hexc(0x000000));
            let _ = windows::Win32::Graphics::Gdi::SetBkColor(hdc, hexc(0xFFFFFF));
            // R6 (BUG-FN-21): the control keeps using the returned
            // brush, so it is created once and cached — recreating it
            // per message leaked a GDI handle on every repaint.
            let mut raw = WHITE_BRUSH_RAW.load(Ordering::Relaxed);
            if raw == 0 {
                let white = CreateSolidBrush(hexc(0xFFFFFF));
                raw = white.0 as usize;
                WHITE_BRUSH_RAW.store(raw, Ordering::Relaxed);
            }
            return LRESULT(raw as isize);
        }
    }
    if let Some(r) = flow_tail(&FI_SLOT, hwnd, msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_CREATE => {
            let url = FI_URL_TEXT.lock().map(|s| s.clone()).unwrap_or_default();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                startup_log("add-url: empty/non-http URL, probe skipped");
                return LRESULT(0);
            }
            let target = hwnd.0 as usize;
            std::thread::spawn(move || {
                let probed = std::panic::catch_unwind(|| jdm_engine::probe(&url));
                let bytes = match probed {
                    Ok(Ok(p)) => p.content_length,
                    Ok(Err(e)) => {
                        startup_log(&format!("add-url: probe failed: {e}"));
                        None
                    }
                    Err(_) => {
                        startup_log("add-url: probe PANIC (see crash.log)");
                        None
                    }
                };
                let raw = match bytes {
                    Some(b) => (b as usize).saturating_add(1),
                    None => 0,
                };
                let _ = PostMessageW(
                    HWND(target as *mut _),
                    WM_PROBE_DONE,
                    WPARAM(0),
                    LPARAM(raw as isize),
                );
            });
            LRESULT(0)
        }
        WM_PROBE_DONE => {
            let size = item(hwnd, FI_SIZE);
            if lparam.0 == 0 {
                set_text(size, "unknown size");
            } else {
                let bytes = (lparam.0 as usize).saturating_sub(1) as u64;
                set_text(size, &jdm_core::format_size(bytes));
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let icon = app_icon();
            let _ = DrawIconEx(hdc, 493, 42, icon, 40, 40, 0, None, DI_NORMAL);
            paint_frame(hdc, hwnd, item(hwnd, FI_DESC));
            let rgb = if dark() { 0xFFFFFF } else { 0x6D6D6D };
            let brush = CreateSolidBrush(hexc(rgb));
            let _ = FrameRect(
                hdc,
                &RECT {
                    left: 89,
                    top: 92,
                    right: 455,
                    bottom: 141,
                },
                brush,
            );
            let _ = DeleteObject(HGDIOBJ(brush.0));
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let notify = (wparam.0 >> 16) & 0xffff;
            match id {
                FI_CANCEL => {
                    let _ = DestroyWindow(hwnd);
                }
                FI_CAT if notify == 1 => apply_category(hwnd),
                FI_REMEMBER => {
                    let _ = EnableWindow(item(hwnd, FI_PATH), checked(item(hwnd, FI_REMEMBER)));
                }
                FI_BROWSE => {
                    if let Some(folder) = browse_folder(hwnd, &text_of(item(hwnd, FI_SAVE))) {
                        let save = item(hwnd, FI_SAVE);
                        set_text(save, &format!("{folder}\\{}", file_part(&text_of(save))));
                    }
                }
                FI_PLUS => {
                    let _ = send_msg(
                        MAIN_HWND(),
                        WM_COMMAND,
                        Some(WPARAM(super::ID_CATEGORY_PROPS)),
                        None,
                    );
                }
                FI_LATER | FI_START => {
                    let url = text_of(item(hwnd, FI_URL));
                    if !(url.starts_with("http://") || url.starts_with("https://")) {
                        startup_log("add-url: start with empty/non-http URL, dialog kept open");
                        let _ = SetFocus(item(hwnd, FI_URL));
                        return LRESULT(0);
                    }
                    let save = text_of(item(hwnd, FI_SAVE));
                    let (folder, file_name) = match save.rsplit_once('\\') {
                        Some((f, n)) if !f.is_empty() && !n.is_empty() => {
                            (f.to_string(), jdm_core::sanitize_file_name(n))
                        }
                        _ => (
                            super::download_dir_for(&current_category(hwnd))
                                .to_string_lossy()
                                .into_owned(),
                            jdm_core::file_name_from_url(&url),
                        ),
                    };
                    let opts = AddOptions {
                        folder: Some(folder),
                        category: Some(current_category(hwnd)),
                        referer: None,
                        connections: 0,
                        description: text_of(item(hwnd, FI_DESC)),
                        start_now: id == FI_START,
                        prompt: true,
                        // A file name typed in Save As wins over the URL's.
                        file_name: (!file_name.is_empty()).then_some(file_name),
                        ..Default::default()
                    };
                    let _ = DestroyWindow(hwnd);
                    add_download_with(&url, &opts);
                }
                _ => {}
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Duplicate download link
// ---------------------------------------------------------------------

const DUP_URL: usize = 9201;
const DUP_NUM: usize = 9202;
const DUP_OVER: usize = 9203;
const DUP_RESUME: usize = 9204;
const DUP_REMEMBER: usize = 9205;
const DUP_OK: usize = 9206;
const DUP_CANCEL: usize = 9207;
static DUP_SLOT: AtomicUsize = AtomicUsize::new(0);
static DUP_URL_TEXT: Mutex<String> = Mutex::new(String::new());
static DUP_ANSWER: Mutex<usize> = Mutex::new(usize::MAX);

/// What to do with a link that is already in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DuplicateChoice {
    /// Add again with a numbered file name.
    Numbered,
    /// Replace the existing download and overwrite its file.
    Overwrite,
    /// Keep the existing entry; resume it (show "complete" if done).
    Resume,
    Cancel,
}

/// "Duplicate download link": the link, three radio options, OK /
/// Cancel and "remember my selection".
pub(crate) unsafe fn show_duplicate(url: &str) -> DuplicateChoice {
    register_dialog_class(w!("JDMDuplicate"), Some(duplicate_proc));
    if let Ok(mut slot) = DUP_URL_TEXT.lock() {
        *slot = url.trim().to_string();
    }
    if let Ok(mut slot) = DUP_ANSWER.lock() {
        *slot = usize::MAX;
    }
    // Modal like the reference: the main window is disabled and a
    // local message loop runs until the dialog is closed.
    let main = MAIN_HWND();
    let _ = EnableWindow(main, false);
    let hwnd = open_built(
        &DUP_SLOT,
        w!("JDMDuplicate"),
        "Duplicate download link",
        590,
        232,
        build_duplicate,
    );
    // R5 (BUG-FN-29): modal loop guard for the 500 ms timer.
    super::dialogs::modal_enter();
    let mut msg = MSG::default();
    while DUP_SLOT.load(Ordering::Relaxed) != 0 {
        let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
        if got.0 == 0 {
            // WM_QUIT arrived: keep it for the main loop.
            PostQuitMessage(msg.wParam.0 as i32);
            break;
        }
        if got.0 == -1 {
            // Error is NOT quit: never repost as WM_QUIT (v0.6.17).
            startup_log("modal loop: GetMessageW error, dialog closes, app stays");
            break;
        }
        if !IsDialogMessageW(hwnd, &msg).as_bool() {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
    super::dialogs::modal_leave();
    let _ = EnableWindow(main, true);
    let _ = SetForegroundWindow(main);
    let answer = DUP_ANSWER.lock().map(|a| *a).unwrap_or(usize::MAX);
    match answer {
        0 => DuplicateChoice::Numbered,
        1 => DuplicateChoice::Overwrite,
        2 => DuplicateChoice::Resume,
        _ => DuplicateChoice::Cancel,
    }
}

unsafe fn build_duplicate(hwnd: HWND) {
    let url = DUP_URL_TEXT.lock().map(|s| s.clone()).unwrap_or_default();
    let tail: String = url
        .chars()
        .rev()
        .take(96)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let field = edt(hwnd, &tail, DUP_URL, 16, 12, 548, ES_READONLY as u32);
    let _ = send_msg(field, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    lbl(
        hwnd,
        "This file already exists in your download list. You may choose one of the following",
        16,
        36,
        548,
        false,
    );
    lbl(
        hwnd,
        "options, or press Cancel button to skip the download of this file",
        16,
        52,
        548,
        false,
    );
    radio(
        hwnd,
        "Add the duplicate with a numbered file name",
        DUP_NUM,
        22,
        78,
        520,
    );
    radio(
        hwnd,
        "Add the duplicate and overwrite the existing file",
        DUP_OVER,
        22,
        104,
        520,
    );
    radio(
        hwnd,
        "If existing file is complete, show download complete dialog; otherwise resume it.",
        DUP_RESUME,
        22,
        130,
        548,
    );
    let _ = send_msg(item(hwnd, DUP_NUM), BM_CLICK, None, None);
    set_checked(item(hwnd, DUP_NUM), true);
    obtn(hwnd, "OK", DUP_OK, 200, 160, 90, true);
    obtn(hwnd, "Cancel", DUP_CANCEL, 320, 160, 90, false);
    chk(
        hwnd,
        "Remember my selection and don't show this dialog again.",
        DUP_REMEMBER,
        22,
        186,
        400,
    );
}

unsafe extern "system" fn duplicate_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(r) = flow_tail(&DUP_SLOT, hwnd, msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let choice = match id {
                DUP_OK => {
                    if checked(item(hwnd, DUP_OVER)) {
                        Some(1)
                    } else if checked(item(hwnd, DUP_RESUME)) {
                        Some(2)
                    } else {
                        Some(0)
                    }
                }
                DUP_CANCEL => Some(usize::MAX),
                _ => None,
            };
            if let Some(choice) = choice {
                // R7 (BUG-FN-10): "Remember my selection" finally does
                // something — save the choice as duplicate_action so
                // the Configuration setting and this dialog agree.
                if choice != usize::MAX && checked(item(hwnd, DUP_REMEMBER)) {
                    // choice 0 = numbered, 1 = overwrite, 2 = resume
                    // (duplicate_action values are 1..=3).
                    let action = (choice as u32 + 1).clamp(1, 3);
                    super::update_settings(|s| s.duplicate_action = action);
                }
                if let Ok(mut slot) = DUP_ANSWER.lock() {
                    *slot = choice;
                }
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// Tip of the Day
// ---------------------------------------------------------------------

const TIP_TEXT: usize = 9301;
const TIP_SHOW: usize = 9302;
const TIP_NEXT: usize = 9303;
const TIP_CLOSE: usize = 9304;
static TIP_SLOT: AtomicUsize = AtomicUsize::new(0);
static TIP_TEXT_SLOT: Mutex<String> = Mutex::new(String::new());
static TIP_WANT_NEXT: AtomicBool = AtomicBool::new(false);

/// "Tip of the Day": bulb icon, "Did you know..." bar, the tip text,
/// "Show Tips on Startup", Next Tip / Close. Returns true when the
/// user asked for the next tip.
/// Returns None when the dialog could not be created/shown, so the
/// caller can disable tips instead of leaving a disabled main window
/// with no visible dialog (owner v0.6.11 startup.log stopped here).
pub(crate) unsafe fn show_tip(tip_text: &str) -> Option<bool> {
    register_dialog_class(w!("JDMTip"), Some(tip_proc));
    TIP_WANT_NEXT.store(false, Ordering::Relaxed);
    if let Ok(mut slot) = TIP_TEXT_SLOT.lock() {
        *slot = tip_text.to_string();
    }
    let main = MAIN_HWND();
    // Create FIRST, disable the owner only once the dialog really
    // exists and is visible in front of it.
    let hwnd = open_built(
        &TIP_SLOT,
        w!("JDMTip"),
        "Tip of the Day",
        380,
        294,
        build_tip,
    );
    if hwnd.is_invalid() || !IsWindow(hwnd).as_bool() {
        startup_log("tip of the day: creation FAILED, tips disabled");
        TIP_SLOT.store(0, Ordering::Relaxed);
        return None;
    }
    // Centre over the main window so it cannot open off-screen or
    // hidden behind it, then force it visible + foreground.
    let mut mrc = RECT::default();
    let mut drc = RECT::default();
    if GetWindowRect(main, &mut mrc).is_ok() && GetWindowRect(hwnd, &mut drc).is_ok() {
        let (dw, dh) = (drc.right - drc.left, drc.bottom - drc.top);
        let x = mrc.left + ((mrc.right - mrc.left) - dw) / 2;
        let y = mrc.top + ((mrc.bottom - mrc.top) - dh) / 2;
        let _ = SetWindowPos(hwnd, HWND_TOP, x.max(0), y.max(0), 0, 0, SWP_NOSIZE);
    }
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(item(hwnd, TIP_CLOSE));
    startup_log("tip of the day: dialog shown");
    let _ = EnableWindow(main, false);
    // R5 (BUG-FN-29): modal loop guard for the 500 ms timer.
    super::dialogs::modal_enter();
    let mut msg = MSG::default();
    while TIP_SLOT.load(Ordering::Relaxed) != 0 && IsWindow(hwnd).as_bool() {
        let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
        if got.0 == 0 {
            PostQuitMessage(msg.wParam.0 as i32);
            break;
        }
        if got.0 == -1 {
            startup_log("modal loop: GetMessageW error, dialog closes, app stays");
            break;
        }
        if !IsDialogMessageW(hwnd, &msg).as_bool() {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
    super::dialogs::modal_leave();
    let _ = EnableWindow(main, true);
    let _ = SetForegroundWindow(main);
    startup_log("tip of the day: dialog closed");
    Some(TIP_WANT_NEXT.load(Ordering::Relaxed))
}

unsafe fn build_tip(hwnd: HWND) {
    let tip_text = TIP_TEXT_SLOT.lock().map(|s| s.clone()).unwrap_or_default();
    // Bordered white box (client 9,14 .. 355,201) like the reference.
    let _ = ctl(
        hwnd,
        w!("STATIC"),
        "",
        WINDOW_STYLE(SS_WHITEFRAME),
        0,
        9,
        14,
        346,
        187,
    );
    let bar = ctl(
        hwnd,
        w!("STATIC"),
        "Did you know...",
        WINDOW_STYLE(SS_LEFT) | WS_BORDER,
        0,
        40,
        36,
        304,
        20,
    );
    let _ = bar;
    let text = ctl(
        hwnd,
        w!("STATIC"),
        &tip_text,
        WINDOW_STYLE(SS_LEFT),
        TIP_TEXT,
        36,
        68,
        304,
        120,
    );
    let _ = text;
    chk(hwnd, "Show Tips on Startup", TIP_SHOW, 10, 232, 150);
    set_checked(item(hwnd, TIP_SHOW), settings().show_tips);
    obtn(hwnd, "Next Tip", TIP_NEXT, 173, 228, 80, false);
    obtn(hwnd, "Close", TIP_CLOSE, 268, 228, 84, true);
}

/// Own bulb drawing: yellow glass, grey base (reference shows a
/// light-bulb icon left of the "Did you know..." bar).
unsafe fn paint_bulb(hdc: HDC, x: i32, y: i32) {
    let glass = CreateSolidBrush(hexc(0xFFD94A));
    let old = SelectObject(hdc, HGDIOBJ(glass.0));
    let _ = Ellipse(hdc, x, y, x + 22, y + 22);
    let _ = SelectObject(hdc, old);
    let _ = DeleteObject(HGDIOBJ(glass.0));
    let base = CreateSolidBrush(hexc(0x9A9A9A));
    let _ = FillRect(
        hdc,
        &RECT {
            left: x + 7,
            top: y + 22,
            right: x + 15,
            bottom: y + 30,
        },
        base,
    );
    let _ = DeleteObject(HGDIOBJ(base.0));
}

unsafe extern "system" fn tip_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(r) = flow_tail(&TIP_SLOT, hwnd, msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_bulb(hdc, 14, 30);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            match id {
                TIP_SHOW => {
                    let mut s = settings();
                    s.show_tips = checked(item(hwnd, TIP_SHOW));
                    let _ = super::save_ui_settings(s);
                }
                TIP_NEXT => {
                    TIP_WANT_NEXT.store(true, Ordering::Relaxed);
                    let _ = DestroyWindow(hwnd);
                }
                TIP_CLOSE => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------------
// First-run browser extension install
// ---------------------------------------------------------------------

const BROWSER_INSTALL_BASE: usize = 9501; // + index
const BROWSER_CLOSE: usize = 9520;
static BROWSER_SLOT: AtomicUsize = AtomicUsize::new(0);
static BROWSER_ROWS: Mutex<Vec<(crate::browser_detect::DetectedBrowser, std::path::PathBuf)>> =
    Mutex::new(Vec::new());
static BROWSER_CLICKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// List detected browsers with an Install button each. Install
/// launches that browser at its extensions page (Firefox: with the
/// .xpi) — the browser itself asks the user to confirm, because
/// silent installs are only possible under enterprise policy.
/// Returns the names the user clicked Install for.
pub(crate) unsafe fn show_browser_install(
    detected: &[crate::browser_detect::DetectedBrowser],
    exe_dir: &std::path::Path,
) -> Vec<String> {
    register_dialog_class(w!("JDMBrowsers"), Some(browser_proc));
    if let Ok(mut rows) = BROWSER_ROWS.lock() {
        *rows = detected
            .iter()
            .cloned()
            .map(|b| (b, exe_dir.to_path_buf()))
            .collect();
    }
    if let Ok(mut clicked) = BROWSER_CLICKED.lock() {
        clicked.clear();
    }
    let height = 150 + detected.len() as i32 * 56;
    let main = MAIN_HWND();
    let hwnd = open_built(
        &BROWSER_SLOT,
        w!("JDMBrowsers"),
        "Install the JDM browser extension",
        560,
        height,
        build_browser_install,
    );
    if hwnd.is_invalid() || !IsWindow(hwnd).as_bool() {
        BROWSER_SLOT.store(0, Ordering::Relaxed);
        return Vec::new();
    }
    let mut mrc = RECT::default();
    let mut drc = RECT::default();
    if GetWindowRect(main, &mut mrc).is_ok() && GetWindowRect(hwnd, &mut drc).is_ok() {
        let (dw, dh) = (drc.right - drc.left, drc.bottom - drc.top);
        let x = mrc.left + ((mrc.right - mrc.left) - dw) / 2;
        let y = mrc.top + ((mrc.bottom - mrc.top) - dh) / 2;
        let _ = SetWindowPos(hwnd, HWND_TOP, x.max(0), y.max(0), 0, 0, SWP_NOSIZE);
    }
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(item(hwnd, BROWSER_CLOSE));
    startup_log("browser prompt: dialog shown");
    let _ = EnableWindow(main, false);
    super::dialogs::modal_enter();
    let mut msg = MSG::default();
    while BROWSER_SLOT.load(Ordering::Relaxed) != 0 && IsWindow(hwnd).as_bool() {
        let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
        if got.0 == 0 {
            PostQuitMessage(msg.wParam.0 as i32);
            break;
        }
        if got.0 == -1 {
            startup_log("modal loop: GetMessageW error, dialog closes, app stays");
            break;
        }
        if !IsDialogMessageW(hwnd, &msg).as_bool() {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
    super::dialogs::modal_leave();
    let _ = EnableWindow(main, true);
    let _ = SetForegroundWindow(main);
    BROWSER_CLICKED
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

unsafe fn build_browser_install(hwnd: HWND) {
    let rows = BROWSER_ROWS.lock().map(|r| r.clone()).unwrap_or_default();
    let _ = ctl(
        hwnd,
        w!("STATIC"),
        "JDM found these browsers on your PC. Install the extension in each one you use, so downloads and videos are captured automatically. The native host is already registered.",
        WINDOW_STYLE(SS_LEFT),
        0,
        14,
        10,
        520,
        42,
    );
    for (i, (browser, exe_dir)) in rows.iter().enumerate() {
        let y = 58 + i as i32 * 56;
        let _ = ctl(
            hwnd,
            w!("STATIC"),
            browser.name,
            WINDOW_STYLE(SS_LEFT),
            0,
            14,
            y,
            180,
            16,
        );
        let detail = match crate::browser_detect::install_action(browser.kind, exe_dir) {
            crate::browser_detect::InstallAction::OpenExtensionsPage { folder, .. } => {
                format!("Load unpacked and select this folder: {}", folder.display())
            }
            crate::browser_detect::InstallAction::OpenPackage { package, folder } => {
                format!(
                    "Opens: {}  (unpacked folder: {})",
                    package.display(),
                    folder.display()
                )
            }
        };
        let _ = ctl(
            hwnd,
            w!("STATIC"),
            &detail,
            WINDOW_STYLE(SS_LEFT),
            0,
            14,
            y + 18,
            420,
            28,
        );
        obtn(
            hwnd,
            "Install",
            BROWSER_INSTALL_BASE + i,
            452,
            y + 4,
            84,
            i == 0,
        );
    }
    let close_y = 66 + rows.len() as i32 * 56;
    obtn(
        hwnd,
        "Close",
        BROWSER_CLOSE,
        452,
        close_y,
        84,
        rows.is_empty(),
    );
}

unsafe extern "system" fn browser_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(r) = flow_tail(&BROWSER_SLOT, hwnd, msg, wparam, lparam) {
        return r;
    }
    if msg == WM_COMMAND {
        let id = wparam.0 & 0xffff;
        if id == BROWSER_CLOSE {
            let _ = DestroyWindow(hwnd);
        } else if (BROWSER_INSTALL_BASE..BROWSER_INSTALL_BASE + 16).contains(&id) {
            let idx = id - BROWSER_INSTALL_BASE;
            let row = BROWSER_ROWS
                .lock()
                .ok()
                .and_then(|rows| rows.get(idx).cloned());
            if let Some((browser, exe_dir)) = row {
                let (arg, folder) =
                    match crate::browser_detect::install_action(browser.kind, &exe_dir) {
                        crate::browser_detect::InstallAction::OpenExtensionsPage {
                            page,
                            folder,
                            ..
                        } => (page.to_string(), folder),
                        crate::browser_detect::InstallAction::OpenPackage { package, folder } => {
                            (package.to_string_lossy().to_string(), folder)
                        }
                    };
                // Open the unpacked folder in Explorer too, so the
                // owner can see/select it for Load unpacked (he could
                // not find the extension, 2026-12-30).
                if folder.exists() {
                    let fw = wide(&folder.to_string_lossy());
                    let _ = ShellExecuteW(
                        hwnd,
                        w!("open"),
                        PCWSTR(fw.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                }
                startup_log(&format!("browser prompt: install clicked {}", browser.name));
                match std::process::Command::new(&browser.exe_path)
                    .arg(&arg)
                    .spawn()
                {
                    Ok(_) => {
                        if let Ok(mut clicked) = BROWSER_CLICKED.lock() {
                            clicked.push(browser.name.to_string());
                        }
                        super::message(
                            hwnd,
                            "JDM browser extension",
                            crate::browser_detect::instruction(browser.kind),
                        );
                    }
                    Err(e) => {
                        super::message_error(
                            hwnd,
                            "JDM browser extension",
                            &format!("Could not start {}: {e}", browser.name),
                        );
                    }
                }
            }
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------------
// Download complete
// ---------------------------------------------------------------------

const DONE_OPEN: usize = 9401;
const DONE_FOLDER: usize = 9402;
const DONE_CLOSE: usize = 9403;
static DONE_SLOT: AtomicUsize = AtomicUsize::new(0);
static DONE_PATH: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));

/// "Download complete": JDM icon, file name, Open / Open Folder / Close.
pub(crate) unsafe fn show_complete(file_name: &str, folder: &str) {
    register_dialog_class(w!("JDMComplete"), Some(complete_proc));
    // R6 (BUG-FN-18): the single shared window used to keep the old
    // label while Open launched the new file. Close it and open a
    // fresh one built for the new file instead.
    let existing = HWND(DONE_SLOT.load(Ordering::Relaxed) as *mut _);
    if !existing.is_invalid() && IsWindow(existing).as_bool() {
        let _ = DestroyWindow(existing);
    }
    if let Ok(mut slot) = DONE_PATH.lock() {
        *slot = (file_name.to_string(), folder.to_string());
    }
    let _ = open_built(
        &DONE_SLOT,
        w!("JDMComplete"),
        "Download complete",
        420,
        176,
        build_complete,
    );
}

unsafe fn build_complete(hwnd: HWND) {
    let (file_name, folder) = DONE_PATH.lock().map(|p| p.clone()).unwrap_or_default();
    let _ = folder;
    let name = if file_name.len() > 60 {
        // R6 (BUG-FN-20): cut at a character boundary — the old byte
        // fallback could panic on multi-byte names (panic = abort).
        format!(
            "{}...",
            crate::dialog_logic::truncate_at_boundary(&file_name, 57)
        )
    } else {
        file_name.to_string()
    };
    lbl(hwnd, &name, 64, 16, 336, false);
    lbl(hwnd, "Download complete", 64, 36, 336, false);
    obtn(hwnd, "Open", DONE_OPEN, 134, 72, 80, true);
    obtn(hwnd, "Open Folder", DONE_FOLDER, 222, 72, 90, false);
    obtn(hwnd, "Close", DONE_CLOSE, 320, 72, 80, false);
}

unsafe extern "system" fn complete_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(r) = flow_tail(&DONE_SLOT, hwnd, msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let _ = DrawIconEx(hdc, 14, 14, app_icon(), 40, 40, 0, None, DI_NORMAL);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let (name, folder) = DONE_PATH.lock().map(|p| p.clone()).unwrap_or_default();
            let full = std::path::Path::new(&folder)
                .join(&name)
                .to_string_lossy()
                .into_owned();
            match id {
                DONE_OPEN => open_path(&full, false),
                DONE_FOLDER => open_path(&full, true),
                DONE_CLOSE => {}
                _ => return LRESULT(0),
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
