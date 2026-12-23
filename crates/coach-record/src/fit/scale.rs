//! From our numbers to FIT's scaled integers. Each saturates just short of the
//! value FIT reserves for "no value".

use std::time::Duration;

use rustyfit::profile::typedef::{DateTime, LeftRightBalance, LeftRightBalance100};

fn unsigned(value: f64, max: u32) -> u32 {
    // NaN becomes 0.
    (value.round().max(0.0) as u32).min(max)
}

pub(super) fn u8_of(value: f64) -> u8 {
    unsigned(value, u32::from(u8::MAX - 1)) as u8
}

pub(super) fn u16_of(value: f64) -> u16 {
    unsigned(value, u32::from(u16::MAX - 1)) as u16
}

pub(super) fn u32_of(value: f64) -> u32 {
    unsigned(value, u32::MAX - 1)
}

pub(super) fn i8_of(value: f64) -> i8 {
    (value.round() as i8).min(i8::MAX - 1)
}

pub(super) fn i16_of(value: f64) -> i16 {
    (value.round() as i16).min(i16::MAX - 1)
}

/// Milliseconds, FIT's duration unit.
pub(super) fn duration(value: Duration) -> u32 {
    u32_of(value.as_millis() as f64)
}

pub(super) fn date_time(unix_ms: i64) -> DateTime {
    DateTime::from_unix_timestamp(unix_ms.div_euclid(1000))
}

pub(super) fn semicircles(degrees: f64) -> i32 {
    // Saturates; i32::MAX means "no value".
    ((degrees * (f64::from(1_u32 << 31) / 180.0)).round() as i32).min(i32::MAX - 1)
}

/// The right leg's share, flagged as such.
pub(super) fn balance(right_percent: f64) -> LeftRightBalance {
    LeftRightBalance(LeftRightBalance::RIGHT.0 | u8_of(right_percent.clamp(0.0, 100.0)))
}

/// The same for laps and sessions, in hundredths.
pub(super) fn balance_100(right_percent: f64) -> LeftRightBalance100 {
    let share = u16_of(right_percent.clamp(0.0, 100.0) * 100.0);
    LeftRightBalance100(LeftRightBalance100::RIGHT.0 | share)
}
