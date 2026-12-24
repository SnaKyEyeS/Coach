//! A simulated trainer, pedals and rider, to try the controller on. Pure and
//! seeded: the same calls give the same ride.
//!
//! - The trainer approaches its commanded power after a latency, with a
//!   first-order lag, and with a limited slope after it was free. What it really
//!   delivers differs from the command by a gain and an offset that drift as it
//!   warms up, and lies between a floor that grows with the speed of its
//!   flywheel and what its brake can do. What it reports is another matter: see
//!   [`TrainerReading`].
//! - The pedals read the delivered power times a gain plus an offset, with the
//!   noise of pedal strokes, plus what it takes to speed the flywheel up. They
//!   can drop out, together or on one side.
//! - Short coasts: the wheel slows down, the pedals read a turn that is too slow, and the
//!   legs push the wheel on again.
//! - The rider holds a preferred cadence as long as the torque asked for is
//!   within their strength; beyond it cadence falls, which in ERG mode asks for
//!   more torque still.
//!
//! [`PlantConfig::kickr_core_2`] is fitted to recordings of the real trainer.

use core::f64::consts::TAU;
use core::time::Duration;
use std::collections::VecDeque;

use crate::units::{Instant, MetresPerSecond, Rpm, Watts};

/// Integration step in milliseconds.
const STEP_MS: u64 = 50;
/// Resistance of the legs and flywheel to a change of cadence, kg·m² at the
/// crank.
const INERTIA: f64 = 20.0;
/// Time constant with which the rider goes to the preferred cadence, s.
const CADENCE_TIME_CONSTANT: f64 = 2.0;

/// How long the trainer goes on reading a cadence after the legs have stopped, and how
/// long the pedals do, which wait for the next turn. As recorded on 2026-12-24.
const TRAINER_HOLDS_MS: u64 = 1500;
const PEDALS_HOLD_MS: u64 = 4000;
/// Time over which the early shift goes away.
const SHIFT_MS: f64 = 20_000.0;

/// What there is to push against at 88 rpm when the trainer is free, in watts:
/// a KICKR CORE 2 showed 60 to 120 W at 90 to 100 rpm.
const FREE_POWER: f64 = 80.0;

/// What the trainer reports as its power in ERG mode. Free, every trainer that
/// reports at all reports what it measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrainerReading {
    /// What it measures, by its own scale.
    Measured,
    /// The power it was told to hold, exactly.
    Target,
    /// Its approach to the target within 1 W, whatever it really delivers, and
    /// zero while the cranks stand still. A KICKR CORE 2 with its default "ERG
    /// mode power smoothing" looks like this.
    Smoothed,
    /// Nothing.
    Nothing,
}

