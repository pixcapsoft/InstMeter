# Contributing to InstMeter

Thanks for taking the time to improve InstMeter. It is a small, focused Windows
tray app, so the best contributions are usually small and easy to review.

- [Report a bug](#report-a-bug)
- [Suggest a feature](#suggest-a-feature)
- [Development setup](#development-setup)
- [Before opening a pull request](#before-opening-a-pull-request)
- [Code layout](#code-layout)
- [Style notes](#style-notes)
- [Commit messages](#commit-messages)

## Report a bug

1. Search the [existing issues](https://github.com/pixcapsoft/InstMeter/issues)
   first.
2. Include your Windows version, how you launched the app, and which adapter
   mode you were using.
3. Attach `%APPDATA%\InstMeter\log.txt`. Release builds have no console, and the
   log is where panics and startup errors end up.
4. For visual problems, a screenshot of the tray icon, tooltip, or window helps.

Please do not paste tokens, IP addresses, or other private data into a public
issue.

## Suggest a feature

Open an issue and describe the problem you want to solve, not only the UI you
have in mind. InstMeter deliberately stays small: a feature that needs a
service, an installer, admin rights, or a large dependency is unlikely to be
accepted.

## Development setup

1. Install [Rust](https://rustup.rs/) (stable, MSVC toolchain).
2. Install Visual Studio Build Tools with the **Desktop development with C++**
   workload.
3. Add the linter and formatter:

   ```powershell
   rustup component add rustfmt clippy
   ```

4. Clone and run:

   ```powershell
   git clone https://github.com/pixcapsoft/InstMeter.git
   cd InstMeter
   cargo run
   ```

Debug builds keep a console attached, which is useful for seeing output.
Release builds use the `windows` subsystem and have no console.

## Before opening a pull request

Run all of these from the repository root:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo build --release
```

CI runs the same commands on `windows-latest`, so a green local run usually
means a green pull request.

## Code layout

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Tray icon, menu, message loop, sampler thread, single-instance guard. |
| `src/sys.rs` | Windows APIs: interface counters, adapter list, registry, theme, DPI, icons, notifications. |
| `src/settings.rs` | Persisted settings and menu enums. |
| `src/usage.rs` | Daily and billing-cycle totals plus date/cycle math. |
| `src/history.rs` | In-memory sample ring buffer and graph downsampling. |
| `src/graph.rs` | Native Win32 history window and GDI sparkline. |
| `src/about.rs` | Native Win32 credits window, theme-aware GDI painting. |
| `src/render.rs` | Tray icon glyph rendering and speed/byte formatting. |
| `src/logging.rs` | Panic hook and rotating log file. |

## Style notes

- Keep the UI thread responsive. Network polling and any slow work belong on a
  background thread.
- Prefer the existing `windows` crate APIs over adding new dependencies. The
  binary is intentionally small.
- Settings and usage files must stay backward compatible. Add fields with
  `#[serde(default)]` and keep old JSON loadable.
- Do not count the same bytes twice. Physical-only is the default for a reason;
  virtual adapters are opt-in through the adapter picker.
- Add a unit test for pure logic (formatting, date math, downsampling) when you
  change it.
- Custom-drawn windows must respect the Windows light/dark theme and DPI scale.

## Commit messages

Short imperative subjects are preferred, for example:

```
Add Mbit/s unit to the tray menu
Fix monthly rollover on the 28th
```

## License

By contributing, you agree that your changes are licensed under the project's
[MIT License](LICENSE).
