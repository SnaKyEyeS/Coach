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
//! - There is a freewheel: legs that give nothing stand still, and the wheel runs on until the
//!   brake has stopped it. When they push again they are at its speed at once.
//!
//! Not modelled: how a real trainer regulates its brake, what it does with rolling
//! resistance and wind (some may ignore them), an inertia that it simulates, the noise
//! of pedal strokes, and a rider who answers a harder gear with more power.

use crate::codec::ftms::SimulationParameters;
use crate::road_load::PlayedShelter;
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
    /// Time that has passed and was less than a step, in seconds.
    left: f64,
}

impl RoadPlant {
    /// A rider whose legs turn at this cadence, on a level road.
    #[must_use]
    pub fn new(config: RoadPlantConfig, cadence: Rpm) -> Self {
        Self {
            speed: f64::from(cadence.0) / 60.0 * config.development,
            force: config.friction,
            power: 0.0,
            left: 0.0,
            road: SimulationParameters::default(),
            config,
        }
    }

    /// A wheel that turns at this speed already, on a level road.
    #[must_use]
    pub fn rolling(config: RoadPlantConfig, speed: MetresPerSecond) -> Self {
        Self {
            speed: speed.0.into(),
            ..Self::new(config, Rpm(0.0))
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
        self.left += seconds;
        let steps = (self.left / STEP).round();
        self.left -= steps * STEP;
        for _ in 0..steps as u32 {
            let aim = (config.gain * force(&road, self.speed, config.mass)).max(config.friction);
            self.force += (aim - self.force) * (1.0 - (-STEP / config.lag).exp());
            let turning = core::f64::consts::TAU / config.development;
            let strongest = config.strength * turning;
            let able = strongest.min(config.power / self.speed.max(0.1));
            // Legs that cannot turn faster give no more than keeps the wheel at its speed.
            let push = if self.cadence_rpm() >= config.fastest {
                able.min(self.force)
            } else {
                able
            };
            self.power = push * self.speed;
            self.speed = (self.speed + (push - self.force) / config.flywheel * STEP).max(0.0);
        }
    }

    /// Of cranks that drive the wheel.
    fn cadence_rpm(&self) -> f64 {
        self.speed / self.config.development * 60.0
    }

    /// The cadence; none of legs that rest.
    #[must_use]
    pub fn cadence(&self) -> Rpm {
        if self.config.power > 0.0 {
            Rpm(self.cadence_rpm() as f32)
        } else {
            Rpm(0.0)
        }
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

/// The shelter of a rider in a bunch, as long as is asked for, a value every 0.2 s: about 0.35
/// behind a wheel, never quite still. Every minute or so the rider ahead swings off, and within
/// a second it falls by a fifth or a third of the drag; for some seconds he is in the wind,
/// sometimes level with somebody, and then finds a wheel again. The same seed gives the same.
///
/// The rates are those that the races' own simulation showed on 2026-12-24: about 47 falls of
/// more than 0.2 within a second in an hour, of which 25 of more than 0.3.
#[must_use]
pub fn shelter_in_a_bunch(seconds: u32, seed: u64) -> PlayedShelter {
    const BEHIND: f64 = 0.35;
    // SplitMix64, from 0 to 1.
    let mut state = seed;
    let mut chance = move || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    };
    let mut points = vec![(0.0, BEHIND)];
    let (mut at, mut sway) = (0.0, 0.0);
    while at < f64::from(seconds) {
        // Behind the wheel, swaying.
        let until = at + 25.0 + 80.0 * chance();
        while at < until {
            at += 0.2;
            sway += -sway * 0.06 + 0.014 * (chance() - 0.5);
            points.push((at, BEHIND + sway));
        }
        let left = if chance() < 0.53 {
            -0.05 + 0.06 * chance()
        } else {
            0.09 + 0.03 * chance()
        };
        at += 0.5 + 0.4 * chance();
        points.push((at, left));
        at += 2.0 + 14.0 * chance();
        points.push((at, left));
        at += 3.0 + 4.0 * chance();
        sway = 0.0;
        points.push((at, BEHIND));
    }
    PlayedShelter::new(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever the cadence, the legs give no more than their power, and nothing while they rest.
    #[test]
    fn legs_give_no_more_than_they_have() {
        let road = SimulationParameters {
            grade: GradePercent(3.0),
            wind_resistance: 0.4,
            ..SimulationParameters::default()
        };
        for power in [0.0, 100.0, 400.0] {
            let config = RoadPlantConfig {
                power,
                strength: 200.0,
                ..RoadPlantConfig::default()
            };
            // Turned faster than the legs can.
            let mut plant = RoadPlant::new(config, Rpm(150.0));
            plant.simulate(road);
            // The brake takes a moment to follow.
            plant.advance(2.0);
            let mut before = plant.speed().0;
            for _ in 0..10 {
                plant.advance(0.1);
                assert!(
                    f64::from(plant.power().0) <= power + 1.0,
                    "{:?}",
                    plant.power()
                );
                assert!(plant.speed().0 < before, "it slows down");
                before = plant.speed().0;
            }
        }
    }

    /// Legs that rest stand still while the wheel runs on, and slows down by its road.
    #[test]
    fn the_wheel_runs_on_without_the_legs() {
        let mut plant = RoadPlant::new(RoadPlantConfig::default(), Rpm(88.0));
        plant.advance(5.0);
        let before = plant.speed().0;
        plant.config.power = 0.0;
        plant.advance(5.0);
        assert_eq!(plant.cadence(), Rpm(0.0));
        assert!(
            (0.8..1.0).contains(&(plant.speed().0 / before)),
            "{:?}",
            plant.speed()
        );
        plant.simulate(SimulationParameters {
            grade: GradePercent(8.0),
            ..SimulationParameters::default()
        });
        plant.advance(15.0);
        assert_eq!(plant.speed(), MetresPerSecond(0.0));

        let mut plant = RoadPlant::rolling(RoadPlantConfig::default(), MetresPerSecond(9.0));
        assert_eq!(plant.speed(), MetresPerSecond(9.0));
        plant.advance(0.1);
        assert!((plant.cadence().0 - 72.0).abs() < 1.0);
    }
}