/// Properties of the simulated devices and rider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlantConfig {
    /// Time from a command to the first reaction. Default 0.3 s.
    pub latency: Duration,
    /// Time constant of the trainer's approach to a command. Default 1.5 s.
    pub lag: Duration,
    /// Fastest rise of the power towards the first target after the trainer was
    /// free, in W/s; it then starts from nothing. Default none.
    pub first_slope: Option<f64>,
    /// How often the trainer adjusts its brake. Default zero: continuously.
    pub control_interval: Duration,
    /// Strength of the brake: the most power it can absorb per squared crank
    /// speed, in W·s². An eddy-current brake is weak at low speed, more so in a
    /// small gear, which protects a slow rider; a strong one can stop them.
    /// Default 30, 270 W at 29 rpm.
    pub brake: f64,
    /// Least power the trainer can hold at 88 rpm, in watts; at other cadences in
    /// proportion, as the flywheel turns with the cranks. Default 0.
    pub power_floor: f64,
    /// Power delivered per watt of command. Default 1.
    pub trainer_gain: f64,
    /// Constant added to the power delivered, in watts. Default 0.
    pub trainer_offset: f64,
    /// Relative change of the power delivered once the trainer is warm. Default
    /// 0.
    pub drift_gain: f64,
    /// Change in watts of the power delivered once it is warm. Default 0.
    pub drift_offset: f64,
    /// Time constant of the warming up. Default 20 min.
    pub drift_time: Duration,
    /// Time constant with which the power the trainer reads can fall: what
    /// drives the flywheel after the rider stopped. Default zero.
    pub flywheel: Duration,
    /// Inertia of the flywheel as felt at the cranks, in kg·m². The trainer does
    /// not count the power that speeds it up, the pedals do. Default 0. This is what is
    /// felt in ERG mode; a KICKR CORE 2 simulating a road feels twice as heavy, see
    /// [`gears::sim`](crate::gears::sim).
    pub flywheel_inertia: f64,
    /// Metres that the trainer's wheel goes in a turn of the cranks: it reports its speed.
    /// Default none: it reports none.
    pub development: Option<f64>,
    /// What the trainer reports as its power. Default measured.
    pub trainer_reading: TrainerReading,
    /// Whether the trainer reports cadence. Default no.
    pub trainer_cadence: bool,
    /// Largest error of a trainer report, in watts. Default 3.
    pub trainer_noise: f64,
    /// Length of the average the trainer reports instead of its present power.
    /// Default zero: none.
    pub trainer_smoothing: Duration,
    /// Delay of every report. Default zero.
    pub report_delay: Duration,
    /// Time between reports. Default 1 s.
    pub report_interval: Duration,
    /// Pedal reading per watt delivered. Default 1.03.
    pub pedal_gain: f64,
    /// Constant added to the pedal reading, in watts. Default 4.
    pub pedal_offset: f64,
    /// Largest error of a pedal report as a share of the power. Default 0.08.
    pub pedal_noise: f64,
    /// Largest error of a pedal report in watts, the same at any power. Default 0.
    pub pedal_scatter: f64,
    /// Length of the average the pedals report. Default zero: their present power.
    pub pedal_average: Duration,
    /// How late they report it. Default zero.
    pub pedal_delay: Duration,
    /// How many watts more the pedals read at first than later, by whatever cause.
    /// Default 0.
    pub early_shift: f64,
    /// When that is over; it goes away within 20 s. Default 4 min.
    pub early_shift_ends: Duration,
    /// Cadence the rider aims for. Default 88 rpm.
    pub cadence: Rpm,
    /// How far the rider's cadence wanders around it, in rpm. Default 0.
    pub cadence_wander: f64,
    /// Torque the rider can hold, averaged over a revolution, in N·m. Default
    /// 45.
    pub strength: f64,
}

impl Default for PlantConfig {
    fn default() -> Self {
        Self {
            latency: Duration::from_millis(300),
            lag: Duration::from_millis(1500),
            first_slope: None,
            control_interval: Duration::ZERO,
            brake: 30.0,
            power_floor: 0.0,
            trainer_gain: 1.0,
            trainer_offset: 0.0,
            drift_gain: 0.0,
            drift_offset: 0.0,
            drift_time: Duration::from_secs(1200),
            flywheel: Duration::ZERO,
            flywheel_inertia: 0.0,
            development: None,
            trainer_reading: TrainerReading::Measured,
            trainer_cadence: false,
            trainer_noise: 3.0,
            trainer_smoothing: Duration::ZERO,
            report_delay: Duration::ZERO,
            report_interval: Duration::from_secs(1),
            pedal_gain: 1.03,
            pedal_offset: 4.0,
            pedal_noise: 0.08,
            pedal_scatter: 0.0,
            pedal_average: Duration::ZERO,
            pedal_delay: Duration::ZERO,
            early_shift: 0.0,
            early_shift_ends: Duration::from_secs(240),
            cadence: Rpm(88.0),
            cadence_wander: 0.0,
            strength: 45.0,
        }
    }
}

impl PlantConfig {
    /// A KICKR CORE 2 with power smoothing on, as recorded on 2026-12-23: it
    /// answers a command within 0.2 to 0.4 s, raises its reading by 20 to 25 W/s
    /// up to a first target of 120 W, then reports the target within 1 W, or 0
    /// while the rider coasts.
    ///
    /// From the two rides with pedals of 2026-12-24, in ERG mode and one gear: the
    /// inertia of its flywheel, by the speed of its wheel; the development; pedals that
    /// read the power of a second or two ago, scatter by the same watts at 80 and at
    /// 140 W, and read some watts more in the first minutes than afterwards.
    ///
    /// Assumed, for want of a recording: that later steps follow with the lag of
    /// 1.5 s, that the real power rises as the reading does, and that it differs
    /// from the command by a few percent that change as the trainer warms up.
    #[must_use]
    pub fn kickr_core_2() -> Self {
        Self {
            first_slope: Some(22.0),
            trainer_gain: 1.02,
            trainer_offset: 2.0,
            drift_gain: -0.04,
            drift_offset: -2.0,
            flywheel_inertia: 38.0,
            development: Some(7.4),
            trainer_reading: TrainerReading::Smoothed,
            trainer_cadence: true,
            pedal_gain: 1.0,
            pedal_offset: 0.0,
            pedal_noise: 0.0,
            pedal_scatter: 18.0,
            pedal_average: Duration::from_secs(1),
            pedal_delay: Duration::from_secs(1),
            early_shift: 7.0,
            cadence_wander: 1.5,
            ..Self::default()
        }
    }
}

