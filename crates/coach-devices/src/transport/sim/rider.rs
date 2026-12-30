//! The person on the simulated bike, and a small seeded random source.

use std::time::Duration;

use coach_core::codec::ftms::SimulationParameters;
use coach_core::gears::sim::{RoadPlant, RoadPlantConfig};
use coach_core::units::{GradePercent, MetresPerSecond, Rpm};
use tokio::time::Instant;

use super::own_gears::OwnRoad;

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

/// What a trainer was given to hold, and when.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    /// Then.
    pub at: Instant,
    /// The load; none if it was let go.
    pub load: Option<Load>,
    /// How fast its wheel turned, in m/s.
    pub wheel: f64,
}

/// A write that a trainer has had, and what the legs did at that moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// Its bytes.
    pub data: Vec<u8>,
    /// To its maker's own service, and not to the standard control.
    pub is_vendors: bool,
    /// How fast the cranks turned, in rpm, whatever any sensor made of it.
    pub cadence: f64,
    /// For how long they had been pushing: on a wheel that stands the cranks turn a little later.
    pub turning_for: Duration,
}

/// The rider's effort over time.
pub(super) struct Rider {
    updated: Instant,
    /// Since when the legs push; none at rest. That is what he does and not what comes of it: on
    /// a wheel that stands the cranks turn only once it has moved.
    pushing_since: Option<Instant>,
    /// What the trainer makes the rider push against; `None` when it is free.
    pub(super) load: Option<Load>,
    pub(super) power: f64,
    pub(super) cadence: f64,
    /// On a road, a trainer with one real gear and a flywheel. Without it the rider keeps
    /// the cadence and only the power tells the road.
    pub(super) has_one_gear: bool,
    /// That trainer and what he gives on it.
    config: RoadPlantConfig,
    /// He gives that also where the trainer holds nothing: pushed against nothing the wheel runs
    /// ahead. Else he pedals along as he does without a trainer.
    pub(super) pushes_on: bool,
    /// That trainer while it simulates a road; and any trainer while its wheel runs on without
    /// the legs, or faster than they turn.
    plant: Option<RoadPlant>,
    /// He turns the cranks at no more than this cadence, and the meters say these few watts: the
    /// freewheel runs. Once the wheel has come down to his legs they drive it with that.
    soft: Option<(f64, f64)>,
    /// What the sensors count, if not the turns of his legs.
    pub(super) counted: Option<f64>,
    /// Every load that the trainer has had.
    pub(super) loads: Vec<Held>,
    /// What a trainer that does the gears itself makes of its road, in the place of the
    /// load above; none as long as it was told nothing of the kind.
    pub(super) own: Option<OwnRoad>,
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
            pushing_since: Some(Instant::now()),
            load: None,
            power: FREE_RIDE_WATTS,
            cadence: CADENCE_RPM,
            has_one_gear: false,
            config: RoadPlantConfig::default(),
            pushes_on: false,
            plant: None,
            soft: None,
            counted: None,
            loads: Vec::new(),
            own: None,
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
        if self.is_on_one_gear() || self.soft.is_some() {
            // The plant says the power and the cadence.
        } else if self.cadence > 0.0 {
            let target = self.effort();
            let lag = self.own.map_or(LAG_SECONDS, |own| own.lag);
            self.power += (target - self.power) * (1.0 - (-seconds / lag).exp());
        } else {
            // Cranks that stand make no power, whatever the trainer asks for.
            self.power = 0.0;
        }
        let cadence = self.counted_cadence();
        self.revolutions += cadence / 60.0 * seconds;
        let whole = self.revolutions.floor();
        if whole > self.last_event.0 as f64 && cadence > 0.0 {
            let since = (self.revolutions - whole) * 60.0 / cadence;
            let at = (self.elapsed.as_secs_f64() - since) * 1024.0;
            self.last_event = (whole as u64, at.round() as u64);
        }
    }

    /// Whether the legs push, be the wheel turning or not. How somebody pedals who hardly
    /// pushes is said by `soft`.
    fn pushes(&self) -> bool {
        self.pushing_since.is_some()
    }

    /// Whether the legs drive a trainer with one gear on a road.
    fn is_on_one_gear(&self) -> bool {
        let is_road = match self.load {
            Some(Load::Road(_)) => true,
            None => self.pushes_on,
            Some(Load::Power(_) | Load::Level(_)) => false,
        };
        self.has_one_gear && self.pushes() && self.soft.is_none() && is_road
    }

    /// What a sensor makes of his legs.
    pub(super) fn counted_cadence(&self) -> f64 {
        self.counted.unwrap_or(self.cadence)
    }

    /// The trainer holds this from now on, or nothing.
    pub(super) fn meets(&mut self, load: Option<Load>, now: Instant) {
        self.load = load;
        self.loads.push(Held {
            at: now,
            load,
            wheel: self.wheel_speed(),
        });
    }

    /// The wheel by itself: with one gear on a road, and whenever the legs do not drive it.
    fn turn_the_wheel(&mut self, seconds: f64) {
        let is_driven = self.is_on_one_gear();
        if !is_driven && self.pushes() && self.soft.is_none() {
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
            let config = self.config;
            // On one gear the legs that he says he turns are what drives it.
            if is_driven {
                RoadPlant::new(config, rpm)
            } else {
                RoadPlant::rolling(config, speed)
            }
        });
        let turning = f64::from(plant.speed().0) / plant.config.development * 60.0;
        plant.config.power = match self.soft {
            Some((rpm, watts)) if turning <= rpm => watts,
            None if is_driven => self.config.power,
            _ => 0.0,
        };
        plant.simulate(match self.load {
            Some(Load::Road(road)) => road,
            Some(Load::Power(watts)) => braking(watts.as_f64() / f64::from(speed.0).max(1.0)),
            Some(Load::Level(_)) | None => SimulationParameters::default(),
        });
        plant.advance(seconds);
        if let Some((rpm, watts)) = self.soft {
            self.cadence = rpm.min(f64::from(plant.speed().0) / plant.config.development * 60.0);
            self.power = watts;
        } else if is_driven {
            self.cadence = f64::from(plant.cadence().0);
            self.power = plant.power().as_f64();
        }
    }

    /// The rider turns the cranks like this from now on.
    pub(super) fn set_cadence(&mut self, rpm: f64) {
        let was_soft = self.soft.take().is_some();
        // The wheel goes on from the speed it has, unless it is his legs that give it.
        let was_apart = self.cadence <= 0.0 || was_soft;
        let speed = MetresPerSecond(self.wheel_speed() as f32);
        self.cadence = rpm.max(0.0);
        self.pushing_since = (rpm > 0.0).then(|| self.pushing_since.unwrap_or_else(Instant::now));
        if rpm <= 0.0 {
            self.power = 0.0;
            self.plant = Some(RoadPlant::rolling(self.config, speed));
        } else if !was_apart {
            self.plant = None;
        }
    }

    /// For how long the legs have been pushing.
    pub(super) fn turning_for(&self) -> Duration {
        self.pushing_since.map_or(Duration::ZERO, |at| at.elapsed())
    }

    /// What he gives on a trainer with one gear.
    pub(super) fn set_effort(&mut self, watts: f64) {
        self.config.power = watts;
    }

    /// He turns the cranks like this and hardly pushes.
    pub(super) fn pedal_softly(&mut self, rpm: f64, watts: f64) {
        self.soft = Some((rpm, watts));
    }

    /// Another trainer and another rider, whose wheel is as fast as before.
    pub(super) fn set_plant(&mut self, config: RoadPlantConfig) {
        self.config = config;
        if let Some(plant) = &mut self.plant {
            plant.config = config;
        }
    }

    pub(super) fn plant(&self) -> RoadPlantConfig {
        self.config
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
        if let Some(own) = self.own {
            return own.power(self.cadence);
        }
        match self.load {
            None => FREE_RIDE_WATTS,
            Some(Load::Power(watts)) => watts.as_f64(),
            Some(Load::Road(road)) => against(f64::from(road.grade.0) * WATTS_PER_GRADE),
            Some(Load::Level(level)) => against(f64::from(level.as_percent()) * WATTS_PER_LEVEL),
        }
    }

    /// How many turns of the cranks have ended.
    pub(super) fn turns(&self) -> u64 {
        self.last_event.0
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

#[cfg(test)]
mod tests {
    use coach_core::units::Watts;

    use super::*;

    /// On a trainer with one gear whose wheel stands, and he rests.
    fn at_a_standstill() -> (Rider, Instant) {
        let mut rider = Rider::new();
        (rider.has_one_gear, rider.pushes_on) = (true, true);
        rider.set_cadence(0.0);
        let now = rider.updated + Duration::from_secs(120);
        rider.advance(now);
        assert_eq!((rider.wheel_speed(), rider.cadence), (0.0, 0.0));
        (rider, now)
    }

    /// Legs that have only begun to push turn nothing and make no power yet, and push all the same: on a
    /// road, and also if the trainer is told to brake with so many watts before they have moved it.
    #[test]
    fn who_begins_to_push_on_a_standing_wheel_sets_it_off() {
        let road = Load::Road(SimulationParameters::default());
        for load in [None, Some(road), Some(Load::Power(Watts(150)))] {
            let (mut rider, mut now) = at_a_standstill();
            rider.set_cadence(85.0);
            now += Duration::from_millis(10);
            rider.advance(now);
            assert_eq!((rider.power, rider.cadence), (0.0, 0.0));
            rider.meets(load, now);
            rider.advance(now + Duration::from_secs(10));
            assert!(rider.power > 100.0, "{load:?}: {} W", rider.power);
            assert!(rider.cadence > 40.0, "{load:?}: {} rpm", rider.cadence);
            assert!(rider.wheel_speed() > 4.0, "{load:?}");
        }
    }

    /// A slope that is more than he can turn stops him. He goes on pushing, and is off again when it is less.
    #[test]
    fn who_is_brought_to_a_stand_goes_on_when_he_can() {
        let slope = |percent: f32| {
            Some(Load::Road(SimulationParameters {
                grade: GradePercent(percent),
                ..SimulationParameters::default()
            }))
        };
        let (mut rider, mut now) = at_a_standstill();
        rider.set_cadence(85.0);
        for (percent, turns) in [(0.0, true), (16.0, false), (0.0, true)] {
            rider.meets(slope(percent), now);
            now += Duration::from_secs(60);
            rider.advance(now);
            assert_eq!(rider.cadence > 40.0, turns, "{percent} %");
            assert_eq!(rider.power > 100.0, turns, "{percent} %");
        }
        rider.set_cadence(0.0);
        rider.advance(now + Duration::from_secs(300));
        assert_eq!((rider.power, rider.wheel_speed()), (0.0, 0.0));
    }
}
