//! Text for times and quantities.

use std::time::Duration;

use jiff::civil::{Date, DateTime};

pub use coach_session::format::{clock, countdown};

/// A planned length: "45 s", "12 min", "1 min 30 s", "1 h 10".
#[must_use]
pub fn length(duration: Duration) -> String {
    let total = duration.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    match (hours, minutes, seconds) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, 0) => format!("{minutes} min"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, minutes, _) => format!("{hours} h {minutes:02}"),
    }
}

/// A day as in the calendar: "Fri 25 Dec".
#[must_use]
pub fn day(date: Date) -> String {
    date.strftime("%a %-d %b").to_string()
}

/// A stretch of time on a day: "Fri 25 Dec 2026, 17:31 to 18:41". What ends after
/// midnight has only its time as well.
#[must_use]
pub fn when(from: DateTime, to: DateTime) -> String {
    format!(
        "{} to {}",
        from.strftime("%a %-d %b %Y, %H:%M"),
        to.strftime("%H:%M")
    )
}

/// Shown where a value is missing.
pub const MISSING: &str = "–";

/// Parses "SS", "MM:SS" or "H:MM:SS".
#[must_use]
pub fn parse_clock(text: &str) -> Option<Duration> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut seconds: u64 = 0;
    for (index, part) in parts.iter().enumerate() {
        let value: u64 = part.parse().ok()?;
        if index > 0 && value >= 60 {
            return None;
        }
        seconds = seconds.checked_mul(60)?.checked_add(value)?;
    }
    Some(Duration::from_secs(seconds))
}

/// The value as text, or [`MISSING`].
#[must_use]
pub fn or_missing<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| MISSING.to_owned(), |value| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_it_prints() {
        for seconds in [0, 59, 61, 3723] {
            let duration = Duration::from_secs(seconds);
            assert_eq!(parse_clock(&clock(duration)), Some(duration));
        }
        assert_eq!(parse_clock("90"), Some(Duration::from_secs(90)));
    }

    #[test]
    fn rejects_malformed_times() {
        for text in ["", "a", "1:60", "1:2:3:4", "-1", "1:"] {
            assert_eq!(parse_clock(text), None, "{text:?}");
        }
    }

    #[test]
    fn lengths_and_days_are_short() {
        for (seconds, text) in [
            (45, "45 s"),
            (720, "12 min"),
            (90, "1 min 30 s"),
            (4200, "1 h 10"),
            (3600, "1 h 00"),
        ] {
            assert_eq!(length(Duration::from_secs(seconds)), text);
        }
        let start = jiff::civil::date(2026, 12, 25).at(17, 31, 0, 0);
        assert_eq!(
            when(
                start,
                start.saturating_add(jiff::SignedDuration::from_mins(70))
            ),
            "Fri 25 Dec 2026, 17:31 to 18:41"
        );
        assert_eq!(day(jiff::civil::date(2026, 12, 25)), "Fri 25 Dec");
    }
}