/// What the devices report at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Report {
    /// When it is received.
    pub at: Instant,
    /// Power according to the trainer, if it reports any.
    pub trainer: Option<Watts>,
    /// Cadence according to the trainer, if it reports any.
    pub trainer_cadence: Option<Rpm>,
    /// Speed of its wheel, if it reports any.
    pub trainer_speed: Option<MetresPerSecond>,
    /// Power and cadence according to the pedals; `None` during a dropout.
    pub pedals: Option<(Watts, Rpm)>,
}

/// Legs at rest while the wheel goes on.
#[derive(Debug, Clone, Copy)]
struct Coast {
    since: u64,
    until: u64,
    /// The cadence before.
    cadence: Rpm,
}

/// The simulated devices and rider.
#[derive(Debug, Clone)]
pub struct Plant {
    config: PlantConfig,
    noise: Noise,
    now: u64,
    /// What the trainer was told and has not reacted to, with the time it will;
    /// `None` frees it.
    pending: VecDeque<(u64, Option<Watts>)>,
    /// What it holds; `None` when free.
    command: Option<f64>,
    /// Still on its way to the first target since it was free.
    is_first: bool,
    /// Where the trainer's regulation stands, by its own scale.
    regulated: f64,
    /// What the brake is set to.
    applied: f64,
    power: f64,
    /// What the trainer measures at its flywheel.
    measured: f64,
    /// The most the rider delivers.
    power_limit: f64,
    /// Crank speed in rad/s.
    crank_speed: f64,
    /// Its change, in rad/s².
    acceleration: f64,
    /// Recent power, one value per step, for the trainer's smoothing.
    history: VecDeque<f64>,
    /// What the pedals measured of late, one value per step: power and cadence.
    pedalled: VecDeque<(f64, Rpm)>,
    coast: Option<Coast>,
    pedals_connected: bool,
    one_sided: bool,
    in_flight: VecDeque<Report>,
}

impl Plant {
    /// A rider at the preferred cadence on a trainer without resistance.
    #[must_use]
    pub fn new(config: PlantConfig, seed: u64) -> Self {
        Self {
            config,
            noise: Noise(seed),
            now: 0,
            pending: VecDeque::new(),
            command: None,
            is_first: true,
            regulated: 0.0,
            applied: 0.0,
            power: 0.0,
            measured: 0.0,
            power_limit: f64::INFINITY,
            crank_speed: f64::from(config.cadence.0) * TAU / 60.0,
            acceleration: 0.0,
            history: VecDeque::new(),
            pedalled: VecDeque::new(),
            coast: None,
            pedals_connected: true,
            one_sided: false,
            in_flight: VecDeque::new(),
        }
    }

    /// Gives the trainer a target power.
    pub fn command(&mut self, watts: Watts) {
        self.tell(Some(watts));
    }

    /// Frees the trainer. What is left to push against grows with the speed:
    /// about 80 W at 88 rpm.
    pub fn release(&mut self) {
        self.tell(None);
    }

    fn tell(&mut self, command: Option<Watts>) {
        let at = self.now + self.config.latency.as_millis() as u64;
        self.pending.push_back((at, command));
    }

    /// Connects or disconnects the pedals.
    pub fn connect_pedals(&mut self, connected: bool) {
        self.pedals_connected = connected;
    }

    /// Loses or finds again one of the two pedals, which halves the reading.
    pub fn lose_one_pedal(&mut self, lost: bool) {
        self.one_sided = lost;
    }

    /// Changes the proportion between pedals and trainer, as zeroing the pedals
    /// during the ride can do.
    pub fn set_pedal_gain(&mut self, gain: f64) {
        self.config.pedal_gain = gain;
    }

    /// Changes the inertia of the flywheel at the cranks, in kg·m², as a shift of
    /// gear does.
    pub fn set_flywheel_inertia(&mut self, inertia: f64) {
        self.config.flywheel_inertia = inertia;
    }

    /// Shifts to a gear in which the wheel goes so many metres in a turn of the cranks.
    /// The flywheel stays the same, so its inertia at the cranks changes.
    pub fn shift_to(&mut self, development: f64) {
        if let Some(before) = self.config.development.replace(development) {
            self.config.flywheel_inertia *= (development / before).powi(2);
        }
    }

