#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod graph;
mod history;
mod logging;
mod render;
mod settings;
mod sys;
mod usage;

use history::History;
use render::{compact, full, Dir};
use settings::{HistoryRange, Mode, Settings, Unit};
use std::{
    collections::{HashMap, VecDeque},
    error::Error,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tray_icon::{
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    Icon, TrayIconBuilder,
};
use windows::{
    core::w,
    Win32::{
        Foundation::{GetLastError, SetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, WIN32_ERROR},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, PostQuitMessage, SetProcessDPIAware, SetTimer,
            TranslateMessage, MSG, WM_TIMER,
        },
    },
};

/// Latest measured speeds in bytes/s, shared between the sampler thread and the UI thread.
#[derive(Default)]
struct Speed {
    down: AtomicU64,
    up: AtomicU64,
}

impl Speed {
    fn get(&self) -> (f64, f64) {
        (
            f64::from_bits(self.down.load(Ordering::Relaxed)),
            f64::from_bits(self.up.load(Ordering::Relaxed)),
        )
    }
}

/// Keep a second launch from creating a second tray icon. The handle is held
/// for the lifetime of the process (Windows releases it on exit).
fn single_instance() -> windows::core::Result<Option<HANDLE>> {
    unsafe {
        SetLastError(WIN32_ERROR(0));
        let handle = CreateMutexW(None, false, w!("Local\\InstMeter.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            Ok(None)
        } else {
            Ok(Some(handle))
        }
    }
}

/// Pick the adapters the sampler should sum.
fn select_counters(
    snapshot: &sys::NetSnapshot,
    adapter: Option<&str>,
) -> HashMap<String, (u64, u64)> {
    if let Some(id) = adapter {
        return snapshot
            .counters
            .iter()
            .filter(|(key, _)| key.as_str() == id)
            .map(|(key, value)| (key.clone(), *value))
            .collect();
    }

    // Default: physical adapters only, so VPN / Hyper-V / WSL don't double count.
    let hardware: HashMap<_, _> = snapshot
        .counters
        .iter()
        .filter(|(id, _)| snapshot.adapters.iter().any(|a| a.hardware && &a.id == *id))
        .map(|(key, value)| (key.clone(), *value))
        .collect();
    if hardware.is_empty() {
        snapshot.counters.clone()
    } else {
        hardware
    }
}

/// Measure traffic on its own thread so UI work (menus, redraws) never skews the timing.
/// Samples every 250 ms and reports the average over the last ~1 s: smooth, but it
/// drops to a true 0 as soon as traffic stops.
fn spawn_sampler(
    speed: Arc<Speed>,
    cfg: Arc<Mutex<Settings>>,
    usage: Arc<Mutex<usage::Usage>>,
    history: Arc<Mutex<History>>,
) {
    thread::spawn(move || {
        const TICK: Duration = Duration::from_millis(250);
        const WINDOW: f64 = 1.0;
        const SAVE_EVERY: Duration = Duration::from_secs(30);

        let start = Instant::now();
        let mut prev: HashMap<String, (u64, u64)> = HashMap::new();
        let mut last = Instant::now();
        let mut win: VecDeque<(f64, u64, u64)> = VecDeque::new(); // (seconds, rx bytes, tx bytes)
        let mut last_save = Instant::now();

        loop {
            thread::sleep(TICK);
            let Some(snapshot) = sys::net_snapshot() else {
                continue;
            };
            let now = Instant::now();
            let dt = now.duration_since(last).as_secs_f64();
            last = now;

            let (adapter, reset_day) = {
                let c = cfg.lock().unwrap();
                (c.adapter.clone(), c.reset_day)
            };
            let selected = select_counters(&snapshot, adapter.as_deref());

            // Per-adapter deltas. Adapters that just appeared (or reset) are skipped for
            // one tick instead of producing a huge bogus spike.
            let (mut rx, mut tx) = (0u64, 0u64);
            for (id, (i, o)) in &selected {
                if let Some((pi, po)) = prev.get(id) {
                    rx += i.saturating_sub(*pi);
                    tx += o.saturating_sub(*po);
                }
            }
            // Track every adapter, not just the selected ones, so changing the
            // selection does not create a spike from stale counters.
            prev = snapshot.counters;

            win.push_back((dt, rx, tx));
            while win.len() > 1 && win.iter().map(|w| w.0).sum::<f64>() - win[0].0 >= WINDOW {
                win.pop_front();
            }
            let secs: f64 = win.iter().map(|w| w.0).sum::<f64>().max(0.001);
            let down = win.iter().map(|w| w.1).sum::<u64>() as f64 / secs;
            let up = win.iter().map(|w| w.2).sum::<u64>() as f64 / secs;
            speed.down.store(down.to_bits(), Ordering::Relaxed);
            speed.up.store(up.to_bits(), Ordering::Relaxed);

            history
                .lock()
                .unwrap()
                .push(start.elapsed().as_secs_f64(), down, up);

            let mut usage = usage.lock().unwrap();
            usage.record(rx, tx, sys::local_date(), reset_day);
            if last_save.elapsed() >= SAVE_EVERY {
                usage.save();
                last_save = Instant::now();
            }
        }
    });
}

/// Build the icon + tooltip for the current speeds (bytes/s), settings and totals.
fn frame(down: f64, up: f64, cfg: &Settings, usage: &usage::Usage) -> (Icon, String) {
    let u = cfg.unit;
    let (lines, mut tip) = match cfg.mode {
        Mode::Both => (
            vec![(compact(down, u), Dir::Down), (compact(up, u), Dir::Up)],
            format!("↓ {}\n↑ {}", full(down, u), full(up, u)),
        ),
        Mode::Down => (
            vec![(compact(down, u), Dir::Down)],
            format!("↓ {}", full(down, u)),
        ),
        Mode::Up => (
            vec![(compact(up, u), Dir::Up)],
            format!("↑ {}", full(up, u)),
        ),
    };
    tip.push_str(&format!(
        "\nToday  ↓ {}  ↑ {}",
        render::bytes(usage.today_down),
        render::bytes(usage.today_up)
    ));
    tip.push_str(&format!(
        "\nMonth  ↓ {}  ↑ {}",
        render::bytes(usage.month_down),
        render::bytes(usage.month_up)
    ));
    (
        render::icon(&lines, sys::icon_size(), sys::taskbar_is_light()),
        tip,
    )
}

struct MenuState {
    menu: Menu,
    units: Vec<(CheckMenuItem, Unit)>,
    modes: Vec<(CheckMenuItem, Mode)>,
    autostart: CheckMenuItem,
    reset_days: Vec<(CheckMenuItem, u8)>,
    adapter_all: CheckMenuItem,
    adapter_menu: Submenu,
    adapter_items: Vec<(CheckMenuItem, Option<String>)>,
    history_ranges: Vec<(CheckMenuItem, HistoryRange)>,
}

impl MenuState {
    fn new(cfg: &Settings) -> Result<Self, Box<dyn Error>> {
        let units: Vec<(CheckMenuItem, Unit)> = [
            ("unit_auto", "Auto", Unit::Auto),
            ("unit_kb", "KB/s", Unit::Kb),
            ("unit_mb", "MB/s", Unit::Mb),
            ("unit_mbit", "Mbit/s (Mbps)", Unit::Mbit),
        ]
        .into_iter()
        .map(|(id, label, unit)| {
            (
                CheckMenuItem::with_id(id, label, true, cfg.unit == unit, None),
                unit,
            )
        })
        .collect();

        let modes: Vec<(CheckMenuItem, Mode)> = [
            ("mode_both", "Download + Upload", Mode::Both),
            ("mode_down", "Download only", Mode::Down),
            ("mode_up", "Upload only", Mode::Up),
        ]
        .into_iter()
        .map(|(id, label, mode)| {
            (
                CheckMenuItem::with_id(id, label, true, cfg.mode == mode, None),
                mode,
            )
        })
        .collect();

        let reset_days: Vec<(CheckMenuItem, u8)> = (1..=28)
            .map(|day| {
                (
                    CheckMenuItem::with_id(
                        format!("reset:{day}"),
                        day.to_string(),
                        true,
                        cfg.reset_day == day,
                        None,
                    ),
                    day,
                )
            })
            .collect();

        let history_ranges: Vec<(CheckMenuItem, HistoryRange)> = [
            ("history_5m", HistoryRange::FiveMinutes),
            ("history_30m", HistoryRange::ThirtyMinutes),
            ("history_1h", HistoryRange::OneHour),
            ("history_6h", HistoryRange::SixHours),
        ]
        .into_iter()
        .map(|(id, range)| {
            (
                CheckMenuItem::with_id(id, range.label(), true, cfg.history_range == range, None),
                range,
            )
        })
        .collect();

        let unit_refs: Vec<&dyn IsMenuItem> = units
            .iter()
            .map(|(item, _)| item as &dyn IsMenuItem)
            .collect();
        let mode_refs: Vec<&dyn IsMenuItem> = modes
            .iter()
            .map(|(item, _)| item as &dyn IsMenuItem)
            .collect();
        let reset_refs: Vec<&dyn IsMenuItem> = reset_days
            .iter()
            .map(|(item, _)| item as &dyn IsMenuItem)
            .collect();

        let units_menu = Submenu::with_items("Unit", true, &unit_refs)?;
        let modes_menu = Submenu::with_items("Display", true, &mode_refs)?;
        let reset_menu = Submenu::with_items("Reset day", true, &reset_refs)?;

        let usage_reset = MenuItem::with_id("usage_reset", "Reset totals now", true, None);
        let usage_items: [&dyn IsMenuItem; 2] = [&reset_menu, &usage_reset];
        let usage_menu = Submenu::with_items("Data usage", true, &usage_items)?;

        let adapter_all = CheckMenuItem::with_id(
            "adapter_all",
            "All physical adapters",
            true,
            cfg.adapter.is_none(),
            None,
        );
        let adapter_sep = PredefinedMenuItem::separator();
        let adapter_refresh = MenuItem::with_id("adapter_refresh", "Refresh adapters", true, None);
        let adapter_static: [&dyn IsMenuItem; 3] = [&adapter_all, &adapter_sep, &adapter_refresh];
        let adapter_menu = Submenu::with_items("Adapter", true, &adapter_static)?;

        let history_show = MenuItem::with_id("history_show", "Show history graph", true, None);
        let history_sep = PredefinedMenuItem::separator();
        let mut history_items: Vec<&dyn IsMenuItem> = vec![&history_show, &history_sep];
        history_items.extend(
            history_ranges
                .iter()
                .map(|(item, _)| item as &dyn IsMenuItem),
        );
        let history_menu = Submenu::with_items("History", true, &history_items)?;

        let autostart =
            CheckMenuItem::with_id("autostart", "Start with Windows", true, cfg.autostart, None);
        let top_sep = PredefinedMenuItem::separator();
        let about = MenuItem::with_id("about", "About InstMeter", true, None);
        let quit = MenuItem::with_id("quit", "Quit", true, None);

        let menu = Menu::new();
        let top: [&dyn IsMenuItem; 9] = [
            &units_menu,
            &modes_menu,
            &adapter_menu,
            &usage_menu,
            &history_menu,
            &autostart,
            &top_sep,
            &about,
            &quit,
        ];
        menu.append_items(&top)?;

        let mut state = Self {
            menu,
            units,
            modes,
            autostart,
            reset_days,
            adapter_all,
            adapter_menu,
            adapter_items: Vec::new(),
            history_ranges,
        };
        state.populate_adapters(cfg);
        Ok(state)
    }

    /// Rebuild the dynamic part of the Adapter submenu.
    fn populate_adapters(&mut self, cfg: &Settings) {
        for (item, _) in self.adapter_items.drain(..) {
            let _ = self.adapter_menu.remove(&item);
        }

        let adapters = sys::net_snapshot()
            .map(|snapshot| snapshot.adapters)
            .unwrap_or_default();
        let mut items = Vec::with_capacity(adapters.len());
        for adapter in adapters {
            let id = format!("adapter:{}", adapter.id);
            let label = if adapter.hardware {
                adapter.name
            } else {
                format!("{} (virtual)", adapter.name)
            };
            let checked = cfg.adapter.as_deref() == Some(adapter.id.as_str());
            items.push((
                CheckMenuItem::with_id(id, label, true, checked, None),
                Some(adapter.id),
            ));
        }

        if !items.is_empty() {
            {
                let refs: Vec<&dyn IsMenuItem> = items
                    .iter()
                    .map(|(item, _)| item as &dyn IsMenuItem)
                    .collect();
                // Position 1 keeps "All physical adapters" first.
                let _ = self.adapter_menu.insert_items(&refs, 1);
            }
        }
        self.adapter_items = items;
    }

    fn sync(&self, cfg: &Settings) {
        for (item, unit) in &self.units {
            item.set_checked(*unit == cfg.unit);
        }
        for (item, mode) in &self.modes {
            item.set_checked(*mode == cfg.mode);
        }
        for (item, day) in &self.reset_days {
            item.set_checked(*day == cfg.reset_day);
        }
        for (item, range) in &self.history_ranges {
            item.set_checked(*range == cfg.history_range);
        }
        self.autostart.set_checked(cfg.autostart);
        self.adapter_all.set_checked(cfg.adapter.is_none());
        for (item, id) in &self.adapter_items {
            item.set_checked(id.as_deref() == cfg.adapter.as_deref());
        }
    }
}

/// Apply a menu click. Returns true if settings changed.
fn on_menu(
    id: &str,
    cfg: &mut Settings,
    usage: &mut usage::Usage,
    menu: &mut MenuState,
    hwnd: Option<HWND>,
    about_hwnd: Option<HWND>,
) -> bool {
    match id {
        "unit_auto" => cfg.unit = Unit::Auto,
        "unit_kb" => cfg.unit = Unit::Kb,
        "unit_mb" => cfg.unit = Unit::Mb,
        "unit_mbit" => cfg.unit = Unit::Mbit,
        "mode_both" => cfg.mode = Mode::Both,
        "mode_down" => cfg.mode = Mode::Down,
        "mode_up" => cfg.mode = Mode::Up,
        "autostart" => {
            cfg.autostart = !cfg.autostart;
            let _ = sys::set_autostart(cfg.autostart);
        }
        "adapter_all" => cfg.adapter = None,
        "adapter_refresh" => menu.populate_adapters(cfg),
        "usage_reset" => {
            usage.reset();
            usage.save();
        }
        "history_show" => {
            if let Some(hwnd) = hwnd {
                graph::show(hwnd);
            }
            return false;
        }
        "history_5m" => cfg.history_range = HistoryRange::FiveMinutes,
        "history_30m" => cfg.history_range = HistoryRange::ThirtyMinutes,
        "history_1h" => cfg.history_range = HistoryRange::OneHour,
        "history_6h" => cfg.history_range = HistoryRange::SixHours,
        "about" => {
            if let Some(hwnd) = about_hwnd {
                about::show(hwnd);
            }
            return false;
        }
        "quit" => {
            usage.save();
            unsafe { PostQuitMessage(0) };
            return false;
        }
        _ => {
            if let Some(day) = id.strip_prefix("reset:") {
                let Ok(day) = day.parse::<u8>() else {
                    return false;
                };
                cfg.reset_day = day.clamp(1, 28);
            } else if let Some(adapter) = id.strip_prefix("adapter:") {
                cfg.adapter = Some(adapter.to_string());
            } else {
                return false;
            }
        }
    }

    cfg.save();
    graph::set_range(cfg.history_range.seconds() as u32);
    true
}

fn main() -> Result<(), Box<dyn Error>> {
    logging::install();

    // Hold the mutex handle for the whole process lifetime.
    let _guard = match single_instance() {
        Ok(Some(handle)) => Some(handle),
        Ok(None) => return Ok(()),
        Err(e) => {
            logging::write_line(&format!("single-instance guard failed: {e}"));
            None
        }
    };

    // Needed so the tray icon size matches the real DPI (crisp text).
    unsafe {
        let _ = SetProcessDPIAware();
    }

    let cfg = Arc::new(Mutex::new(Settings::load()));
    let usage = Arc::new(Mutex::new(usage::Usage::load()));
    let history = Arc::new(Mutex::new(History::default()));

    graph::set_history(history.clone());
    graph::set_range(cfg.lock().unwrap().history_range.seconds() as u32);
    let hwnd = match graph::create() {
        Ok(hwnd) => Some(hwnd),
        Err(e) => {
            logging::write_line(&format!("could not create history window: {e}"));
            None
        }
    };
    let about_hwnd = match about::create() {
        Ok(hwnd) => Some(hwnd),
        Err(e) => {
            logging::write_line(&format!("could not create about window: {e}"));
            None
        }
    };

    let mut menu_state = MenuState::new(&cfg.lock().unwrap())?;

    // ---- Tray ----
    let initial_icon = {
        let c = cfg.lock().unwrap();
        let u = usage.lock().unwrap();
        frame(0.0, 0.0, &c, &u).0
    };
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu_state.menu.clone()))
        .with_icon(initial_icon)
        .build()?;

    // Only touches the tray when something visible changed (avoids needless flicker).
    let mut last_tip = String::new();
    let mut draw = |down: f64, up: f64, cfg: &Settings, usage: &usage::Usage, force: bool| {
        let (icon, tip) = frame(down, up, cfg, usage);
        if force || tip != last_tip {
            // Only remember the frame if Windows accepted it, so a failed update is retried.
            if tray.set_icon(Some(icon)).is_ok() {
                let _ = tray.set_tooltip(Some(tip.clone()));
                last_tip = tip;
            }
        }
    };
    {
        let c = cfg.lock().unwrap();
        let u = usage.lock().unwrap();
        draw(0.0, 0.0, &c, &u, true);
    }

    // First run only: tell the user to drag the icon out of the ^ overflow menu.
    {
        let mut c = cfg.lock().unwrap();
        if !c.hint_shown && sys::show_pin_hint() {
            c.hint_shown = true;
            c.save();
        }
    }

    // ---- Sampling runs on its own thread; a 500 ms Win32 timer just refreshes the icon ----
    let speed = Arc::new(Speed::default());
    spawn_sampler(speed.clone(), cfg.clone(), usage.clone(), history.clone());

    unsafe {
        // With a NULL window, Windows ignores the ID we ask for and returns the real one,
        // so we must compare against the returned ID (comparing with a fixed 1 never matched).
        let timer_id = SetTimer(None, 0, 500, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && msg.wParam.0 == timer_id {
                let (down, up) = speed.get();
                let c = cfg.lock().unwrap();
                let u = usage.lock().unwrap();
                draw(down, up, &c, &u, false);
                drop(u);
                drop(c);
                if let Some(hwnd) = hwnd {
                    graph::invalidate(hwnd);
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);

            // Menu clicks are delivered while dispatching; drain them right away.
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                let changed = {
                    let mut c = cfg.lock().unwrap();
                    let mut u = usage.lock().unwrap();
                    on_menu(
                        ev.id.0.as_str(),
                        &mut c,
                        &mut u,
                        &mut menu_state,
                        hwnd,
                        about_hwnd,
                    )
                };
                if changed {
                    let c = cfg.lock().unwrap();
                    menu_state.sync(&c);
                    let u = usage.lock().unwrap();
                    let (down, up) = speed.get();
                    draw(down, up, &c, &u, true);
                }
            }
        }
    }

    usage.lock().unwrap().save();
    Ok(()) // `tray` drops here, which removes the icon cleanly
}
