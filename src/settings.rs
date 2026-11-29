use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Unit {
    #[default]
    Auto,
    Kb,
    Mb,
    /// Megabits per second (the unit ISPs quote plans in).
    Mbit,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Both,
    Down,
    Up,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HistoryRange {
    #[default]
    FiveMinutes,
    ThirtyMinutes,
    OneHour,
    SixHours,
}

impl HistoryRange {
    pub fn seconds(self) -> f64 {
        match self {
            Self::FiveMinutes => 5.0 * 60.0,
            Self::ThirtyMinutes => 30.0 * 60.0,
            Self::OneHour => 60.0 * 60.0,
            Self::SixHours => 6.0 * 60.0 * 60.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FiveMinutes => "5 minutes",
            Self::ThirtyMinutes => "30 minutes",
            Self::OneHour => "1 hour",
            Self::SixHours => "6 hours",
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub unit: Unit,
    pub mode: Mode,
    pub autostart: bool,
    pub hint_shown: bool,
    /// `None` means "all physical adapters". Otherwise an adapter GUID.
    pub adapter: Option<String>,
    /// Day of the month the data-usage cycle resets (1-28).
    pub reset_day: u8,
    pub history_range: HistoryRange,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            unit: Unit::default(),
            mode: Mode::default(),
            autostart: false,
            hint_shown: false,
            adapter: None,
            reset_day: 1,
            history_range: HistoryRange::default(),
        }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("APPDATA")?)
                .join("InstMeter")
                .join("settings.json"),
        )
    }

    pub fn load() -> Self {
        let mut cfg: Self = Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        cfg.reset_day = cfg.reset_day.clamp(1, 28);
        cfg
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = fs::create_dir_all(p.parent().unwrap());
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = fs::write(p, s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let cfg = Settings::default();
        assert_eq!(cfg.unit, Unit::Auto);
        assert_eq!(cfg.mode, Mode::Both);
        assert_eq!(cfg.adapter, None);
        assert_eq!(cfg.reset_day, 1);
        assert_eq!(cfg.history_range, HistoryRange::FiveMinutes);
    }

    #[test]
    fn old_settings_files_still_load() {
        // A settings file written by an older version only has these fields.
        let cfg: Settings = serde_json::from_str(
            r#"{"unit":"Mb","mode":"Down","autostart":true,"hint_shown":true}"#,
        )
        .unwrap();
        assert_eq!(cfg.unit, Unit::Mb);
        assert_eq!(cfg.mode, Mode::Down);
        assert!(cfg.autostart);
        assert_eq!(cfg.reset_day, 1);
        assert_eq!(cfg.adapter, None);
    }

    #[test]
    fn mbit_unit_round_trips() {
        let json = serde_json::to_string(&Unit::Mbit).unwrap();
        let unit: Unit = serde_json::from_str(&json).unwrap();
        assert_eq!(unit, Unit::Mbit);
    }
}
