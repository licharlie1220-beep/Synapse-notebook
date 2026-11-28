//! 每周回顾的时间计算。纯函数，便于测试。
//!
//! 术语：
//! - period：一次回顾对应的“计划时间”的日期，如 2026-11-29（周日）。
//! - target_week：这次回顾把灵感排进的“下周”，即 period 所在 ISO 周的下一周，如 2026-W49。

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Schedule {
    /// 0 = 周日, 1 = 周一 … 6 = 周六
    pub weekday: u32,
    pub time: NaiveTime,
}

pub const DEFAULT_DAY: u32 = 0;
pub const DEFAULT_TIME: &str = "20:00";

impl Schedule {
    pub fn parse(day: Option<&str>, time: Option<&str>) -> Schedule {
        let weekday = day.and_then(|d| d.parse::<u32>().ok()).filter(|d| *d < 7).unwrap_or(DEFAULT_DAY);
        let time = time
            .and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok())
            .unwrap_or_else(|| NaiveTime::parse_from_str(DEFAULT_TIME, "%H:%M").unwrap());
        Schedule { weekday, time }
    }

    /// 最近一次已经到点的计划时间（<= now）。
    pub fn last_due(&self, now: NaiveDateTime) -> NaiveDateTime {
        let today = now.date();
        let back = (today.weekday().num_days_from_sunday() + 7 - self.weekday) % 7;
        let dt = (today - Duration::days(back as i64)).and_time(self.time);
        if dt > now { dt - Duration::days(7) } else { dt }
    }

    pub fn next_due(&self, now: NaiveDateTime) -> NaiveDateTime {
        self.last_due(now) + Duration::days(7)
    }
}

pub fn period_of(dt: NaiveDateTime) -> String {
    dt.date().format("%Y-%m-%d").to_string()
}

pub fn parse_period(p: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(p, "%Y-%m-%d").ok()
}

pub fn iso_week(d: NaiveDate) -> String {
    let w = d.iso_week();
    format!("{}-W{:02}", w.year(), w.week())
}

/// period 所在 ISO 周（周一开始）的下一周。
pub fn target_week(period: NaiveDate) -> String {
    iso_week(period + Duration::days(7))
}

/// 某个 ISO 周的周一到周日，用于界面显示“12/1 – 12/7”。
pub fn week_range(week: &str) -> Option<(NaiveDate, NaiveDate)> {
    let (y, w) = week.split_once("-W")?;
    let monday = NaiveDate::from_isoywd_opt(y.parse().ok()?, w.parse().ok()?, chrono::Weekday::Mon)?;
    Some((monday, monday + Duration::days(6)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn sunday_8pm() {
        let s = Schedule::parse(Some("0"), Some("20:00"));
        // 2026-11-29 是周日
        assert_eq!(s.last_due(dt("2026-11-29 19:59")), dt("2026-11-22 20:00"));
        assert_eq!(s.last_due(dt("2026-11-29 20:00")), dt("2026-11-29 20:00"));
        assert_eq!(s.last_due(dt("2026-12-02 09:00")), dt("2026-11-29 20:00"));
        assert_eq!(s.next_due(dt("2026-11-28 10:00")), dt("2026-11-29 20:00"));
    }

    #[test]
    fn other_weekday() {
        let s = Schedule::parse(Some("5"), Some("18:30")); // 周五
        assert_eq!(s.last_due(dt("2026-11-28 10:00")), dt("2026-11-27 18:30"));
    }

    #[test]
    fn bad_input_falls_back() {
        let s = Schedule::parse(Some("9"), Some("25:99"));
        assert_eq!(s, Schedule::parse(None, None));
        assert_eq!(s.weekday, 0);
    }

    #[test]
    fn target_week_is_next_iso_week() {
        // 周日 11-29 属于 W48（11-23 至 11-29），下周是 W49
        assert_eq!(target_week(parse_period("2026-11-29").unwrap()), "2026-W49");
        // 周五 11-27 也属于 W48
        assert_eq!(target_week(parse_period("2026-11-27").unwrap()), "2026-W49");
        // 跨年
        assert_eq!(target_week(parse_period("2026-12-27").unwrap()), "2026-W53");
        let (a, b) = week_range("2026-W49").unwrap();
        assert_eq!((a.to_string(), b.to_string()), ("2026-11-30".into(), "2026-12-06".into()));
    }
}
