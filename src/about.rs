//! A small, hand-drawn "About InstMeter" window.
//!
//! Everything is painted with GDI so the app stays dependency-free. The layout
//! follows the Windows 11 look: Segoe UI, generous spacing, one accent colour,
//! flat surfaces and no decorative noise.

use crate::sys;
use std::sync::atomic::{AtomicI32, Ordering};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW,
            EndPaint, FillRect, GetDC, GetDeviceCaps, GetTextExtentPoint32W, InvalidateRect,
            ReleaseDC, RoundRect, ScreenToClient, SelectObject, SetBkMode, SetTextColor,
            CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
            DRAW_TEXT_FORMAT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
            FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HDC, HFONT, HGDIOBJ, LOGPIXELSY,
            OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DrawIconEx, GetClientRect,
                GetCursorPos, GetSystemMetrics, GetWindowRect, LoadCursorW, RegisterClassW,
                SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow, CW_USEDEFAULT, DI_NORMAL,
                IDC_ARROW, IDC_HAND, SM_CXICON, SM_CXSCREEN, SM_CYSCREEN, SWP_NOSIZE, SWP_NOZORDER,
                SW_HIDE, SW_SHOW, SW_SHOWNORMAL, WINDOW_EX_STYLE, WM_CLOSE, WM_ERASEBKGND,
                WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WNDCLASSW,
                WS_CAPTION, WS_OVERLAPPED, WS_SYSMENU,
            },
        },
    },
};

const CLASS_NAME: PCWSTR = w!("InstMeterAboutWindow");
const TITLE: PCWSTR = w!("About InstMeter");
const REPO_URL: &str = "https://github.com/pixcapsoft/InstMeter";
const REPO_LABEL: &str = "github.com/pixcapsoft/InstMeter";
const VERSION: &str = env!("CARGO_PKG_VERSION");

const CLIENT_WIDTH: i32 = 460;
const CLIENT_HEIGHT: i32 = 320;

/// Which interactive element the mouse is over.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    None = 0,
    Link = 1,
    Github = 2,
    Close = 3,
}

static HOVER: AtomicI32 = AtomicI32::new(0);

pub fn create() -> windows::core::Result<HWND> {
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(hinstance.0),
            hIcon: sys::app_icon(GetSystemMetrics(SM_CXICON)),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: CLIENT_WIDTH,
            bottom: CLIENT_HEIGHT,
        };
        AdjustWindowRectEx(&mut rect, style, false, WINDOW_EX_STYLE(0))?;

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            TITLE,
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
            None,
            Some(HINSTANCE(hinstance.0)),
            None,
        )?;
        sys::apply_window_icon(hwnd);
        Ok(hwnd)
    }
}

