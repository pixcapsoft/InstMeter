use std::{
    fs::{self, OpenOptions},
    io::Write,
    panic,
    path::PathBuf,
};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Rotate the log once it gets this large, so a crash loop cannot fill the disk.
const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// Install a panic hook that appends the panic message and a backtrace to
/// `%APPDATA%\InstMeter\log.txt`. Release builds have no console, so this is
/// the only way a user can give us a useful bug report.
pub fn install() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let backtrace = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "[{}] PANIC in thread '{name}' at {location}\n{payload}\n{backtrace}\n",
            timestamp()
        );
        let _ = append(&entry);
        previous(info);
    }));

    write_line(&format!("InstMeter {} started", env!("CARGO_PKG_VERSION")));
}

/// Append a timestamped line to the log (used for non-panic diagnostics too).
pub fn write_line(text: &str) {
    let _ = append(&format!("[{}] {text}\n", timestamp()));
}

fn log_path() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("InstMeter")
            .join("log.txt"),
    )
}

fn append(text: &str) -> std::io::Result<()> {
    let Some(path) = log_path() else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::metadata(&path)
        .map(|m| m.len() > MAX_LOG_BYTES)
        .unwrap_or(false)
    {
        let _ = fs::rename(&path, path.with_file_name("log.old.txt"));
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(text.as_bytes())
}

fn timestamp() -> String {
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}
