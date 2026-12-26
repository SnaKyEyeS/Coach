//! What is not known about a trainer beforehand, measured while it is ridden.

use crate::rise::MOST_OFF;
use crate::units::{Instant, MetresPerSecond, Rpm, Watts};

/// Developments a bicycle on a trainer can have, in metres.
const PLAUSIBLE: core::ops::RangeInclusive<f64> = 2.0..=14.0;
/// Below this the speed and the cadence are too coarse to compare.
const LEAST_CADENCE: f32 = 50.0;
/// How many readings the development is the median of, and how many it takes at first.
const READINGS: usize = 15;
const FIRST_READINGS: usize = 5;
/// A difference smaller than this is not worth another road.
const SAME: f64 = 0.015;

/// Metres the trainer's wheel goes in a turn of the cranks.
#[derive(Debug, Clone)]
pub(super) struct Development {
    metres: f64,
    readings: Vec<f64>,
}

impl Development {
    pub(super) fn new(assumed: f64) -> Self {
        Self {
            metres: assumed.clamp(*PLAUSIBLE.start(), *PLAUSIBLE.end()),
            readings: Vec::new(),
        }
    }

    pub(super) fn metres(&self) -> f64 {
        self.metres
    }

    /// The trainer's speed at a steady cadence. Whether it is another gear now.
    pub(super) fn speed(&mut self, speed: MetresPerSecond, cadence: Option<Rpm>) -> bool {
        let Some(cadence) = cadence.filter(|rpm| rpm.0 >= LEAST_CADENCE) else {
            return false;
        };
        let metres = f64::from(speed.0) * 60.0 / f64::from(cadence.0);
        if !PLAUSIBLE.contains(&metres) {
            return false;
        }
        if self.readings.len() == READINGS {
            self.readings.remove(0);
        }
        self.readings.push(metres);
        if self.readings.len() < FIRST_READINGS {
            return false;
        }
        let mut sorted = self.readings.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let is_new = (median / self.metres - 1.0).abs() > SAME;
        if is_new {
            self.metres = median;
        }
        is_new
    }
}

/// How far the trim may go either way.
const RANGE: (f64, f64) = (0.6, MOST_OFF);
/// How fast it goes there, per second.
const PACE: f64 = 0.01;
/// Length of a comparison.
const WINDOW_MS: u64 = 5000;
const LEAST_SAMPLES: usize = 4;
/// Longest gap between two readings of one comparison.
const GAP_MS: u64 = 2000;
/// Largest change of cadence in one.
const STEADY: f32 = 6.0;
/// Largest change of the expected load in one.
const STEADY_LOAD: f64 = 1.15;
/// Less than this is not compared, in watts: a KICKR CORE 2 told to simulate a level
/// road without any resistance still took 90 to 110 W at 90 rpm.
const LEAST_POWER: f64 = 110.0;
/// Weight of a comparison once there have been some.
const LEAST_WEIGHT: f64 = 0.1;
/// What a healthy trainer and power meter can differ by.
const BELIEVABLE: core::ops::RangeInclusive<f64> = 0.33..=3.0;

/// One comparison of the power meter with what the trainer was asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimReading {
    /// Average power the road told to the trainer takes, in watts.
    pub expected: f64,
    /// Average power measured, without what went into the flywheel.
    pub measured: f64,
    /// Where the trim is going, after this.
    pub trim: f64,
}

#[derive(Debug, Clone, Copy)]
struct Taken {
    watts: f64,
    cadence: f32,
    speed: f64,
    expected: f64,
    at: Instant,
}

/// What the forces of the road are multiplied by so that the pedals feel them.
#[derive(Debug, Clone, Default)]
pub(super) struct Trim {
    /// Mass of the trainer's flywheel, in kg.
    flywheel: f64,
    /// Logarithms of what is learned and what is applied.
    learned: f64,
    applied: f64,
    comparisons: u32,
    window: Vec<Taken>,
    /// The trainer is asked for something else than the road: nothing to compare.
    pub(super) is_frozen: bool,
    pub(super) reading: Option<TrimReading>,
}

impl Trim {
    pub(super) fn new(flywheel: f64) -> Self {
        Self {
            flywheel,
            ..Self::default()
        }
    }

    /// What was learned with another real gear in mind was about that gear and not about the
    /// trainer.
    pub(super) fn begin_anew(&mut self) {
        *self = Self::new(self.flywheel);
    }

    pub(super) fn factor(&self) -> f64 {
        self.applied.exp()
    }

    /// Goes on towards what was learned.
    pub(super) fn advance(&mut self, millis: u64) {
        let most = PACE * millis as f64 / 1000.0;
        self.applied += (self.learned - self.applied).clamp(-most, most);
    }

    /// A power, with the speed of the trainer's wheel and the power expected there.
    pub(super) fn power(
        &mut self,
        watts: Watts,
        cadence: Option<Rpm>,
        expected: Option<(f64, f64)>,
        at: Instant,
    ) {
        let (Some(cadence), Some((speed, expected))) = (cadence, expected) else {
            self.window.clear();
            return;
        };
        let taken = Taken {
            watts: watts.as_f64(),
            cadence: cadence.0,
            speed,
            expected,
            at,
        };
        if self.is_frozen || watts.0 <= 0 || cadence.0 < LEAST_CADENCE || !self.fits(&taken) {
            self.window.clear();
        }
        if self.is_frozen || watts.0 <= 0 || cadence.0 < LEAST_CADENCE {
            return;
        }
        self.window.push(taken);
        let (first, last) = (self.window[0], taken);
        let millis = last.at.millis_since(first.at);
        if millis < WINDOW_MS || self.window.len() < LEAST_SAMPLES {
            return;
        }
        // The trainer needs a moment to follow, so the first readings are of the load
        // before only if it changed: then the window began anew.
        let average = |of: fn(&Taken) -> f64| {
            self.window.iter().map(of).sum::<f64>() / self.window.len() as f64
        };
        let speeding_up = self.flywheel * (last.speed.powi(2) - first.speed.powi(2))
            / 2.0
            / (millis as f64 / 1000.0);
        let measured = average(|taken| taken.watts) - speeding_up;
        let expected = average(|taken| taken.expected);
        self.window.clear();
        self.window.push(taken);
        if expected < LEAST_POWER || !BELIEVABLE.contains(&(measured / expected)) {
            return;
        }
        self.comparisons += 1;
        let weight = (1.0 / f64::from(self.comparisons + 1)).max(LEAST_WEIGHT);
        let missing = (expected / measured).ln();
        self.learned =
            (self.learned + weight * (missing - self.learned)).clamp(RANGE.0.ln(), RANGE.1.ln());
        self.reading = Some(TrimReading {
            expected,
            measured,
            trim: self.learned.exp(),
        });
    }

    /// Whether a reading belongs to the comparison under way.
    fn fits(&self, taken: &Taken) -> bool {
        let is_recent = self
            .window
            .last()
            .is_none_or(|last| taken.at.millis_since(last.at) <= GAP_MS);
        is_recent
            && self.window.iter().all(|other| {
                let load = taken.expected.max(1.0) / other.expected.max(1.0);
                (taken.cadence - other.cadence).abs() <= STEADY
                    && (1.0 / STEADY_LOAD..=STEADY_LOAD).contains(&load)
            })
    }
}