    /// Stops the legs for a moment; then they push the wheel on again.
    pub fn coast(&mut self, time: Duration) {
        self.coast = Some(Coast {
            since: self.now,
            until: self.now + time.as_millis() as u64,
            cadence: self.cadence(),
        });
    }

    /// Changes the constant of the pedal reading, in watts, as pedals or a trainer
    /// at another temperature do.
    pub fn set_pedal_offset(&mut self, watts: f64) {
        self.config.pedal_offset = watts;
    }

    /// Caps the power whatever the trainer asks for: a gear in which the brake
    /// cannot do more, or legs that cannot.
    pub fn limit_power(&mut self, watts: Option<Watts>) {
        self.power_limit = watts.map_or(f64::INFINITY, Watts::as_f64);
    }

    /// Changes the least power the trainer can hold at 88 rpm.
    pub fn set_power_floor(&mut self, watts: f64) {
        self.config.power_floor = watts;
    }

    /// Changes the cadence the rider aims for; zero to stop pedalling.
    pub fn set_cadence(&mut self, cadence: Rpm) {
        self.config.cadence = cadence;
    }

    /// Changes the torque the rider can hold, in N·m.
    pub fn set_strength(&mut self, strength: f64) {
        self.config.strength = strength;
    }

    /// The power really produced now, as an ideal trainer would measure it.
    #[must_use]
    pub fn power(&self) -> f64 {
        self.power
    }

    /// The real cadence now.
    #[must_use]
    pub fn cadence(&self) -> Rpm {
        Rpm((self.crank_speed * 60.0 / TAU) as f32)
    }

    /// Runs until `to` and returns the reports received on the way.
    pub fn advance(&mut self, to: Instant) -> Vec<Report> {
        let interval = (self.config.report_interval.as_millis() as u64).max(STEP_MS);
        while self.now + STEP_MS <= to.0 {
            self.now += STEP_MS;
            self.step(STEP_MS as f64 / 1000.0);
            if self.now % interval < STEP_MS {
                let report = self.report();
                self.in_flight.push_back(report);
            }
        }
        let arrived = self.in_flight.partition_point(|report| report.at <= to);
        self.in_flight.drain(..arrived).collect()
    }

    fn step(&mut self, dt: f64) {
        while let Some(&(at, command)) = self.pending.front()
            && at <= self.now
        {
            self.pending.pop_front();
            if self.command.is_none() && command.is_some() {
                self.is_first = true;
                if self.config.first_slope.is_some() {
                    self.regulated = 0.0;
                }
            }
            self.command = command.map(|watts| watts.as_f64().max(0.0));
        }
        let config = self.config;
        self.regulate(dt);

        let interval = (config.control_interval.as_millis() as u64).max(STEP_MS);
        if self.now % interval < STEP_MS {
            let warm =
                1.0 - (-(self.now as f64) / config.drift_time.as_millis().max(1) as f64).exp();
            let gain = config.trainer_gain + config.drift_gain * warm;
            let offset = config.trainer_offset + config.drift_offset * warm;
            let floor = config.power_floor * self.crank_speed / rad_per_s(88.0);
            self.applied = if self.regulated > 0.0 {
                (self.regulated * gain + offset).max(floor)
            } else {
                floor
            };
        }
        self.power = self
            .applied
            .min(self.power_limit)
            .min(config.brake * self.crank_speed.powi(2));
        let flywheel = config.flywheel.as_secs_f64();
        let falling = if flywheel > 0.0 {
            self.measured * (-dt / flywheel).exp()
        } else {
            0.0
        };
        self.measured = self.power.max(falling);

        let torque = if self.crank_speed > 0.0 {
            self.power / self.crank_speed
        } else {
            0.0
        };
        let aim = f64::from(config.cadence.0);
        // Two slow waves of unrelated periods, never quite repeating.
        let seconds = self.now as f64 / 1000.0;
        let wander = ((seconds / 23.0 * TAU).sin() + (seconds / 37.0 * TAU).sin()) / 2.0;
        let wanted = rad_per_s(if aim > 0.0 {
            aim + config.cadence_wander * wander
        } else {
            0.0
        });
        let to_wanted = (wanted - self.crank_speed) / CADENCE_TIME_CONSTANT;
        let to_limit = (config.strength - torque) / INERTIA;
        let before = self.crank_speed;
        let change = if self.is_coasting() {
            // The brake takes its power from the flywheel.
            -torque / config.flywheel_inertia.max(1.0)
        } else {
            to_wanted.min(to_limit)
        };
        self.crank_speed = (before + change * dt).max(0.0);
        self.acceleration = (self.crank_speed - before) / dt;

        self.pedalled.push_back(self.pedal());
        let kept = config.pedal_average + config.pedal_delay;
        let kept = (kept.as_millis() as u64 / STEP_MS).max(1);
        while self.pedalled.len() as u64 > kept {
            self.pedalled.pop_front();
        }

        self.history.push_back(self.measured);
        let kept = (config.trainer_smoothing.as_millis() as u64 / STEP_MS).max(1);
        while self.history.len() as u64 > kept {
            self.history.pop_front();
        }
    }

