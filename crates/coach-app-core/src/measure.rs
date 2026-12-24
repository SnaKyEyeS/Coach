//! What a ride has measured about the rider, as proposals (decision 66). The app
//! suggests; only the rider changes his profile.

use std::time::Duration;

use coach_core::model::{
    Change, Draft, EntityLink, Id, ProfileEntry, ProfileField, ProfileValue, Ride, RiderOn,
};
use coach_core::units::{Bpm, Watts};
use jiff::civil::Date;

use crate::ftp_test::FtpResult;
use crate::view::format::clock;

/// How long a heart rate has to be held to count. A convention of ours: long
/// enough that a stray beat is none, short enough for the end of a sprint.
const HELD_S: usize = 5;
/// How far around it the signal has to be clean.
const CLEAN_S: usize = 10;
/// The most a heart rate changes from one second to the next in a clean signal, in
/// bpm. A strap that slips or dries jumps by more. A convention of ours as well.
const LARGEST_JUMP: f64 = 8.0;

/// A heart rate that was held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HeldHeartRate {
    pub(crate) bpm: u16,
    /// For how many seconds in a row it was at least that.
    pub(crate) seconds: usize,
    /// When it was reached, in ride time.
    pub(crate) at: Duration,
}

/// The highest heart rate that was held for [`HELD_S`] with a clean signal
/// before, during and after.
pub(crate) fn highest_held(series: &[Option<f64>]) -> Option<HeldHeartRate> {
    let mut held: Vec<(usize, f64)> = series
        .windows(HELD_S)
        .enumerate()
        .filter_map(|(at, window)| {
            let lowest = window
                .iter()
                .copied()
                .reduce(|a, b| Some(a?.min(b?)))
                .flatten()?;
            Some((at, lowest.floor()))
        })
        .collect();
    // The highest first, the earliest of equals.
    held.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    held.into_iter().find_map(|(at, bpm)| {
        let is_as_high = |bpm_then: &&Option<f64>| bpm_then.is_some_and(|b| b.floor() >= bpm);
        let before = series[..at].iter().rev().take_while(is_as_high).count();
        let seconds = before + series[at..].iter().take_while(is_as_high).count();
        let at = at - before;
        is_clean(series, at, seconds).then_some(HeldHeartRate {
            bpm: bpm as u16,
            seconds,
            at: Duration::from_secs(at as u64),
        })
    })
}

/// Whether nothing is missing and nothing jumps from a while before these seconds
/// to a while after.
fn is_clean(series: &[Option<f64>], at: usize, seconds: usize) -> bool {
    let from = at.saturating_sub(CLEAN_S);
    let to = (at + seconds + CLEAN_S).min(series.len());
    series[from..to].windows(2).all(|pair| {
        pair[0]
            .zip(pair[1])
            .is_some_and(|(a, b)| (a - b).abs() <= LARGEST_JUMP)
    })
}

/// The proposal of a higher maximum heart rate, if the ride has seen one. Without
/// a maximum in the profile there is nothing to go by: that of an ordinary ride is
/// not it.
pub(crate) fn maximum_heart_rate(
    heart_rates: &[Option<f64>],
    rider: &RiderOn,
    ride: Id<Ride>,
    date: Date,
) -> Option<Draft> {
    let Bpm(known) = rider.max_heart_rate?;
    let held = highest_held(heart_rates).filter(|held| held.bpm > known)?;
    let evidence = format!(
        "{} bpm held for {} s at {}, with a clean signal before and after.",
        held.bpm,
        held.seconds,
        clock(held.at)
    );
    Some(draft(
        ProfileValue::MaxHeartRate(held.bpm),
        "Your heart rate was higher than your maximum.",
        evidence,
        ride,
        date,
    ))
}

