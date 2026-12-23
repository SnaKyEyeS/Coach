//! Text for times and quantities.

use std::time::Duration;

pub use coach_session::format::{clock, countdown};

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
}
