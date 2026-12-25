//! The power of the whole workout so far, over its strip.
//!
//! It is placed by where in the workout a second was ridden and not by the time that has
//! passed: after a skip or a step back the two differ, and the line has to stand over the
//! blocks it belongs to. What the rider adds to a step moves what comes after it, the line
//! included.

use std::time::Duration;

use coach_session::RideSnapshot;
use serde::{Deserialize, Serialize};

use super::workout::full_height;
use crate::preview::{ZoneTime, zone_times};

/// Places along the strip. The graph is some thousand pixels wide.
const PLACES: usize = 600;
/// No place stands for less than this: there is one power a second.
const SHORTEST_PLACE: Duration = Duration::from_secs(1);
/// The line is cut here, in heights of the strip: a sprint may be far above its blocks.
const HIGHEST: f64 = 1.5;
/// How often the times in the zones are told, however slowly the places fill.
const ZONES_EVERY: Duration = Duration::from_secs(10);

/// What was ridden so far, as far as it is drawn. It is told again when another place of
/// the line is full, and at least every ten seconds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideCurve {
    /// The mean power in each of the places the strip is divided into, all equally wide.
    /// Heights are those of the strip: 1 is its top, and a sprint may be above. None:
    /// nothing was ridden there, because it is still to come or was skipped. A part that
    /// was ridden again has what was ridden last. Empty without a workout.
    pub heights: Vec<Option<f32>>,
    /// How far along the strip the ride was when this was told, 0 to 1.
    pub until: f32,
    /// The time spent in each zone so far. Empty without an FTP.
    pub zone_times: Vec<ZoneTime>,
}

/// How the strip is divided.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Places {
    count: usize,
    width: Duration,
}

impl Places {
    /// None without a workout.
    fn of(ride: &RideSnapshot) -> Option<Self> {
        let total = coach_session::total_duration(&ride.steps);
        let count = total.div_duration_f64(SHORTEST_PLACE).floor() as usize;
        let count = count.clamp(1, PLACES);
        (!total.is_zero()).then(|| Self {
            count,
            width: total / count as u32,
        })
    }

    /// The place this is in.
    fn at(self, position: Duration) -> usize {
        let place = position.div_duration_f64(self.width).floor() as usize;
        place.min(self.count - 1)
    }
}

/// While this is the same there is nothing new to draw.
#[derive(Debug, PartialEq)]
pub(super) struct Told {
    places: Option<(Places, usize)>,
    /// The scale: another with another intensity.
    full_w: Option<f64>,
    zones: u64,
    /// After a step back the place may be the same.
    step: Option<usize>,
}

impl Told {
    pub(super) fn of(ride: &RideSnapshot, aim: Option<f64>) -> Self {
        Self {
            places: Places::of(ride).map(|places| (places, places.at(ride.position()))),
            full_w: full_height(ride, aim),
            zones: ride.elapsed.as_secs() / ZONES_EVERY.as_secs(),
            step: ride.step.map(|step| step.index),
        }
    }
}

fn heights(ride: &RideSnapshot, aim: Option<f64>) -> Vec<Option<f32>> {
    let Some((places, full_w)) = Places::of(ride).zip(full_height(ride, aim)) else {
        return Vec::new();
    };
    // Where each step begins, with what was added to those before.
    let mut begin = Duration::ZERO;
    let begins: Vec<Duration> = ride
        .steps
        .iter()
        .map(|step| {
            let here = begin;
            begin += step.length();
            here
        })
        .collect();
    let mut sums = vec![(0.0, 0_u32); places.count];
    for second in ride.ridden.iter() {
        let Some((begin, step)) = begins.get(second.step).zip(ride.steps.get(second.step)) else {
            continue;
        };
        if let Some(watts) = second.power.filter(|_| second.at < step.length()) {
            let (sum, count) = &mut sums[places.at(*begin + second.at)];
            *sum += watts.as_f64();
            *count += 1;
        }
    }
    // The place he is in is not full yet.
    if ride.step.is_some() {
        sums[places.at(ride.position())] = (0.0, 0);
    }
    let height = |(sum, count): (f64, u32)| {
        let watts = sum / f64::from(count.max(1));
        (count > 0).then(|| (watts / full_w).min(HIGHEST) as f32)
    };
    sums.into_iter().map(height).collect()
}

/// The curve as it is now.
pub(super) fn curve(ride: &RideSnapshot, aim: Option<f64>) -> RideCurve {
    let total = coach_session::total_duration(&ride.steps);
    RideCurve {
        heights: heights(ride, aim),
        until: if total.is_zero() {
            0.0
        } else {
            ride.position().div_duration_f32(total)
        },
        zone_times: match ride.ftp {
            Some(_) => zone_times(&ride.time_in_zones),
            None => Vec::new(),
        },
    }
}
