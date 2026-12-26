//! Text for times and quantities.

use std::time::Duration;

use jiff::Zoned;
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

/// A day of any year: "Fri 25 Dec 2026".
#[must_use]
pub fn day_of_year(date: Date) -> String {
    date.strftime("%a %-d %b %Y").to_string()
}

/// A moment, where the rider is: "Fri 25 Dec, 17:31".
#[must_use]
pub fn moment(at: &Zoned) -> String {
    at.strftime("%a %-d %b, %H:%M").to_string()
}

/// From one day to another: "21 Dec to 3 Jan".
#[must_use]
pub fn days(first: Date, last: Date) -> String {
    let day = |date: Date| date.strftime("%-d %b").to_string();
    format!("{} to {}", day(first), day(last))
}

/// A number without a unit of its own, as a load is: "57".
#[must_use]
pub fn whole(value: f64) -> String {
    // No "-0".
    format!("{:.0}", value.round() + 0.0)
}

/// Watts: "171 W".
#[must_use]
pub fn power(watts: f64) -> String {
    format!("{watts:.0} W")
}

/// Heart beats a minute: "142 bpm".
#[must_use]
pub fn heart_rate(bpm: f64) -> String {
    format!("{bpm:.0} bpm")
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

/// A distance ridden, short and never coarser than it need be: "940 m", "9.4 km",
/// "31 km".
#[must_use]
pub fn distance(metres: f64) -> String {
    let km = metres / 1000.0;
    if metres < 995.0 {
        format!("{:.0} m", (metres / 10.0).round() * 10.0)
    } else if km < 9.95 {
        format!("{km:.1} km")
    } else {
        format!("{km:.0} km")
    }
}

/// The length of a road, where there is room for it: "940 m", "14.4 km", "163 km".
#[must_use]
pub fn road_length(metres: f64) -> String {
    if (9950.0..99_950.0).contains(&metres) {
        format!("{:.1} km", metres / 1000.0)
    } else {
        distance(metres)
    }
}

/// So many of a thing: "1 session", "81 sessions".
#[must_use]
pub fn count(number: usize, one: &str, many: &str) -> String {
    let word = if number == 1 { one } else { many };
    format!("{number} {word}")
}

/// How many climbs a road has: "7 climbs".
#[must_use]
pub fn climbs_text(count: usize) -> String {
    match count {
        0 => "No climbs".to_owned(),
        1 => "1 climb".to_owned(),
        count => format!("{count} climbs"),
    }
}

/// A place in a race: "1st", "7th", "12th", "21st".
#[must_use]
pub fn ordinal(place: usize) -> String {
    let ending = match (place % 10, place % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{place}{ending}")
}

/// Metres of height: "166 m".
#[must_use]
pub fn height(metres: f64) -> String {
    format!("{metres:.0} m")
}

/// Where in a world the ride is, in one line: "The Round Hill · lap 2 · 940 m · 28.3 km/h
/// · 40 m climbed". What is not known is left out.
#[must_use]
pub fn place_line(
    world: &str,
    lap: Option<&str>,
    metres: Option<f64>,
    speed_kmh: Option<f32>,
    climbed_m: Option<f64>,
) -> String {
    [
        Some(world.to_owned()),
        lap.map(str::to_owned),
        metres.map(distance),
        speed_kmh.map(|speed| format!("{speed:.1} km/h")),
        climbed_m.map(|metres| format!("{metres:.0} m climbed")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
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
    fn places_have_their_endings() {
        let told: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 20, 21, 22].map(ordinal).into();
        let wanted = [
            "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "20th", "21st", "22nd",
        ];
        assert_eq!(told, wanted);
    }

    #[test]
    fn rejects_malformed_times() {
        for text in ["", "a", "1:60", "1:2:3:4", "-1", "1:"] {
            assert_eq!(parse_clock(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_place_is_told_as_finely_as_it_is_short() {
        let told: Vec<_> = [4.0, 942.0, 995.0, 1450.0, 9940.0, 9960.0, 31_200.0]
            .map(distance)
            .into();
        assert_eq!(
            told,
            [
                "0 m", "940 m", "1.0 km", "1.4 km", "9.9 km", "10 km", "31 km"
            ]
        );
        let line = place_line(
            "The Round Hill",
            Some("lap 2"),
            Some(470.0),
            Some(28.34),
            Some(39.6),
        );
        assert_eq!(
            line,
            "The Round Hill · lap 2 · 470 m · 28.3 km/h · 40 m climbed"
        );
        assert_eq!(place_line("The Climb", None, None, None, None), "The Climb");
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
