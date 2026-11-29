<div align="center">

<img src="assets/icon.png" width="96" height="96" alt="InstMeter icon">

# InstMeter

**A lightweight live network speed meter for the Windows system tray.**

[![CI](https://github.com/pixcapsoft/InstMeter/actions/workflows/ci.yml/badge.svg)](https://github.com/pixcapsoft/InstMeter/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/pixcapsoft/InstMeter?style=flat-square)](https://github.com/pixcapsoft/InstMeter/releases)
[![License](https://img.shields.io/github/license/pixcapsoft/InstMeter?style=flat-square)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4?style=flat-square)

InstMeter draws your current download and upload speed straight into the tray
icon. It also tracks daily and monthly data usage, shows a live history graph,
and stays out of the way. No installer, no service, no admin rights.

</div>

## Highlights

- **Live tray readout** — download and upload speeds rendered as a crisp,
  DPI-aware icon. Show both directions, or just one.
- **Units that make sense** — Auto, KB/s, MB/s, or **Mbit/s (Mbps)** with decimal
  prefixes, matching the way ISPs quote plans.
- **Data usage totals** — today's and the current billing cycle's totals in the
  tooltip, saved across restarts. Pick any reset day from 1 to 28, or reset the
  counters manually.
- **Adapter picker** — sum all physical adapters by default, or follow one
  specific adapter. Useful for USB tethering, VPNs, Hyper-V, and similar setups.
- **History graph** — a compact native window with a sparkline for the last
  5 minutes, 30 minutes, 1 hour, or 6 hours. Peaks survive downsampling.
- **Native credits window** — a hand-drawn About window with the project links,
  version, and license. It follows your Windows light or dark theme.
- **Single instance** — a named mutex prevents duplicate tray icons.
- **Crash log** — panics are written to `%APPDATA%\InstMeter\log.txt`, so release
  builds remain debuggable even without a console.
- **Start with Windows** — one checkbox, no scheduled task or admin prompt.

## Screenshots

| History | About |
| --- | --- |
| ![History window](docs/screenshots/history.png) | ![About window](docs/screenshots/about.png) |

## Download

Grab the latest `InstMeter-v*-windows-x64.zip` from
[Releases](https://github.com/pixcapsoft/InstMeter/releases). It contains a
single portable `InstMeter.exe` — no installer and no admin rights required.

> Windows SmartScreen may warn about a new, unsigned executable. Choose
> **More info → Run anyway**, or build it yourself from source.

## Build from source

Requirements:

- Windows 10 or Windows 11 (x64)
- [Rust](https://rustup.rs/) stable with the MSVC toolchain
- Visual Studio Build Tools with the **Desktop development with C++** workload

```powershell
git clone https://github.com/pixcapsoft/InstMeter.git
cd InstMeter
cargo build --release
.\target\release\instmeter.exe
```

On first launch, InstMeter shows a notification explaining that the icon may be
hiding in the taskbar's `^` overflow menu. Drag it out to keep it visible.

## Using the tray menu

| Menu | What it does |
| --- | --- |
| **Unit** | Auto, KB/s, MB/s, or Mbit/s. |
| **Display** | Download + upload, download only, or upload only. |
| **Adapter** | All physical adapters, or one specific adapter. Use **Refresh adapters** after plugging in a USB tether or connecting a VPN. |
| **Data usage → Reset day** | Day of the month the monthly counter rolls over (1–28). |
| **Data usage → Reset totals now** | Zero the today and month counters immediately. |
| **History → Show history graph** | Open the sparkline window. Closing it keeps data collecting. |
| **History → 5 min / 30 min / 1 hour / 6 hours** | Choose the graph range. |
| **Start with Windows** | Adds or removes the current-user `Run` registry entry. |
| **About InstMeter** | Open the credits window. |
| **Quit** | Save usage totals and remove the tray icon. |

## Files

Everything is stored per user under `%APPDATA%\InstMeter\`:

| File | Contents |
| --- | --- |
| `settings.json` | Unit, display mode, adapter selection, reset day, graph range, autostart state. |
| `usage.json` | Today and billing-cycle download/upload totals. |
| `log.txt` | Startup entries and panic reports, with a backtrace when available. |
| `log.old.txt` | The previous log, kept after `log.txt` passes 1 MB. |
| `icon.png` | Cached notification icon. |

Deleting `settings.json` or `usage.json` resets the corresponding state.

## How the numbers work

Windows exposes cumulative per-adapter byte counters. InstMeter samples them
every 250 ms and averages over roughly one second, so the reading is smooth but
drops to a true zero when traffic stops. In **All physical adapters** mode only
hardware adapters are summed, which prevents VPN, WSL, Hyper-V, and filter
drivers from counting the same bytes twice. Selecting a specific adapter counts
only that adapter — including virtual ones.

The history buffer keeps six hours of samples in memory. It is not written to
disk, so the graph starts fresh after a restart.

## Troubleshooting

- **No tray icon** — check the `^` overflow menu first. On some Windows 11
  builds you may also need to enable the app in *Settings → Personalization →
  Taskbar → Other system tray icons*.
- **The icon shows zero despite traffic** — open **Adapter**, click
  **Refresh adapters**, and select the adapter carrying the traffic (or switch
  back to **All physical adapters**).
- **The app crashed** — attach `%APPDATA%\InstMeter\log.txt` to the bug report.
- **Two icons** — update to a build with the single-instance guard. If you still
  see two, quit both instances and start one again.

## Contributing

Bug reports, feature ideas, and pull requests are welcome. See
[CONTRIBUTING.md](CONTRIBUTING.md) for the local workflow, checks, and code
layout.

## Credits

Designed and built by [PixcapSoft](https://github.com/pixcapsoft) in Sri Lanka.
Free and open source under the MIT License.

## License

[MIT](LICENSE) © 2026 PixcapSoft
