use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

/// A local calendar date (no time zone math needed: Windows gives us local time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 30,
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn previous_month(year: i32, month: u32) -> (i32, u32) {
    if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    }
}

/// First day of the current billing cycle. `reset_day` is clamped to 1-28 so
/// every month has that day (and so February never needs special casing).
pub fn cycle_start(today: Date, reset_day: u32) -> Date {
    let reset_day = reset_day.clamp(1, 28);
    let this_month = Date {
        year: today.year,
        month: today.month,
        day: reset_day.min(days_in_month(today.year, today.month)),
    };
    if today.day >= this_month.day {
        this_month
    } else {
        let (year, month) = previous_month(today.year, today.month);
        Date {
            year,
            month,
            day: reset_day.min(days_in_month(year, month)),
        }
    }
}

/// Data-usage counters persisted in `%APPDATA%\InstMeter\usage.json`.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Usage {
    /// Local date the "today" counters belong to (`YYYY-MM-DD`).
    pub day: String,
    pub today_down: u64,
    pub today_up: u64,
    /// First day of the current billing cycle (`YYYY-MM-DD`).
    pub cycle: String,
    pub month_down: u64,
    pub month_up: u64,
}

impl Usage {
    fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("APPDATA")?)
                .join("InstMeter")
                .join("usage.json"),
        )
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = fs::create_dir_all(p.parent().unwrap());
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = fs::write(p, s);
            }
        }
    }

    /// Add a traffic delta, rolling the daily and billing-cycle counters over
    /// when the local date (or reset day) says they should.
    pub fn record(&mut self, down: u64, up: u64, today: Date, reset_day: u8) {
        let day = today.key();
        if self.day != day {
            self.day = day;
            self.today_down = 0;
            self.today_up = 0;
        }

        let cycle = cycle_start(today, u32::from(reset_day)).key();
        if self.cycle != cycle {
            self.cycle = cycle;
            self.month_down = 0;
            self.month_up = 0;
        }

        self.today_down = self.today_down.saturating_add(down);
        self.today_up = self.today_up.saturating_add(up);
        self.month_down = self.month_down.saturating_add(down);
        self.month_up = self.month_up.saturating_add(up);
    }

    /// Zero both counters but keep the current day/cycle keys.
    pub fn reset(&mut self) {
        self.today_down = 0;
        self.today_up = 0;
        self.month_down = 0;
        self.month_up = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_starts_on_reset_day() {
        let today = Date {
            year: 2026,
            month: 11,
            day: 21,
        };
        assert_eq!(
            cycle_start(today, 1),
            Date {
                year: 2026,
                month: 11,
                day: 1
            }
        );
        assert_eq!(
            cycle_start(today, 15),
            Date {
                year: 2026,
                month: 11,
                day: 15
            }
        );
        assert_eq!(
            cycle_start(today, 25),
            Date {
                year: 2026,
                month: 10,
                day: 25
            }
        );
    }

    #[test]
    fn cycle_crosses_year_boundary() {
        let today = Date {
            year: 2027,
            month: 1,
            day: 3,
        };
        assert_eq!(
            cycle_start(today, 28),
            Date {
                year: 2026,
                month: 12,
                day: 28
            }
        );
    }

    #[test]
    fn cycle_handles_february() {
        let today = Date {
            year: 2026,
            month: 3,
            day: 1,
        };
        assert_eq!(
            cycle_start(today, 28),
            Date {
                year: 2026,
                month: 2,
                day: 28
            }
        );
    }

    #[test]
    fn record_rolls_daily_and_cycle_counters() {
        let mut usage = Usage::default();
        let day1 = Date {
            year: 2026,
            month: 11,
            day: 21,
        };
        usage.record(100, 10, day1, 1);
        assert_eq!((usage.today_down, usage.today_up), (100, 10));
        assert_eq!((usage.month_down, usage.month_up), (100, 10));

        let day2 = Date {
            year: 2026,
            month: 11,
            day: 22,
        };
        usage.record(50, 5, day2, 1);
        assert_eq!((usage.today_down, usage.today_up), (50, 5));
        assert_eq!((usage.month_down, usage.month_up), (150, 15));

        let next_cycle = Date {
            year: 2026,
            month: 12,
            day: 1,
        };
        usage.record(7, 3, next_cycle, 1);
        assert_eq!((usage.today_down, usage.today_up), (7, 3));
        assert_eq!((usage.month_down, usage.month_up), (7, 3));
    }

    #[test]
    fn reset_zeroes_counters() {
        let mut usage = Usage::default();
        usage.record(
            100,
            10,
            Date {
                year: 2026,
                month: 11,
                day: 21,
            },
            1,
        );
        usage.reset();
        assert_eq!(usage.today_down, 0);
        assert_eq!(usage.month_down, 0);
    }
}
