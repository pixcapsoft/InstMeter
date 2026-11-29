use std::{collections::HashMap, fs, path::PathBuf};
use tauri_winrt_notification::{Duration, IconCrop, Toast};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, LoadImageW, SendMessageW, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON,
    LR_DEFAULTCOLOR, LR_SHARED, SM_CXICON, SM_CXSMICON, WM_SETICON,
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

use crate::usage::Date;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_NAME: &str = "InstMeter";
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// The .ico embedded by `build.rs` uses resource id 1 (winresource's default).
/// `MAKEINTRESOURCE(1)` is an integer id, not a real pointer, so the lint's
/// `ptr::dangling()` suggestion (which yields the type's alignment) is wrong.
#[allow(clippy::manual_dangling_ptr)]
const APP_ICON_ID: PCWSTR = PCWSTR(1 as *const u16);

// ---------------------------------------------------------------------------
// Network counters
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Adapter {
    /// Stable identifier (the adapter GUID) used in settings.
    pub id: String,
    pub name: String,
    pub hardware: bool,
}

#[derive(Clone, Default)]
pub struct NetSnapshot {
    /// Per-adapter cumulative byte counters, keyed by adapter GUID.
    pub counters: HashMap<String, (u64, u64)>,
    pub adapters: Vec<Adapter>,
}

fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn guid_string(g: &windows::core::GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

/// Snapshot of all connected interfaces. Loopback and filter drivers are
/// ignored. Tunnels/VPNs are included so the adapter picker can select them;
/// the "all physical" mode filters down to hardware adapters in the sampler.
pub fn net_snapshot() -> Option<NetSnapshot> {
    // MIB_IF_ROW2.InterfaceAndOperStatusFlags bit layout.
    const HARDWARE: u8 = 1 << 0;
    const FILTER: u8 = 1 << 1;
    const IF_TYPE_LOOPBACK: u32 = 24;
    const OPER_UP: i32 = 1;

    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).0 != 0 || table.is_null() {
            return None;
        }
        let rows =
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);

        let mut snapshot = NetSnapshot::default();
        for r in rows {
            let flags = r.InterfaceAndOperStatusFlags._bitfield;
            if r.OperStatus.0 != OPER_UP || r.Type == IF_TYPE_LOOPBACK || flags & FILTER != 0 {
                continue;
            }

            let id = guid_string(&r.InterfaceGuid);
            let alias = wide_to_string(&r.Alias);
            let name = if alias.is_empty() {
                wide_to_string(&r.Description)
            } else {
                alias
            };
            let hardware = flags & HARDWARE != 0;

            snapshot
                .counters
                .insert(id.clone(), (r.InOctets, r.OutOctets));
            snapshot.adapters.push(Adapter { id, name, hardware });
        }
        FreeMibTable(table as *const _);

        snapshot.adapters.sort_by(|a, b| {
            b.hardware
                .cmp(&a.hardware)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Some(snapshot)
    }
}

/// Local calendar date, used for daily / billing-cycle usage totals.
pub fn local_date() -> Date {
    let st = unsafe { GetLocalTime() };
    Date {
        year: i32::from(st.wYear),
        month: u32::from(st.wMonth),
        day: u32::from(st.wDay),
    }
}

// ---------------------------------------------------------------------------
// Autostart / theme / DPI
// ---------------------------------------------------------------------------

/// Add or remove the app from "Start with Windows" (current user, no admin needed).
pub fn set_autostart(on: bool) -> std::io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
    if on {
        let exe = std::env::current_exe()?;
        key.set_value(APP_NAME, &format!("\"{}\"", exe.display()))
    } else {
        match key.delete_value(APP_NAME) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}

/// True when the taskbar uses the light theme (so text must be dark).
pub fn taskbar_is_light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme"))
        .map(|v| v == 1)
        .unwrap_or(false)
}

/// Tray icon size in pixels for the current DPI (16 at 100%, 24 at 150%, 32 at 200%).
pub fn icon_size() -> u32 {
    (unsafe { GetSystemMetrics(SM_CXSMICON) } as u32).max(16)
}

/// True when apps use the light theme (so custom-drawn windows must be light).
pub fn app_is_light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v == 1)
        .unwrap_or(false)
}

/// Load the app icon from the executable's resources at the requested size.
/// Returns a null handle if the icon could not be loaded.
pub fn app_icon(size: i32) -> HICON {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return HICON(std::ptr::null_mut());
        };
        let hinst = Some(HINSTANCE(module.0));
        let load = |cx: i32, cy: i32| {
            LoadImageW(
                hinst,
                APP_ICON_ID,
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR | LR_SHARED,
            )
            .ok()
            .map(|handle| HICON(handle.0))
        };
        // Fall back to the default icon size if the .ico has no exact match.
        load(size, size)
            .or_else(|| load(0, 0))
            .unwrap_or(HICON(std::ptr::null_mut()))
    }
}

/// Give a window the InstMeter icon in its title bar and taskbar button.
pub fn apply_window_icon(hwnd: HWND) {
    unsafe {
        let small = GetSystemMetrics(SM_CXSMICON).max(16);
        let big = GetSystemMetrics(SM_CXICON).max(32);
        let icon = app_icon(small);
        if !icon.0.is_null() {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }
        let icon = app_icon(big);
        if !icon.0.is_null() {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Notification
// ---------------------------------------------------------------------------

/// Write the bundled icon to %APPDATA%\InstMeter\icon.png (toasts need a file on disk).
fn icon_file() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join("InstMeter");
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join("icon.png");
    let up_to_date = fs::metadata(&path)
        .map(|m| m.len() == ICON_PNG.len() as u64)
        .unwrap_or(false);
    if !up_to_date {
        fs::write(&path, ICON_PNG).ok()?;
    }
    Some(path)
}

/// One-time toast: "drag the icon out of the ^ menu". Returns true if a toast was sent.
pub fn show_pin_hint() -> bool {
    let icon = icon_file();

    // Unpackaged apps need an AppUserModelID entry so Windows shows our name + icon on the toast.
    if let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_NAME}"))
    {
        let _ = key.set_value("DisplayName", &"InstMeter");
        if let Some(p) = &icon {
            let _ = key.set_value("IconUri", &p.display().to_string());
        }
    }

    let show = |id: &str| {
        let mut toast = Toast::new(id)
            .title("InstMeter is running")
            .text1("Click the ^ in your taskbar, then drag the speed icon out so it stays visible.")
            .duration(Duration::Long)
            .sound(None);
        if let Some(p) = &icon {
            toast = toast.icon(p, IconCrop::Square, "InstMeter");
        }
        toast.show().is_ok()
    };
    // Falls back to the PowerShell app id if our own id is rejected.
    show(APP_NAME) || show(Toast::POWERSHELL_APP_ID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_formatting_is_stable() {
        let g = windows::core::GUID {
            data1: 0x1234_5678,
            data2: 0x9abc,
            data3: 0xdef0,
            data4: [1, 2, 3, 4, 5, 6, 7, 8],
        };
        assert_eq!(guid_string(&g), "12345678-9abc-def0-0102-030405060708");
    }

    #[test]
    fn wide_strings_stop_at_nul() {
        let buf = [b'H' as u16, b'i' as u16, 0, b'X' as u16];
        assert_eq!(wide_to_string(&buf), "Hi");
    }
}