    fn is_coasting(&self) -> bool {
        self.coast.is_some_and(|coast| self.now < coast.until)
    }

    /// What the pedals measure now, without their scatter.
    fn pedal(&self) -> (f64, Rpm) {
        let config = self.config;
        if self.power <= 0.0 || self.is_coasting() {
            return (0.0, self.pedal_cadence());
        }
        let left = config.early_shift_ends.as_millis() as f64 - self.now as f64;
        let shift = config.early_shift * (left / SHIFT_MS).clamp(0.0, 1.0);
        let speeding_up = config.flywheel_inertia * self.acceleration * self.crank_speed;
        let watts = (self.power + speeding_up) * config.pedal_gain + config.pedal_offset;
        (watts + shift, self.pedal_cadence())
    }

    /// The pedals time whole turns: they repeat the last one until the next is made, and
    /// that one has the coast in it.
    fn pedal_cadence(&self) -> Rpm {
        let Some(coast) = self.coast else {
            return self.cadence();
        };
        let turn_ms = (60_000.0 / f64::from(coast.cadence.0.max(1.0))) as u64;
        if self.now < coast.until + turn_ms {
            let is_forgotten = self.now >= coast.since + PEDALS_HOLD_MS;
            return if is_forgotten {
                Rpm(0.0)
            } else {
                coast.cadence
            };
        }
        let slow = coast.until - coast.since + turn_ms;
        if self.now < coast.until + 2 * turn_ms.max(500) {
            Rpm(60_000.0 / slow as f32)
        } else {
            self.cadence()
        }
    }

    fn trainer_reads_cadence(&self) -> Rpm {
        let stands = self
            .coast
            .is_some_and(|coast| self.is_coasting() && self.now >= coast.since + TRAINER_HOLDS_MS);
        if stands { Rpm(0.0) } else { self.cadence() }
    }

    /// Moves the regulation towards the command.
    fn regulate(&mut self, dt: f64) {
        let Some(command) = self.command else {
            self.regulated = FREE_POWER * (self.crank_speed / rad_per_s(88.0)).powi(2);
            return;
        };
        if self.is_first
            && let Some(slope) = self.config.first_slope
        {
            let reached = self.regulated + slope * dt;
            self.is_first = reached < command;
            self.regulated = reached.min(command);
            return;
        }
        self.is_first = false;
        let lag = self.config.lag.as_secs_f64().max(1e-3);
        self.regulated += (command - self.regulated) * (1.0 - (-dt / lag).exp());
    }

    fn report(&mut self) -> Report {
        let config = self.config;
        let shown = self.history.iter().sum::<f64>() / self.history.len().max(1) as f64;
        let noise = self.noise.next_signed();
        let measured = shown + config.trainer_noise * noise;
        let trainer = match (config.trainer_reading, self.command) {
            (TrainerReading::Nothing, _) => None,
            (TrainerReading::Measured, _) | (_, None) => Some(measured),
            (TrainerReading::Target, Some(command)) => Some(command),
            // Its reading comes back with the cranks.
            (TrainerReading::Smoothed, Some(_)) if self.cadence().0 < 20.0 => Some(0.0),
            (TrainerReading::Smoothed, Some(_)) => Some(self.regulated + 1.4 * noise),
        };
        let average = (config.pedal_average.as_millis() as u64 / STEP_MS).max(1) as usize;
        let read = self.pedalled.iter().take(average);
        let count = read.len().max(1) as f64;
        let watts = read.map(|(watts, _)| watts).sum::<f64>() / count;
        let cadence = self
            .pedalled
            .front()
            .map_or(Rpm(0.0), |&(_, cadence)| cadence);
        let pedals = if watts > 0.0 {
            let share = 1.0 + config.pedal_noise * self.noise.next_signed();
            let scatter = if config.pedal_scatter > 0.0 {
                config.pedal_scatter * self.noise.next_signed()
            } else {
                0.0
            };
            watts * share + scatter
        } else {
            0.0
        };
        let pedals = if self.one_sided { pedals / 2.0 } else { pedals };
        Report {
            at: Instant(self.now + config.report_delay.as_millis() as u64),
            trainer: trainer.map(|watts| Watts::rounded(watts.max(0.0))),
            trainer_cadence: config.trainer_cadence.then(|| self.trainer_reads_cadence()),
            trainer_speed: config
                .development
                .map(|metres| MetresPerSecond((self.crank_speed / TAU * metres) as f32)),
            pedals: self
                .pedals_connected
                .then(|| (Watts::rounded(pedals.max(0.0)), cadence)),
        }
    }
}

