//! The person on the simulated bike, and a small seeded random source.

use std::time::Duration;

use tokio::time::Instant;

use crate::control::Load;

/// Power without any trainer command.
const FREE_RIDE_WATTS: f64 = 150.0;
/// What a percent of gradient, or of the brake, adds to it.
const WATTS_PER_GRADE: f64 = 20.0;
const WATTS_PER_LEVEL: f64 = 2.0;
/// The most the rider can do against a road or a brake.
const STRONGEST: f64 = 500.0;
/// Time constant of the approach to the target power.
const LAG_SECONDS: f64 = 2.0;
/// Cadence held by the rider.
const CADENCE_RPM: f64 = 88.0;

/// The rider's effort over time.
pub(super) struct Rider {
    updated: Instant,
    /// What the trainer makes the rider push against; `None` when it is free.
    pub(super) load: Option<Load>,
    pub(super) power: f64,
    pub(super) cadence: f64,
    /// Crank revolutions since the start, fractional.
    revolutions: f64,
    /// Whole revolutions and the time of the last one, in 1/1024 s.
    last_event: (u64, u64),
    elapsed: Duration,
}

impl Rider {
    pub(super) fn new() -> Self {
        Self {
            updated: Instant::now(),
            load: None,
            power: FREE_RIDE_WATTS,
            cadence: CADENCE_RPM,
            revolutions: 0.0,
            last_event: (0, 0),
            elapsed: Duration::ZERO,
        }
    }

    pub(super) fn advance(&mut self, now: Instant) {
        let step = now.saturating_duration_since(self.updated);
        if step.is_zero() {
            return;
        }
        self.updated = now;
        self.elapsed += step;
        let seconds = step.as_secs_f64();
        if self.cadence > 0.0 {
            let target = self.effort();
            self.power += (target - self.power) * (1.0 - (-seconds / LAG_SECONDS).exp());
        } else {
            // Legs at rest make no power, whatever the trainer asks for.
            self.power = 0.0;
        }
        self.revolutions += self.cadence / 60.0 * seconds;
        let whole = self.revolutions.floor();
        if whole > self.last_event.0 as f64 && self.cadence > 0.0 {
            let since = (self.revolutions - whole) * 60.0 / self.cadence;
            let at = (self.elapsed.as_secs_f64() - since) * 1024.0;
            self.last_event = (whole as u64, at.round() as u64);
        }
    }

    /// The power this rider settles at.
    fn effort(&self) -> f64 {
        let against = |watts: f64| (FREE_RIDE_WATTS + watts).clamp(0.0, STRONGEST);
        match self.load {
            None => FREE_RIDE_WATTS,
            Some(Load::Power(watts)) => watts.as_f64(),
            Some(Load::Road(road)) => against(f64::from(road.grade.0) * WATTS_PER_GRADE),
            Some(Load::Level(level)) => against(f64::from(level.as_percent()) * WATTS_PER_LEVEL),
        }
    }

    /// The crank counters as a sensor reports them, wrapping.
    pub(super) fn crank(&self) -> (u16, u16) {
        (self.last_event.0 as u16, self.last_event.1 as u16)
    }
}

/// `SplitMix64`: enough randomness for sensor noise, reproducible.
pub(super) struct Noise(u64);

impl Noise {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `-amplitude..=amplitude`.
    pub(super) fn jitter(&mut self, amplitude: i16) -> i16 {
        let span = u64::from(amplitude.unsigned_abs()) * 2 + 1;
        (self.next() % span) as i16 - amplitude
    }
}
