//! A simulated trainer in simulation mode, and a rider on it, to try the gears on. Pure:
//! the same calls give the same ride.
//!
//! - One real gear: the speed of the wheel is the cadence times a fixed development.
//! - The brake makes the force of the road it is told, for the mass it assumes, times a
//!   gain that stands for its calibration, with a lag. It cannot push, cannot go below
//!   the friction it has anyway, and cannot do more than the steepest slope it knows.
//! - The wheel has the inertia of a flywheel, so the cadence changes with what is left
//!   between the rider and the brake.
//! - The rider makes a constant power as long as the torque is within his strength and
//!   the legs do not spin faster than they can.
//!
//! Not modelled: how a real trainer regulates its brake, what it does with rolling
//! resistance and wind (some may ignore them), an inertia that it simulates, the noise
//! of pedal strokes, and a rider who answers a harder gear with more power.

use crate::codec::ftms::SimulationParameters;
use crate::units::{GradePercent, MetresPerSecond, Rpm, Watts};

use super::road::force;

/// In seconds.
const STEP: f64 = 0.05;

/// Properties of the simulated trainer and rider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadPlantConfig {
    /// Metres the wheel goes in a turn of the cranks. Default 7.5.
    pub development: f64,
    /// Mass the trainer assumes, in kg. Default 80.
    pub mass: f64,
    /// Force made for each newton it means to make. Default 1.
    pub gain: f64,
    /// Force there always is, in newtons. Default 6.
    pub friction: f64,
    /// Steepest slope it can make, in percent. Default 16.
    pub steepest: f64,
    /// Time constant with which it follows, in seconds. Default 0.7.
    pub lag: f64,
    /// Mass of the flywheel as felt at the speed of the wheel, in kg. Default 62, as
    /// fitted to the first rides on a KICKR CORE 2 in simulation mode.
    pub flywheel: f64,
    /// Power of the rider, in watts. Default 180.
    pub power: f64,
    /// Torque the rider can hold, in N·m. Default 60.
    pub strength: f64,
    /// Cadence the legs do not exceed. Default 125 rpm.
    pub fastest: f64,
}

impl Default for RoadPlantConfig {
    fn default() -> Self {
        Self {
            development: 7.5,
            mass: 80.0,
            gain: 1.0,
            friction: 6.0,
            steepest: 16.0,
            lag: 0.7,
            flywheel: 62.0,
            power: 180.0,
            strength: 60.0,
            fastest: 125.0,
        }
    }
}

/// The simulated trainer and rider.
#[derive(Debug, Clone)]
pub struct RoadPlant {
    /// Its properties; they may be changed while it runs.
    pub config: RoadPlantConfig,
    road: SimulationParameters,
    /// Of the wheel, in m/s.
    speed: f64,
    /// Of the brake, in newtons.
    force: f64,
    /// Of the rider now, in watts.
    power: f64,
}

impl RoadPlant {
    /// A rider whose legs turn at this cadence, on a level road.
    #[must_use]
    pub fn new(config: RoadPlantConfig, cadence: Rpm) -> Self {
        Self {
            speed: f64::from(cadence.0) / 60.0 * config.development,
            force: config.friction,
            power: 0.0,
            road: SimulationParameters::default(),
            config,
        }
    }

    /// Gives the trainer a road.
    pub fn simulate(&mut self, road: SimulationParameters) {
        self.road = road;
    }

    /// Lets time pass, in seconds.
    pub fn advance(&mut self, seconds: f64) {
        let config = self.config;
        let road = SimulationParameters {
            grade: GradePercent(self.road.grade.0.min(config.steepest as f32)),
            ..self.road
        };
        for _ in 0..(seconds / STEP).round() as u32 {
            let aim = (config.gain * force(&road, self.speed, config.mass)).max(config.friction);
            self.force += (aim - self.force) * (1.0 - (-STEP / config.lag).exp());
            let turning = core::f64::consts::TAU / config.development;
            let strongest = config.strength * turning;
            let push = if self.cadence_rpm() >= config.fastest {
                strongest.min(self.force)
            } else {
                strongest.min(config.power / self.speed.max(0.1))
            };
            self.power = push * self.speed;
            self.speed = (self.speed + (push - self.force) / config.flywheel * STEP).max(0.0);
        }
    }

    fn cadence_rpm(&self) -> f64 {
        self.speed / self.config.development * 60.0
    }

    /// The cadence.
    #[must_use]
    pub fn cadence(&self) -> Rpm {
        Rpm(self.cadence_rpm() as f32)
    }

    /// The power at the pedals.
    #[must_use]
    pub fn power(&self) -> Watts {
        Watts::rounded(self.power)
    }

    /// The power the brake takes at this cadence.
    #[must_use]
    pub fn load(&self) -> f64 {
        self.force * self.speed
    }

    /// The speed the trainer reports.
    #[must_use]
    pub fn speed(&self) -> MetresPerSecond {
        MetresPerSecond(self.speed as f32)
    }
}