fn rad_per_s(rpm: f64) -> f64 {
    rpm * TAU / 60.0
}

/// `SplitMix64`: reproducible, and enough for sensor noise.
#[derive(Debug, Clone)]
struct Noise(u64);

impl Noise {
    /// Between -1 and 1, most often near 0.
    fn next_signed(&mut self) -> f64 {
        self.next_unit() - self.next_unit()
    }

    fn next_unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1_u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> PlantConfig {
        PlantConfig {
            latency: Duration::ZERO,
            trainer_noise: 0.0,
            pedal_noise: 0.0,
            ..PlantConfig::default()
        }
    }

    #[test]
    fn the_trainer_approaches_with_its_time_constant() {
        let mut plant = Plant::new(quiet(), 1);
        plant.command(Watts(200));
        plant.advance(Instant(1500));
        // 1 - 1/e of the way after one time constant.
        assert!((plant.power() - 126.4).abs() < 0.1, "{}", plant.power());
        plant.advance(Instant(10_000));
        assert!((plant.power() - 200.0).abs() < 0.5);
    }

    #[test]
    fn the_pedals_read_gain_and_offset() {
        let mut plant = Plant::new(quiet(), 1);
        plant.command(Watts(200));
        let reports = plant.advance(Instant(20_000));
        assert_eq!(reports.len(), 20);
        let last = reports[19];
        assert_eq!(last.trainer, Some(Watts(200)));
        assert_eq!(last.pedals.map(|(watts, _)| watts), Some(Watts(210)));
    }

    #[test]
    fn reports_arrive_after_the_delay() {
        let config = PlantConfig {
            report_delay: Duration::from_secs(2),
            ..quiet()
        };
        let mut plant = Plant::new(config, 1);
        assert_eq!(plant.advance(Instant(2900)), []);
        assert_eq!(plant.advance(Instant(3000)).len(), 1);
    }

    #[test]
    fn a_tired_rider_is_caught_in_the_spiral_of_a_fixed_target() {
        for brake in [13.7, 20.0, 35.0, 60.0] {
            let config = PlantConfig { brake, ..quiet() };
            assert_spiral(Plant::new(config, 1));
        }
    }

    fn assert_spiral(mut plant: Plant) {
        plant.command(Watts(260));
        plant.advance(Instant(20_000));
        assert!((plant.cadence().0 - 88.0).abs() < 1.0);
        plant.set_strength(10.0);
        plant.advance(Instant(25_000));
        plant.set_strength(45.0);
        plant.advance(Instant(90_000));
        // Strength is back, cadence is not.
        assert!(plant.cadence().0 < 40.0, "{:?}", plant.cadence());
    }

    #[test]
    fn the_kickr_reads_as_recorded() {
        // From standstill, 120 W: seconds since the reading began to rise, and
        // the reading (`erg-release-2.jsonl`, 9.5 s on).
        const RECORDED: [(u64, i16); 9] = [
            (1, 13),
            (2, 37),
            (3, 58),
            (4, 89),
            (5, 108),
            (6, 121),
            (8, 120),
            (15, 121),
            (40, 119),
        ];
        let mut plant = Plant::new(PlantConfig::kickr_core_2(), 1);
        plant.command(Watts(120));
        let reports = plant.advance(Instant(50_000));
        for (second, watts) in RECORDED {
            let simulated = reports[second as usize - 1].trainer;
            let tolerance = if second < 6 { 12 } else { 3 };
            assert!(
                simulated.is_some_and(|w| w.0.abs_diff(watts) <= tolerance),
                "{simulated:?} at {second} s, recorded {watts}"
            );
        }
        // Coasting: 0, and back within two readings.
        plant.set_cadence(Rpm(0.0));
        assert_eq!(plant.advance(Instant(60_000))[9].trainer, Some(Watts(0)));
        // The rider pushed through, against the full load.
        plant.set_strength(80.0);
        plant.set_cadence(Rpm(88.0));
        let back = plant.advance(Instant(63_000))[2].trainer;
        assert!(back.is_some_and(|w| w.0.abs_diff(120) <= 3), "{back:?}");
        // Free: neither flat nor at the old target.
        plant.release();
        let free = plant.advance(Instant(80_000));
        let watts = free[10..].iter().filter_map(|r| r.trainer);
        assert!(watts.clone().all(|w| (60..110).contains(&w.0)));
        assert!(watts.clone().min() < watts.max());
    }

