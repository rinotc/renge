use chrono::{DateTime, Datelike, FixedOffset, Months, NaiveDate, TimeDelta, Utc};
use libs_clock::clock::Clock;
pub fn tokyo() -> FixedOffset {
    FixedOffset::east_opt(9 * 3600).unwrap()
}
pub fn today(clock: &dyn Clock) -> NaiveDate {
    DateTime::<Utc>::from(clock.now())
        .with_timezone(&tokyo())
        .date_naive()
}
pub fn fiscal(day: NaiveDate) -> i32 {
    day.year() - i32::from(day.month() < 4)
}
pub fn shift(date: Option<&str>, months: u32) -> Option<String> {
    date?
        .parse::<NaiveDate>()
        .ok()?
        .checked_add_months(Months::new(months))
        .map(|d| d.to_string())
}
pub fn deadline(base: Option<&str>, days: i32) -> Option<String> {
    base?
        .parse::<NaiveDate>()
        .ok()?
        .checked_add_signed(TimeDelta::days(i64::from(days)))
        .map(|d| d.to_string())
}
pub fn recalculate(
    anchor: &str,
    done: bool,
    old: Option<String>,
    base: Option<&str>,
    days: i32,
) -> Option<String> {
    if done || anchor == "固定" {
        old
    } else {
        deadline(base, days)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use libs_clock::clock::FixedClock;
    #[test]
    fn boundary() {
        for (t, y) in [
            ("2026-03-31T14:59:59Z", 2025),
            ("2026-03-31T15:00:00Z", 2026),
        ] {
            assert_eq!(
                fiscal(today(&FixedClock::fixed(
                    DateTime::parse_from_rfc3339(t).unwrap()
                ))),
                y
            );
        }
    }
    #[test]
    fn dates() {
        assert_eq!(shift(Some("2024-02-29"), 12).as_deref(), Some("2025-02-28"));
        assert_eq!(
            deadline(Some("2026-04-02"), -2).as_deref(),
            Some("2026-03-31")
        );
        assert_eq!(deadline(None, -7), None);
        for (anchor, done) in [("固定", false), ("開催日", true)] {
            assert_eq!(
                recalculate(anchor, done, Some("2026-01-01".into()), None, 3).as_deref(),
                Some("2026-01-01")
            );
        }
    }
}