/// The proposal that follows from an FTP test, unless it confirms what is known.
pub(crate) fn ftp(
    result: &FtpResult,
    rider: &RiderOn,
    ride: Id<Ride>,
    date: Date,
) -> Option<Draft> {
    let watts = u16::try_from(result.ftp_w).ok()?;
    if rider.ftp_indoors() == Some(Watts(result.ftp_w)) {
        return None;
    }
    let mut evidence = result.reasoning.clone();
    if let Some(weight) = rider.weight_kg {
        evidence += &format!(
            " That is {:.2} W/kg at {weight} kg.",
            f64::from(result.ftp_w) / weight
        );
    }
    // The test was ridden indoors: where that has a value of its own, that is meant.
    let value = match rider.indoor_ftp {
        Some(_) => ProfileValue::IndoorFtp(Some(watts)),
        None => ProfileValue::Ftp(watts),
    };
    Some(draft(
        value,
        &format!("Result of your {}.", result.protocol.name().to_lowercase()),
        evidence,
        ride,
        date,
    ))
}

fn draft(value: ProfileValue, reason: &str, evidence: String, ride: Id<Ride>, date: Date) -> Draft {
    Draft {
        changes: vec![Change::SetProfile(ProfileEntry {
            from: date,
            value,
            note: reason.to_owned(),
        })],
        reason: reason.to_owned(),
        evidence: vec![evidence],
        about: Some(EntityLink::Ride(ride)),
        expires_at: None,
    }
}

/// The figure a proposal of the app is about.
pub(crate) fn field_of(draft: &Draft) -> Option<ProfileField> {
    match draft.changes.as_slice() {
        [Change::SetProfile(entry)] => Some(entry.value.field()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use coach_core::problem::Validate as _;
    use jiff::Timestamp;
    use jiff::civil::date;

    use super::*;

    /// Up to a plateau and down again, a second a value.
    fn sprint(top: f64, length: usize) -> Vec<Option<f64>> {
        let up = (0..20).map(|i| top - 40.0 + 2.0 * f64::from(i));
        let down = (0..20).map(|i| top - 2.0 - 2.0 * f64::from(i));
        up.chain(std::iter::repeat_n(top, length))
            .chain(down)
            .map(Some)
            .collect()
    }

    #[test]
    fn a_maximum_is_held_for_some_seconds() {
        let held = highest_held(&sprint(201.0, 12));
        assert_eq!(
            held,
            Some(HeldHeartRate {
                bpm: 201,
                seconds: 12,
                at: Duration::from_secs(20)
            })
        );
        // A single high beat is none: what was held around it counts.
        assert_eq!(highest_held(&sprint(201.0, 1)).map(|h| h.bpm), Some(197));
        assert_eq!(highest_held(&[Some(150.0); 4]), None);
    }

    #[test]
    fn a_signal_that_jumps_or_is_gone_is_not_believed() {
        for (at, value) in [(15, Some(120.0)), (25, None), (38, Some(240.0))] {
            let mut series = sprint(201.0, 12);
            series[at] = value;
            let found = highest_held(&series).map(|h| h.bpm);
            assert!(found.is_none_or(|bpm| bpm < 201), "{at}: {found:?}");
        }
    }

    #[test]
    fn only_a_higher_maximum_is_proposed() {
        let ride = Id::derived(Timestamp::UNIX_EPOCH, "ride");
        let rider = |max: Option<u16>| RiderOn {
            max_heart_rate: max.map(Bpm),
            ..RiderOn::default()
        };
        let propose =
            |max| maximum_heart_rate(&sprint(201.0, 12), &rider(max), ride, date(2026, 12, 25));
        assert_eq!(propose(Some(201)), None);
        assert_eq!(propose(None), None);
        let draft = propose(Some(198));
        assert!(draft.as_ref().is_some_and(|d| d.validate().is_ok()));
        assert_eq!(
            draft.map(|d| d.evidence),
            Some(vec![
                "201 bpm held for 12 s at 0:20, with a clean signal before and after.".to_owned()
            ])
        );
    }
}