    #[test]
    fn a_smoothed_reading_hides_what_is_delivered() {
        let config = PlantConfig {
            drift_time: Duration::from_secs(600),
            cadence_wander: 0.0,
            pedal_scatter: 0.0,
            early_shift: 0.0,
            ..PlantConfig::kickr_core_2()
        };
        let mut plant = Plant::new(config, 1);
        plant.command(Watts(200));
        let cold = plant.advance(Instant(20_000))[19];
        let warm = plant.advance(Instant(3_600_000));
        let warm = warm[warm.len() - 1];
        for report in [cold, warm] {
            assert!(report.trainer.is_some_and(|w| w.0.abs_diff(200) <= 2));
        }
        // 200 × 1.02 + 2, and 200 × 0.98.
        let pedals = [cold, warm].map(|report| report.pedals.map(|(watts, _)| watts.0));
        assert_eq!(pedals, [Some(206), Some(196)]);
    }

    /// Mean and standard deviation of what the pedals read from one second to another.
    fn pedals_read(reports: &[Report], from: u64, to: u64) -> (f64, f64) {
        let read: Vec<_> = reports
            .iter()
            .filter(|report| (from * 1000..to * 1000).contains(&report.at.0))
            .filter_map(|report| report.pedals.map(|(watts, _)| f64::from(watts.0)))
            .collect();
        let count = read.len() as f64;
        let mean = read.iter().sum::<f64>() / count;
        let varies = read.iter().map(|watts| (watts - mean).powi(2)).sum::<f64>();
        (mean, (varies / count).sqrt())
    }

    #[test]
    fn the_pedals_read_more_at_first_and_scatter_alike_at_any_power() {
        let config = PlantConfig {
            cadence_wander: 0.0,
            ..PlantConfig::kickr_core_2()
        };
        let read = |watts: i16| {
            let mut plant = Plant::new(config, 1);
            plant.command(Watts(watts));
            let reports = plant.advance(Instant(600_000));
            let (early, _) = pedals_read(&reports, 60, 210);
            let (late, scatter) = pedals_read(&reports, 260, 600);
            (early - late, scatter)
        };
        let (shift, at_100) = read(100);
        let (_, at_250) = read(250);
        assert!((shift - 7.0).abs() < 2.5, "{shift}");
        assert!(
            (at_100 - 7.4).abs() < 0.5 && (at_100 / at_250 - 1.0).abs() < 0.15,
            "{at_100} {at_250}"
        );
    }

    #[test]
    fn the_pedals_read_what_was_a_moment_ago() {
        let config = PlantConfig {
            pedal_average: Duration::from_secs(1),
            pedal_delay: Duration::from_secs(1),
            ..PlantConfig::default()
        };
        let until_told = |config: PlantConfig| {
            let config = PlantConfig {
                pedal_noise: 0.0,
                ..config
            };
            let mut plant = Plant::new(config, 1);
            plant.command(Watts(100));
            plant.advance(Instant(30_000));
            plant.command(Watts(200));
            let after = plant.advance(Instant(45_000));
            let is_there = |r: &Report| r.pedals.is_some_and(|(watts, _)| watts.0 >= 150);
            after.iter().position(is_there)
        };
        let (late, prompt) = (until_told(config), until_told(PlantConfig::default()));
        assert!(
            late.zip(prompt).is_some_and(|(l, p)| l > p),
            "{late:?} {prompt:?}"
        );
    }

