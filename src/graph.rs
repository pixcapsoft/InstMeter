use crate::{
    history::{History, Sample},
    render, sys,
};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc, Mutex, OnceLock,
};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
            GetStockObject, InvalidateRect, LineTo, MoveToEx, SelectObject, SetBkMode,
            SetTextColor, TextOutW, DEFAULT_GUI_FONT, HDC, HGDIOBJ, PAINTSTRUCT, PS_SOLID,
            TRANSPARENT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, GetClientRect, GetSystemMetrics,
            LoadCursorW, RegisterClassW, SetForegroundWindow, ShowWindow, CW_USEDEFAULT, IDC_ARROW,
            SM_CXICON, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WM_CLOSE, WM_ERASEBKGND, WM_PAINT,
            WNDCLASSW, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
        },
    },
};

const CLASS_NAME: windows::core::PCWSTR = w!("InstMeterHistoryWindow");

static HISTORY: OnceLock<Arc<Mutex<History>>> = OnceLock::new();
static RANGE_SECS: AtomicU32 = AtomicU32::new(300);

pub fn set_history(history: Arc<Mutex<History>>) {
    let _ = HISTORY.set(history);
}

pub fn set_range(seconds: u32) {
    RANGE_SECS.store(seconds.max(60), Ordering::Relaxed);
}

/// Create the (hidden) history window. It is shown from the tray menu.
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

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 460,
            bottom: 230,
        };
        AdjustWindowRectEx(&mut rect, style, false, WINDOW_EX_STYLE(0))?;

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            w!("InstMeter - History"),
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
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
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
        // We paint every pixel ourselves, so skipping the erase avoids flicker.
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    draw(hdc, rc.right - rc.left, rc.bottom - rc.top);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn draw(hdc: HDC, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }

    let background = CreateSolidBrush(rgb(22, 24, 30));
    let client = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    FillRect(hdc, &client, background);
    let _ = DeleteObject(HGDIOBJ(background.0));

    let font = SelectObject(hdc, GetStockObject(DEFAULT_GUI_FONT));
    SetBkMode(hdc, TRANSPARENT);

    let range = RANGE_SECS.load(Ordering::Relaxed).max(60);
    SetTextColor(hdc, rgb(230, 233, 240));
    text(
        hdc,
        16,
        12,
        &format!("Network history  -  last {}", range_label(range)),
    );

    let plot = RECT {
        left: 56,
        top: 46,
        right: (width - 16).max(57),
        bottom: (height - 46).max(47),
    };
    if plot.right <= plot.left || plot.bottom <= plot.top {
        SelectObject(hdc, font);
        return;
    }

    // Grid lines and axes.
    let grid = CreatePen(PS_SOLID, 1, rgb(45, 49, 60));
    let old_pen = SelectObject(hdc, HGDIOBJ(grid.0));
    for i in 0..=4 {
        let y = plot.bottom - (plot.bottom - plot.top) * i / 4;
        let _ = MoveToEx(hdc, plot.left, y, None);
        let _ = LineTo(hdc, plot.right, y);
    }
    let _ = MoveToEx(hdc, plot.left, plot.bottom, None);
    let _ = LineTo(hdc, plot.left, plot.top);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(grid.0));

    let (samples, max, now) = history_data(range, plot.right - plot.left);
    SetTextColor(hdc, rgb(150, 155, 168));
    text(
        hdc,
        6,
        plot.top - 14,
        &format!("{}/s", render::bytes(max.round() as u64)),
    );
    text(hdc, 38, plot.bottom - 14, "0");

    if samples.is_empty() {
        SetTextColor(hdc, rgb(150, 155, 168));
        text(
            hdc,
            plot.left + 20,
            (plot.top + plot.bottom) / 2 - 6,
            "Collecting data...",
        );
    } else {
        let start = now - f64::from(range);
        let span = f64::from(range);
        plot_series(hdc, &plot, &samples, start, span, max, false);
        plot_series(hdc, &plot, &samples, start, span, max, true);
    }

    // Legend.
    let legend_y = height - 24;
    let down_brush = CreateSolidBrush(rgb(240, 242, 248));
    let up_brush = CreateSolidBrush(rgb(255, 170, 60));
    let down_swatch = RECT {
        left: 16,
        top: legend_y + 2,
        right: 26,
        bottom: legend_y + 12,
    };
    let up_swatch = RECT {
        left: 116,
        top: legend_y + 2,
        right: 126,
        bottom: legend_y + 12,
    };
    FillRect(hdc, &down_swatch, down_brush);
    FillRect(hdc, &up_swatch, up_brush);
    let _ = DeleteObject(HGDIOBJ(down_brush.0));
    let _ = DeleteObject(HGDIOBJ(up_brush.0));

    SetTextColor(hdc, rgb(220, 223, 230));
    text(hdc, 32, legend_y, "Download");
    SetTextColor(hdc, rgb(255, 190, 100));
    text(hdc, 132, legend_y, "Upload");

    SelectObject(hdc, font);
}

fn history_data(range: u32, buckets: i32) -> (Vec<Sample>, f64, f64) {
    let Some(history) = HISTORY.get() else {
        return (Vec::new(), 1.0, 0.0);
    };
    let history = history.lock().unwrap();
    let now = history.last_t().unwrap_or(0.0);
    let samples = history.buckets(now, f64::from(range), buckets.max(1) as usize);
    let max = samples
        .iter()
        .fold(0.0_f64, |m, s| m.max(s.down).max(s.up))
        .max(1.0);
    (samples, max, now)
}

unsafe fn plot_series(
    hdc: HDC,
    plot: &RECT,
    samples: &[Sample],
    start: f64,
    span: f64,
    max: f64,
    up: bool,
) {
    let color = if up {
        rgb(255, 170, 60)
    } else {
        rgb(240, 242, 248)
    };
    let pen = CreatePen(PS_SOLID, 2, color);
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));

    let width = f64::from(plot.right - plot.left);
    let height = f64::from(plot.bottom - plot.top);
    let mut first = true;
    for sample in samples {
        let value = if up { sample.up } else { sample.down };
        let x = plot.left + (((sample.t - start) / span) * width).round() as i32;
        let y = plot.bottom - ((value / max) * height).round() as i32;
        let x = x.clamp(plot.left, plot.right);
        let y = y.clamp(plot.top, plot.bottom);
        if first {
            let _ = MoveToEx(hdc, x, y, None);
            first = false;
        } else {
            let _ = LineTo(hdc, x, y);
        }
    }

    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

unsafe fn text(hdc: HDC, x: i32, y: i32, value: &str) {
    let utf16: Vec<u16> = value.encode_utf16().collect();
    let _ = TextOutW(hdc, x, y, &utf16);
}

fn range_label(seconds: u32) -> String {
    match seconds {
        300 => "5 minutes".to_string(),
        1800 => "30 minutes".to_string(),
        3600 => "1 hour".to_string(),
        21_600 => "6 hours".to_string(),
        s if s >= 3600 => format!("{} hours", s / 3600),
        s => format!("{} minutes", s.div_ceil(60)),
    }
}
