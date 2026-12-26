//! The road of a gear.

use crate::codec::ftms::SimulationParameters;
use crate::physics::RidingParameters;
use crate::units::{GradePercent, MetresPerSecond};

use super::GearsConfig;

const GRAVITY: f64 = 9.806_65;
/// The most that FTMS can say.
const MAX_ROLLING: f64 = 0.0255;
const MAX_WIND: f64 = 2.55;
/// Finer slopes are not told, in percent: a few tenths of a newton.
const GRADE_STEP: f64 = 0.05;

/// How a gear changes the road.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Scale {
    /// Speed of the bicycle for that of the trainer's wheel.
    pub(super) speed: f64,
    /// What this trainer needs on top.
    pub(super) trim: f64,
}

impl Scale {
    /// The road to tell the trainer so that the cranks feel this gradient in this
    /// gear, and whether it is more than the trainer can do.
    pub(super) fn road(
        self,
        riding: &RidingParameters,
        grade: GradePercent,
        config: &GearsConfig,
        trainer_mass: f64,
    ) -> (SimulationParameters, bool) {
        let grade = if grade.0.is_finite() {
            f64::from(grade.0)
        } else {
            0.0
        };
        // What the drivetrain takes is felt at the pedals, too.
        let trim = self.trim / riding.efficiency.clamp(0.5, 1.0);
        let weight = trim * self.speed * riding.mass / trainer_mass;
        let wind = trim * self.speed.powi(3) * riding.drag_area * riding.air_density;
        let rolling = weight * riding.rolling_resistance;
        let told_rolling = rolling.min(MAX_ROLLING);
        let slope = weight * grade + (rolling - told_rolling) * 100.0;
        let (low, high) = (f64::from(config.min_grade.0), f64::from(config.max_grade.0));
        let road = SimulationParameters {
            wind_speed: MetresPerSecond(0.0),
            grade: GradePercent(slope.min(high).max(low) as f32),
            rolling_resistance: told_rolling as f32,
            wind_resistance: wind.min(MAX_WIND) as f32,
        };
        (road, slope > high || wind > MAX_WIND)
    }
}

/// The force a trainer that assumes this mass makes of a road at this speed of its
/// wheel, in newtons. It does not push.
pub(super) fn force(road: &SimulationParameters, speed: f64, mass: f64) -> f64 {
    balance(road, speed, mass).max(0.0)
}

/// The same, negative where the road goes down more than it holds back.
pub(super) fn balance(road: &SimulationParameters, speed: f64, mass: f64) -> f64 {
    let (slope, wind) = parts(road, mass);
    slope + wind * speed * speed
}

/// Its force in newtons where the wheel stands, and what comes to that with the square of the speed.
pub(super) fn parts(road: &SimulationParameters, mass: f64) -> (f64, f64) {
    let slope = f64::from(road.grade.0) / 100.0 + f64::from(road.rolling_resistance);
    (
        mass * GRAVITY * slope,
        0.5 * f64::from(road.wind_resistance),
    )
}

/// By how much force the same road can differ from one time that it is told to another: a step
/// of its slope, and a little for the arithmetic.
pub(super) fn a_step(mass: f64) -> f64 {
    1.01 * GRADE_STEP / 100.0 * mass * GRAVITY
}

/// The road as it is told: with so much slope, up to the steepest, that at this speed of the
/// trainer's wheel its force is `force`. With the speed the force then still changes as this road's
/// would. What the coarse steps of the wind resistance leave out goes into the slope, too.
pub(super) fn told(
    road: &SimulationParameters,
    speed: f64,
    force: f64,
    steepest: f64,
    mass: f64,
) -> SimulationParameters {
    let coarse = SimulationParameters {
        rolling_resistance: (road.rolling_resistance * 10_000.0).round() / 10_000.0,
        wind_resistance: (road.wind_resistance * 100.0).round() / 100.0,
        ..*road
    };
    let off = (balance(&coarse, speed, mass) - force) / (mass * GRAVITY) * 100.0;
    let grade = (f64::from(road.grade.0) - off).min(steepest);
    SimulationParameters {
        // Downwards: never more than asked.
        grade: GradePercent(((grade / GRADE_STEP + 1e-3).floor() * GRADE_STEP) as f32),
        ..coarse
    }
}