pub fn show(hwnd: HWND) {
    unsafe {
        HOVER.store(Hit::None as i32, Ordering::Relaxed);
        center(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe fn center(hwnd: HWND) {
    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_err() {
        return;
    }
    let width = rc.right - rc.left;
    let height = rc.bottom - rc.top;
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);
    let x = ((screen_w - width) / 2).max(0);
    let y = ((screen_h - height) / 2).max(0);
    let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
}

// ---------------------------------------------------------------------------
// Painting
// ---------------------------------------------------------------------------

struct Palette {
    background: COLORREF,
    title: COLORREF,
    body: COLORREF,
    muted: COLORREF,
    divider: COLORREF,
    accent: COLORREF,
    accent_soft: COLORREF,
    button: COLORREF,
    button_hover: COLORREF,
    button_text: COLORREF,
    ghost_border: COLORREF,
    ghost_hover: COLORREF,
    ghost_text: COLORREF,
}

fn palette(light: bool) -> Palette {
    if light {
        Palette {
            background: rgb(247, 248, 250),
            title: rgb(23, 25, 31),
            body: rgb(60, 65, 75),
            muted: rgb(108, 115, 130),
            divider: rgb(226, 229, 235),
            accent: rgb(31, 95, 214),
            accent_soft: rgb(222, 232, 250),
            button: rgb(31, 95, 214),
            button_hover: rgb(24, 82, 190),
            button_text: rgb(255, 255, 255),
            ghost_border: rgb(203, 208, 218),
            ghost_hover: rgb(234, 236, 241),
            ghost_text: rgb(45, 49, 60),
        }
    } else {
        Palette {
            background: rgb(23, 25, 31),
            title: rgb(242, 244, 248),
            body: rgb(198, 204, 216),
            muted: rgb(135, 142, 156),
            divider: rgb(45, 49, 60),
            accent: rgb(110, 160, 255),
            accent_soft: rgb(33, 48, 74),
            button: rgb(58, 112, 230),
            button_hover: rgb(76, 130, 244),
            button_text: rgb(255, 255, 255),
            ghost_border: rgb(58, 63, 76),
            ghost_hover: rgb(33, 36, 44),
            ghost_text: rgb(216, 221, 231),
        }
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | ((g as u32) << 8) | ((b as u32) << 16))
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = point(lparam);
            let (width, height) = client_size(hwnd);
            let hit = hit_test(x, y, width, height);
            if HOVER.swap(hit as i32, Ordering::Relaxed) != hit as i32 {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            set_cursor(hit);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
                let (width, height) = client_size(hwnd);
                let hit = hit_test(pt.x, pt.y, width, height);
                if hit != Hit::None {
                    set_cursor(hit);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONUP => {
            let (x, y) = point(lparam);
            let (width, height) = client_size(hwnd);
            match hit_test(x, y, width, height) {
                Hit::Link | Hit::Github => open_repo(),
                Hit::Close => {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                Hit::None => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let (width, height) = client_size(hwnd);
    draw(hdc, width, height);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn draw(hdc: HDC, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }

    let dpi = dpi();
    let p = palette(sys::app_is_light());
    let pad = s(28, dpi);
    let hover = HOVER.load(Ordering::Relaxed);

    fill(hdc, &rect(0, 0, width, height), p.background);
    SetBkMode(hdc, TRANSPARENT);

    // App icon.
    let icon_px = s(56, dpi);
    let icon = sys::app_icon(icon_px);
    if !icon.0.is_null() {
        let _ = DrawIconEx(
            hdc,
            pad,
            s(26, dpi),
            icon,
            icon_px,
            icon_px,
            0,
            None,
            DI_NORMAL,
        );
    }

    let title_font = font(dpi, 22.0, true);
    let body_font = font(dpi, 10.0, false);
    let small_font = font(dpi, 9.0, false);
    let label_font = font(dpi, 8.0, true);
    let button_font = font(dpi, 9.5, true);

    let text_x = pad + s(72, dpi);

    text(
        hdc,
        "InstMeter",
        &rect(text_x, s(20, dpi), width - pad, s(60, dpi)),
        title_font,
        p.title,
        DT_LEFT,
    );
    text(
        hdc,
        "Live network speed meter in the Windows system tray",
        &rect(text_x, s(60, dpi), width - pad, s(80, dpi)),
        body_font,
        p.body,
        DT_LEFT,
    );

    // Version pill.
    let pill = rect(
        width - pad - s(66, dpi),
        s(28, dpi),
        width - pad,
        s(50, dpi),
    );
    rounded(hdc, &pill, s(11, dpi), p.accent_soft, p.accent_soft);
    text(
        hdc,
        &format!("v{VERSION}"),
        &pill,
        small_font,
        p.accent,
        DT_CENTER,
    );

    // Divider.
    fill(
        hdc,
        &rect(pad, s(120, dpi), width - pad, s(121, dpi)),
        p.divider,
    );

    text(
        hdc,
        "CREDITS",
        &rect(pad, s(136, dpi), width - pad, s(152, dpi)),
        label_font,
        p.muted,
        DT_LEFT,
    );
    text(
        hdc,
        "Designed and built by PixCapSoft. Free and Open-Source.",
        &rect(pad, s(158, dpi), width - pad, s(180, dpi)),
        body_font,
        p.title,
        DT_LEFT,
    );

    let link = link_rect(width, dpi);
    let link_color = if hover == Hit::Link as i32 {
        p.button_hover
    } else {
        p.accent
    };
    text(hdc, REPO_LABEL, &link, body_font, link_color, DT_LEFT);
    if hover == Hit::Link as i32 {
        let link_width = text_width(hdc, REPO_LABEL, body_font);
        fill(
            hdc,
            &rect(
                link.left,
                link.bottom - s(2, dpi),
                link.left + link_width,
                link.bottom,
            ),
            link_color,
        );
    }

    text(
        hdc,
        "MIT License   \u{00b7}   \u{00a9} 2026 PixcapSoft",
        &rect(pad, s(206, dpi), width - pad, s(226, dpi)),
        small_font,
        p.muted,
        DT_LEFT,
    );

    let (github, close) = buttons(width, height, dpi);

    let primary = if hover == Hit::Github as i32 {
        p.button_hover
    } else {
        p.button
    };
    rounded(hdc, &github, s(8, dpi), primary, primary);
    text(
        hdc,
        "View Source-Code",
        &github,
        button_font,
        p.button_text,
        DT_CENTER,
    );

    let ghost_fill = if hover == Hit::Close as i32 {
        p.ghost_hover
    } else {
        p.background
    };
    rounded(hdc, &close, s(8, dpi), ghost_fill, p.ghost_border);
    text(hdc, "Close", &close, button_font, p.ghost_text, DT_CENTER);

    text(
        hdc,
        "Built with Rust  \u{00b7}  Win32",
        &rect(pad, github.top, github.left - s(12, dpi), github.bottom),
        small_font,
        p.muted,
        DT_LEFT,
    );

    for handle in [title_font, body_font, small_font, label_font, button_font] {
        if !handle.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(handle.0));
        }
    }
}

// ---------------------------------------------------------------------------
// Layout and hit testing
// ---------------------------------------------------------------------------

fn s(value: i32, dpi: i32) -> i32 {
    (f64::from(value) * f64::from(dpi) / 96.0).round() as i32
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

fn link_rect(width: i32, dpi: i32) -> RECT {
    rect(s(28, dpi), s(182, dpi), width - s(28, dpi), s(204, dpi))
}

fn buttons(width: i32, height: i32, dpi: i32) -> (RECT, RECT) {
    let pad = s(28, dpi);
    let button_height = s(36, dpi);
    let top = height - pad - button_height;
    let close_width = s(84, dpi);
    let primary_width = s(150, dpi);
    let close = rect(
        width - pad - close_width,
        top,
        width - pad,
        top + button_height,
    );
    let primary = rect(
        close.left - s(12, dpi) - primary_width,
        top,
        close.left - s(12, dpi),
        top + button_height,
    );
    (primary, close)
}

fn hit_test(x: i32, y: i32, width: i32, height: i32) -> Hit {
    let dpi = unsafe { dpi() };
    let (github, close) = buttons(width, height, dpi);
    if contains(&github, x, y) {
        return Hit::Github;
    }
    if contains(&close, x, y) {
        return Hit::Close;
    }
    if contains(&link_rect(width, dpi), x, y) {
        return Hit::Link;
    }
    Hit::None
}

fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

unsafe fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn point(lparam: LPARAM) -> (i32, i32) {
    let value = lparam.0 as u32;
    (
        (value & 0xFFFF) as i16 as i32,
        ((value >> 16) & 0xFFFF) as i16 as i32,
    )
}

unsafe fn dpi() -> i32 {
    let hdc = GetDC(None);
    if hdc.0.is_null() {
        return 96;
    }
    let value = GetDeviceCaps(Some(hdc), LOGPIXELSY);
    ReleaseDC(None, hdc);
    if value > 0 {
        value
    } else {
        96
    }
}

unsafe fn set_cursor(hit: Hit) {
    let id = if hit == Hit::None {
        IDC_ARROW
    } else {
        IDC_HAND
    };
    if let Ok(cursor) = LoadCursorW(None, id) {
        SetCursor(Some(cursor));
    }
}

unsafe fn open_repo() {
    let url: Vec<u16> = REPO_URL.encode_utf16().chain(std::iter::once(0)).collect();
    ShellExecuteW(
        None,
        w!("open"),
        PCWSTR(url.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOWNORMAL,
    );
}

// ---------------------------------------------------------------------------
// GDI helpers
// ---------------------------------------------------------------------------

unsafe fn fill(hdc: HDC, area: &RECT, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    FillRect(hdc, area, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

unsafe fn rounded(hdc: HDC, area: &RECT, radius: i32, fill_color: COLORREF, border: COLORREF) {
    let brush = CreateSolidBrush(fill_color);
    let pen = CreatePen(PS_SOLID, 1, border);
    let old_brush = SelectObject(hdc, HGDIOBJ(brush.0));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = RoundRect(
        hdc,
        area.left,
        area.top,
        area.right,
        area.bottom,
        radius,
        radius,
    );
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    let _ = DeleteObject(HGDIOBJ(pen.0));
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

unsafe fn text(
    hdc: HDC,
    value: &str,
    area: &RECT,
    font: HFONT,
    color: COLORREF,
    align: DRAW_TEXT_FORMAT,
) {
    if font.0.is_null() {
        return;
    }
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    SetTextColor(hdc, color);
    let mut buffer: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut rc = *area;
    DrawTextW(
        hdc,
        buffer.as_mut_slice(),
        &mut rc,
        align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
}

unsafe fn text_width(hdc: HDC, value: &str, font: HFONT) -> i32 {
    if font.0.is_null() {
        return 0;
    }
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    let buffer: Vec<u16> = value.encode_utf16().collect();
    let mut size = windows::Win32::Foundation::SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &buffer, &mut size);
    SelectObject(hdc, old);
    size.cx
}

unsafe fn font(dpi: i32, points: f64, semibold: bool) -> HFONT {
    let height = -((points * f64::from(dpi) / 72.0).round() as i32);
    CreateFontW(
        height,
        0,
        0,
        0,
        if semibold {
            FW_SEMIBOLD.0 as i32
        } else {
            FW_NORMAL.0 as i32
        },
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        u32::from(DEFAULT_PITCH.0 | FF_DONTCARE.0),
        w!("Segoe UI"),
    )
}
