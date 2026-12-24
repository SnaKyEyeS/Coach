//! The efforts of a workout, and how a ride met them.
//!
//! An effort is what the rider would call one: consecutive steps in zone 3 or
//! above (the under and over parts of one block are one effort). A workout
//! without any has its hardest zone for an effort: the steady part of an
//! endurance ride. Warm-up, recovery and cool-down are none.

use std::ops::Range;
use std::time::Duration;

use coach_core::metrics::{PowerZones, mean};
use coach_core::units::Watts;
use coach_record::Second;
use coach_record::journal::{StepRecord, TargetRecord, WorkoutRecord};
use serde::{Deserialize, Serialize};

use crate::view::adherence::tolerance;
use crate::wire::Span;

/// The first zone whose steps are efforts, counted from 0.
const EFFORT_ZONE: usize = 2;
/// Seconds over which power is averaged before it is held against the target: as
/// on the ride screen.
const AVERAGE_S: usize = 3;
/// Share of its length after which an effort counts as completed.
const COMPLETED: f64 = 0.95;

/// One effort of a ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effort {
    /// Its name: what the workout calls it, counted if there are several.
    pub name: String,
    /// When it began, in ride time; `None` if it was not reached.
    pub start_s: Option<f64>,
    /// Time ridden in it.
    pub ridden: Span,
    /// Its planned length.
    pub planned: Span,
    /// Whether it was ridden to its end, or nearly.
    pub is_completed: bool,
    /// Lowest and highest power planned, in watts; none in a free ride.
    pub target_w: Option<(f64, f64)>,
    /// Average power.
    pub average_power_w: Option<f64>,
    /// Average heart rate.
    pub average_heart_rate: Option<f64>,
    /// Highest heart rate.
    pub max_heart_rate: Option<f64>,
    /// Average cadence.
    pub average_cadence: Option<f64>,
    /// Share of the time ridden with the power on target, 0 to 1; none without a
    /// target.
    pub on_target: Option<f64>,
}

/// One second of a ride and the step of the workout it belongs to.
pub(crate) type StepSecond<'a> = (Option<usize>, &'a Second);

/// Lowest, middle and highest power of a step.
fn power(target: TargetRecord) -> Option<(f64, f64, f64)> {
    let (one, other) = match target {
        TargetRecord::Steady { watts } => (watts, watts),
        TargetRecord::Range { low, high } => (low, high),
        TargetRecord::Ramp { from, to } => (from, to),
        TargetRecord::FreeRide => return None,
    };
    let (one, other) = (f64::from(one), f64::from(other));
    Some((one.min(other), f64::midpoint(one, other), one.max(other)))
}

/// Which steps make each effort.
pub(crate) fn find(workout: &WorkoutRecord, zones: &PowerZones) -> Vec<Range<usize>> {
    let ftp = Watts(workout.ftp_w);
    let zone = |step: &StepRecord| Some(zones.index_of(power(step.target)?.1, ftp));
    let hardest = workout.steps.iter().filter_map(zone).max();
    let Some(needed) = hardest.map(|hardest| hardest.min(EFFORT_ZONE)) else {
        return Vec::new();
    };
    let mut efforts: Vec<Range<usize>> = Vec::new();
    for (index, step) in workout.steps.iter().enumerate() {
        if zone(step).is_none_or(|zone| zone < needed) {
            continue;
        }
        match efforts.last_mut() {
            Some(last) if last.end == index => last.end = index + 1,
            _ => efforts.push(index..index + 1),
        }
    }
    efforts
}

