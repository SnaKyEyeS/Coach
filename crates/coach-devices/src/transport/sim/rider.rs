//! The person on the simulated bike, and a small seeded random source.

use std::time::Duration;

use coach_core::codec::ftms::SimulationParameters;
use coach_core::gears::sim::{RoadPlant, RoadPlantConfig};
use coach_core::units::{GradePercent, MetresPerSecond, Rpm};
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
    /// On a road, a trainer with one real gear and a flywheel. Without it the rider keeps
    /// the cadence and only the power tells the road.
    pub(super) has_one_gear: bool,
    /// What he gives on that trainer, in watts.
    effort: f64,
    /// That trainer while it simulates a road; and any trainer while its wheel runs on without
    /// the legs, or faster than they turn.
    plant: Option<RoadPlant>,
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
            has_one_gear: false,
            effort: RoadPlantConfig::default().power,
            plant: None,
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
        self.turn_the_wheel(seconds);
        if self.is_on_one_gear() {
            // The plant says the power and the cadence.
        } else if self.cadence > 0.0 {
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

    /// Whether the legs drive a trainer with one gear on a road.
    fn is_on_one_gear(&self) -> bool {
        self.has_one_gear && self.cadence > 0.0 && matches!(self.load, Some(Load::Road(_)))
    }

    /// The wheel by itself: with one gear on a road, and whenever the legs do not drive it.
    fn turn_the_wheel(&mut self, seconds: f64) {
        let is_driven = self.is_on_one_gear();
        if !is_driven && self.cadence > 0.0 {
            // It runs on until the legs have come up to it.
            let is_ahead = |plant: &RoadPlant| f64::from(plant.speed().0) > self.driven_speed();
            if !self.plant.as_ref().is_some_and(is_ahead) {
                if self.plant.take().is_some() && self.has_one_gear {
                    self.cadence = CADENCE_RPM;
                }
                return;
            }
        }
        let speed = MetresPerSecond(self.wheel_speed() as f32);
        let rpm = Rpm(self.cadence as f32);
        let plant = self.plant.get_or_insert_with(|| {
            let config = RoadPlantConfig::default();
            // On one gear the legs that he says he turns are what drives it.
            if is_driven {
                RoadPlant::new(config, rpm)
            } else {
                RoadPlant::rolling(config, speed)
            }
        });
        plant.config.power = if is_driven { self.effort } else { 0.0 };
        plant.simulate(match self.load {
            Some(Load::Road(road)) => road,
            Some(Load::Power(watts)) => braking(watts.as_f64() / f64::from(speed.0).max(1.0)),
            Some(Load::Level(_)) | None => SimulationParameters::default(),
        });
        plant.advance(seconds);
        if is_driven {
            self.cadence = f64::from(plant.cadence().0);
            self.power = plant.power().as_f64();
        }
    }

    /// The rider turns the cranks like this from now on.
    pub(super) fn set_cadence(&mut self, rpm: f64) {
        let was_resting = self.cadence <= 0.0;
        let speed = MetresPerSecond(self.wheel_speed() as f32);
        self.cadence = rpm.max(0.0);
        if rpm <= 0.0 {
            self.power = 0.0;
            self.plant = Some(RoadPlant::rolling(RoadPlantConfig::default(), speed));
        } else if !was_resting {
            self.plant = None;
        }
    }

    /// What he gives on a trainer with one gear.
    pub(super) fn set_effort(&mut self, watts: f64) {
        self.effort = watts;
    }

    /// Speed of the trainer's wheel, in m/s.
    pub(super) fn wheel_speed(&self) -> f64 {
        match &self.plant {
            Some(plant) => f64::from(plant.speed().0),
            None => self.driven_speed(),
        }
    }

    /// The same where only the power tells it.
    fn driven_speed(&self) -> f64 {
        self.power.max(0.0).cbrt() * 1.9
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

/// A road that brakes with so many newtons at any speed, for the mass that the trainer assumes.
fn braking(newtons: f64) -> SimulationParameters {
    let percent = newtons / (RoadPlantConfig::default().mass * 9.806_65) * 100.0;
    SimulationParameters {
        grade: GradePercent(percent as f32),
        ..SimulationParameters::default()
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