    #[test]
    fn a_short_coast_reads_as_one_slow_turn() {
        // As recorded: the trainer keeps its cadence, the pedals read one turn at 39 rpm,
        // and the legs push the wheel on.
        let config = PlantConfig {
            pedal_scatter: 0.0,
            early_shift: 0.0,
            cadence_wander: 0.0,
            ..PlantConfig::kickr_core_2()
        };
        let mut plant = Plant::new(config, 1);
        plant.command(Watts(100));
        plant.advance(Instant(30_000));
        plant.coast(Duration::from_millis(900));
        let after = plant.advance(Instant(38_000));
        let pedals = || after.iter().filter_map(|report| report.pedals);
        let slow = pedals().filter(|(_, cadence)| cadence.0 < 50.0);
        assert_eq!(slow.count(), 1, "{after:?}");
        assert!(pedals().any(|(watts, _)| watts.0 < 60));
        assert!(pedals().any(|(watts, _)| watts.0 > 115), "{after:?}");
        assert!(
            after
                .iter()
                .all(|report| report.trainer_cadence.is_some_and(|rpm| rpm.0 > 80.0))
        );
        // A real stop: the trainer knows first.
        plant.coast(Duration::from_secs(20));
        let stop = plant.advance(Instant(44_000));
        let first = |stands: &dyn Fn(&Report) -> bool| stop.iter().position(stands);
        let trainer = first(&|r| r.trainer_cadence == Some(Rpm(0.0)));
        let pedals = first(&|r| r.pedals.is_some_and(|(_, rpm)| rpm.0 <= 0.0));
        assert!(
            trainer.zip(pedals).is_some_and(|(t, p)| p >= t + 2),
            "{trainer:?} {pedals:?}"
        );
    }

    #[test]
    fn the_wheel_tells_the_flywheel_in_every_gear() {
        let mut plant = Plant::new(PlantConfig::kickr_core_2(), 1);
        let inertia_at_the_wheel = |plant: &Plant| {
            let per_radian = plant.config.development.unwrap_or(1.0) / TAU;
            plant.config.flywheel_inertia / per_radian.powi(2)
        };
        let before = inertia_at_the_wheel(&plant);
        assert!((before - 27.4).abs() < 0.1, "{before}");
        plant.command(Watts(100));
        let slow = plant.advance(Instant(20_000))[19].trainer_speed;
        plant.shift_to(9.0);
        let fast = plant.advance(Instant(21_000))[0].trainer_speed;
        assert!(
            slow.zip(fast)
                .is_some_and(|(slow, fast)| fast.0 > slow.0 * 1.15)
        );
        assert!((inertia_at_the_wheel(&plant) - before).abs() < 1e-9);
    }

    #[test]
    fn the_floor_grows_with_the_flywheel() {
        let config = PlantConfig {
            power_floor: 120.0,
            ..quiet()
        };
        let mut plant = Plant::new(config, 1);
        plant.command(Watts(50));
        plant.advance(Instant(20_000));
        assert!((plant.power() - 120.0).abs() < 1.0);
        plant.set_cadence(Rpm(66.0));
        plant.advance(Instant(60_000));
        assert!((plant.power() - 90.0).abs() < 1.0, "{}", plant.power());
    }

    #[test]
    fn a_target_reading_shows_the_command_whatever_the_rider_does() {
        let config = PlantConfig {
            trainer_reading: TrainerReading::Target,
            ..quiet()
        };
        let mut plant = Plant::new(config, 1);
        plant.command(Watts(260));
        plant.limit_power(Some(Watts(235)));
        let reports = plant.advance(Instant(20_000));
        assert_eq!(reports[19].trainer, Some(Watts(260)));
        assert!((plant.power() - 235.0).abs() < 1e-9);
    }

    #[test]
    fn the_floor_and_the_flywheel_hold_the_reading_up() {
        let config = PlantConfig {
            power_floor: 125.0,
            flywheel: Duration::from_secs(4),
            ..quiet()
        };
        let mut plant = Plant::new(config, 1);
        plant.command(Watts(95));
        assert_eq!(plant.advance(Instant(20_000))[19].trainer, Some(Watts(125)));
        plant.set_cadence(Rpm(0.0));
        let last = plant.advance(Instant(26_000))[5];
        assert!(
            last.trainer
                .is_some_and(|watts| watts.as_f64() > plant.power() + 10.0)
        );
    }

    #[test]
    fn a_lost_pedal_halves_the_reading() {
        let mut plant = Plant::new(quiet(), 1);
        plant.command(Watts(200));
        plant.lose_one_pedal(true);
        let last = plant.advance(Instant(20_000))[19];
        assert_eq!(last.pedals.map(|(watts, _)| watts), Some(Watts(105)));
    }

    #[test]
    fn the_same_seed_gives_the_same_ride() {
        let ride = |seed| {
            let mut plant = Plant::new(PlantConfig::default(), seed);
            plant.command(Watts(150));
            plant.advance(Instant(10_000))
        };
        assert_eq!(ride(7), ride(7));
        assert_ne!(ride(7), ride(8));
    }
}