/// How the ride met the efforts of its workout.
pub(crate) fn of_ride(
    workout: &WorkoutRecord,
    zones: &PowerZones,
    seconds: &[StepSecond<'_>],
) -> Vec<Effort> {
    let efforts = find(workout, zones);
    let is_one = efforts.len() == 1;
    (1..)
        .zip(efforts)
        .map(|(number, steps)| {
            let cue = workout.steps[steps.start]
                .cue
                .as_deref()
                .unwrap_or("Effort");
            let name = if is_one {
                cue.to_owned()
            } else {
                format!("{cue} {number}")
            };
            of_steps(name, workout, steps, seconds)
        })
        .collect()
}

fn of_steps(
    name: String,
    workout: &WorkoutRecord,
    steps: Range<usize>,
    seconds: &[StepSecond<'_>],
) -> Effort {
    let planned = &workout.steps[steps.clone()];
    let is_within = |step: &Option<usize>| step.is_some_and(|step| steps.contains(&step));
    let ridden: Vec<(usize, &StepSecond<'_>)> = seconds
        .iter()
        .enumerate()
        .filter(|(_, (step, _))| is_within(step))
        .collect();
    let average = |pick: fn(&Second) -> Option<f64>| {
        mean(&ridden.iter().map(|(_, (_, s))| pick(s)).collect::<Vec<_>>())
    };
    let judged: Vec<bool> = ridden
        .iter()
        .filter_map(|&(at, &(step, second))| {
            let target = second.target?;
            let (low, _, high) = power(workout.steps[step?].target)?;
            // A range is met anywhere within it.
            let half = match workout.steps[step?].target {
                TargetRecord::Range { .. } => (high - low) / 2.0,
                _ => 0.0,
            };
            let from = (at + 1).saturating_sub(AVERAGE_S);
            let recent: Vec<_> = seconds[from..=at].iter().map(|(_, s)| s.power).collect();
            let power = mean(&recent)?;
            Some((power - target).abs() <= tolerance(target).max(half))
        })
        .collect();
    let powers = planned.iter().filter_map(|step| power(step.target));
    let length = Duration::from_millis(planned.iter().map(|step| step.duration_ms).sum());
    let time = Duration::from_secs(ridden.len() as u64);
    Effort {
        name,
        start_s: ridden.first().map(|(at, _)| *at as f64),
        ridden: Span::ridden(time),
        is_completed: time.as_secs_f64() >= length.as_secs_f64() * COMPLETED,
        planned: Span::ridden(length),
        target_w: powers.fold(None, |range: Option<(f64, f64)>, (low, _, high)| {
            Some(range.map_or((low, high), |(l, h)| (l.min(low), h.max(high))))
        }),
        average_power_w: average(|s| s.power),
        average_heart_rate: average(|s| s.heart_rate),
        max_heart_rate: ridden
            .iter()
            .filter_map(|(_, (_, s))| s.heart_rate)
            .reduce(f64::max),
        average_cadence: average(|s| s.cadence),
        on_target: (!judged.is_empty())
            .then(|| judged.iter().filter(|&&is_on| is_on).count() as f64 / judged.len() as f64),
    }
}

/// The share of the time of all efforts that was on target.
pub(crate) fn on_target(efforts: &[Effort]) -> Option<f64> {
    let judged: Vec<(f64, f64)> = efforts
        .iter()
        .filter_map(|effort| Some((effort.on_target?, effort.ridden.s)))
        .collect();
    let time: f64 = judged.iter().map(|(_, time)| time).sum();
    (time > 0.0).then(|| judged.iter().map(|(share, time)| share * time).sum::<f64>() / time)
}

#[cfg(test)]
pub(crate) mod tests {
    use coach_core::units::Instant;

    use super::*;

    pub(crate) fn second(at: u64, power: f64, target: Option<f64>) -> Second {
        Second {
            at: Instant(at * 1000),
            power: Some(power),
            target,
            power2: None,
            cadence: Some(90.0),
            heart_rate: Some(150.0),
            speed: None,
            temperature: None,
            right_balance: None,
            position: None,
            distance_m: None,
            ascent_m: None,
        }
    }

    fn step(seconds: u64, target: TargetRecord, cue: &str) -> StepRecord {
        StepRecord {
            duration_ms: seconds * 1000,
            target,
            cue: Some(cue.to_owned()),
            cadence_rpm: None,
        }
    }

    fn steady(seconds: u64, watts: i16, cue: &str) -> StepRecord {
        step(seconds, TargetRecord::Steady { watts }, cue)
    }

    fn workout(steps: Vec<StepRecord>) -> WorkoutRecord {
        WorkoutRecord {
            name: "w".to_owned(),
            ftp_w: 200,
            steps,
        }
    }

    #[test]
    fn efforts_are_what_the_rider_would_call_so() {
        let zones = PowerZones::default();
        // Twice under and over with an easy part between.
        let over_under = workout(vec![
            steady(60, 100, "Warm-up"),
            steady(60, 184, "Under"),
            steady(60, 216, "Over"),
            steady(60, 100, "Easy"),
            steady(60, 184, "Under"),
            steady(60, 216, "Over"),
        ]);
        assert_eq!(find(&over_under, &zones), [1..3, 4..6]);
        // Nothing hard: the steady part.
        let endurance = workout(vec![
            steady(60, 90, "Warm-up"),
            steady(600, 132, "Endurance"),
            steady(60, 90, "Cool-down"),
        ]);
        assert_eq!(find(&endurance, &zones), [Range { start: 1, end: 2 }]);
        assert!(find(&workout(vec![step(60, TargetRecord::FreeRide, "")]), &zones).is_empty());
    }

    #[test]
    fn a_ride_is_held_against_its_targets() {
        let range = TargetRecord::Range {
            low: 180,
            high: 220,
        };
        let workout = workout(vec![
            steady(2, 100, "Easy"),
            step(10, range, "Hard"),
            steady(2, 100, "Easy"),
            steady(10, 200, "Hard"),
        ]);
        // Ten seconds in the range, two easy, then five of ten at far too little.
        let ride: Vec<Second> = (0..2)
            .map(|at| (at, 100.0, 100.0))
            .chain((2..12).map(|at| (at, 218.0, 200.0)))
            .chain((12..14).map(|at| (at, 100.0, 100.0)))
            .chain((14..19).map(|at| (at, 150.0, 200.0)))
            .map(|(at, power, target)| second(at, power, Some(target)))
            .collect();
        let steps = [(0, 0..2), (1, 2..12), (2, 12..14), (3, 14..19)];
        let seconds: Vec<StepSecond<'_>> = steps
            .into_iter()
            .flat_map(|(step, range)| ride[range].iter().map(move |s| (Some(step), s)))
            .collect();
        let efforts = of_ride(&workout, &PowerZones::default(), &seconds);
        assert_eq!(efforts.len(), 2);
        let first = &efforts[0];
        assert_eq!((&*first.name, first.start_s), ("Hard 1", Some(2.0)));
        assert_eq!(first.target_w, Some((180.0, 220.0)));
        assert_eq!(first.average_power_w, Some(218.0));
        // The average of 3 s takes two of them to arrive.
        assert_eq!(first.on_target, Some(0.8));
        assert!(first.is_completed && !efforts[1].is_completed);
        assert_eq!(efforts[1].on_target, Some(0.0));
        assert_eq!(on_target(&efforts).map(|s| (s * 15.0).round()), Some(8.0));
    }
}
