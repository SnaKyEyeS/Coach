//! The controller against the simulated plant, second by second.
//!
//! The matching must be the same whatever the trainer reports, so scenarios run
//! over [`READINGS`] unless they are about something else.

use proptest::prelude::*;

use super::*;
use crate::control::calibration::Reading;
use crate::control::sim::{Plant, PlantConfig, Report, TrainerReading};

type TestResult = Result<(), ConfigError>;

/// What trainers report as their power: a measurement, a long average of it,
/// the target, the target as a KICKR smooths it, nothing.
const READINGS: [(&str, TrainerReading, u64); 5] = [
    ("raw", TrainerReading::Measured, 0),
    ("30 s average", TrainerReading::Measured, 30),
    ("target", TrainerReading::Target, 0),
    ("smoothed", TrainerReading::Smoothed, 0),
    ("nothing", TrainerReading::Nothing, 0),
];

/// The same devices, once for each kind of reading.
fn whatever_it_reports(config: PlantConfig) -> impl Iterator<Item = (&'static str, PlantConfig)> {
    READINGS
        .into_iter()
        .map(move |(label, trainer_reading, smoothing)| {
            let config = PlantConfig {
                trainer_reading,
                trainer_smoothing: Duration::from_secs(smoothing),
                ..config
            };
            (label, config)
        })
}

/// The same devices with several courses of noise, then with each kind of
/// reading.
fn variations(config: PlantConfig) -> impl Iterator<Item = (String, PlantConfig, u64)> {
    let noises = (1..=8).map(move |seed| (format!("noise {seed}"), config, seed));
    noises.chain(whatever_it_reports(config).map(|(label, config)| (label.to_owned(), config, 42)))
}

/// How far a 30 s average may be from the target: 1 % or 2 W.
fn tolerance(target: f64) -> f64 {
    (target / 100.0).max(2.0)
}

/// Largest error of a 30 s average of what the pedals would read without noise.
/// With it, the average itself is uncertain by 1 to 2 W, whatever is commanded.
fn worst_30s(seconds: &[Second], target: f64) -> f64 {
    seconds
        .windows(30)
        .map(|window| (mean(window.iter().map(|s| s.pedals)) - target).abs())
        .fold(0.0, f64::max)
}

/// Steps after the warm-up.
const LEVELS: [i16; 7] = [270, 95, 270, 95, 170, 95, 170];

/// What happened in one second.
struct Second {
    /// Real power times the pedals' gain and offset: their reading without
    /// noise, delay or fault.
    pedals: f64,
    /// Torque at the crank, in N·m.
    torque: f64,
    /// What the pedals reported, noise included.
    reported: Option<f64>,
    decision: Decision,
}

impl Second {
    fn state(&self) -> MatchState {
        self.decision.diagnostics.state
    }

    fn correction(&self) -> f64 {
        self.decision.diagnostics.correction
    }

    fn commanded(&self) -> f64 {
        self.decision
            .diagnostics
            .commanded
            .map_or(0.0, Watts::as_f64)
    }
}

struct Ride {
    config: PlantConfig,
    plant: Plant,
    controller: PowerMatch,
    demand: Option<Demand>,
    now: u64,
    log: Vec<Second>,
}

/// Seconds after which the load has grown to the target.
const STARTED: usize = 6;

/// A configuration that gives the full target at once.
fn at_once() -> PowerMatchConfig {
    PowerMatchConfig {
        start_power: 1e6,
        ..PowerMatchConfig::default()
    }
}

fn demand(target: i16, segment: u32) -> Demand {
    Demand {
        target: Watts(target),
        segment,
        cadence: None,
        max_power: Watts(400),
    }
}

impl Ride {
    fn new(config: PlantConfig, matching: Matching) -> Result<Self, ConfigError> {
        Self::with_noise(config, matching, 42)
    }

    fn with_noise(
        config: PlantConfig,
        matching: Matching,
        noise: u64,
    ) -> Result<Self, ConfigError> {
        Ok(Self {
            config,
            plant: Plant::new(config, noise),
            controller: PowerMatch::new(PowerMatchConfig::default(), matching)?,
            demand: None,
            now: 0,
            log: Vec::new(),
        })
    }

    /// Rides the plan's warm-up at FTP 190 W first, a ramp from 86 to 133 W in
    /// 10 min: what the controller has learned when the first interval comes.
    fn warmed_up(config: PlantConfig) -> Result<Self, ConfigError> {
        Self::warmed_up_with_noise(config, 42)
    }

    fn warmed_up_with_noise(config: PlantConfig, noise: u64) -> Result<Self, ConfigError> {
        let mut ride = Self::with_noise(config, Matching::On, noise)?;
        ride.step_to(86);
        for second in 0..600 {
            if let Some(demand) = &mut ride.demand {
                demand.target = Watts(86 + (second * 47 / 600) as i16);
            }
            ride.ride(1);
        }
        Ok(ride)
    }

    /// Starts a workout step at `target`.
    fn step_to(&mut self, target: i16) -> &mut Self {
        self.demand = Some(demand(target, self.log.len() as u32));
        self
    }

    fn pause(&mut self) -> &mut Self {
        self.demand = None;
        self
    }

    /// Rides for some seconds and returns them.
    fn ride(&mut self, seconds: u64) -> &[Second] {
        let first = self.log.len();
        for _ in 0..seconds {
            self.now += 1000;
            let now = Instant(self.now);
            let mut reported = None;
            for report in self.plant.advance(now) {
                reported = report.pedals.map(|(watts, _)| watts.as_f64());
                feed(&mut self.controller, report);
            }
            let decision = obeyed(&mut self.controller, self.demand, now);
            match decision.command {
                Command::SetPower(watts) => self.plant.command(watts),
                Command::Release => self.plant.release(),
                Command::Hold => {}
            }
            let power = self.plant.power();
            let crank_speed = f64::from(self.plant.cadence().0) * core::f64::consts::TAU / 60.0;
            self.log.push(Second {
                pedals: power * self.config.pedal_gain + self.config.pedal_offset,
                torque: if crank_speed > 0.0 {
                    power / crank_speed
                } else {
                    0.0
                },
                reported,
                decision,
            });
        }
        &self.log[first..]
    }

    fn last(&self) -> &Second {
        &self.log[self.log.len() - 1]
    }
}

/// Updates the controller for a trainer that takes every command.
fn obeyed(controller: &mut PowerMatch, demand: Option<Demand>, now: Instant) -> Decision {
    let decision = controller.update(demand, now);
    if let Command::SetPower(watts) = decision.command {
        controller.command_taken(watts);
    }
    decision
}

fn feed(controller: &mut PowerMatch, report: Report) {
    if let Some(watts) = report.trainer {
        controller.trainer_power(watts, report.at);
    }
    if let Some(cadence) = report.trainer_cadence {
        controller.trainer_cadence(cadence, report.at);
    }
    if let Some((watts, cadence)) = report.pedals {
        controller.reference_power(watts, report.at);
        controller.reference_cadence(cadence, report.at);
    }
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, count) = values.fold((0.0, 0), |(sum, count), v| (sum + v, count + 1));
    sum / f64::from(count.max(1))
}

/// Average of what the pedals reported, minus the target.
fn error(seconds: &[Second], target: f64) -> f64 {
    mean(seconds.iter().filter_map(|s| s.reported)) - target
}

/// Seconds after which the pedals' noiseless reading stays within `tolerance`
/// of the target.
fn settling_time(seconds: &[Second], target: f64, tolerance: f64) -> usize {
    seconds
        .iter()
        .rposition(|s| (s.pedals - target).abs() > tolerance)
        .map_or(0, |last| last + 1)
}

fn plant(pedal_gain: f64, pedal_offset: f64) -> PlantConfig {
    PlantConfig {
        pedal_gain,
        pedal_offset,
        ..PlantConfig::default()
    }
}

/// Meters that disagree in proportion, by a constant, or both.
const METERS: [(f64, f64); 11] = [
    (1.0, 0.0),
    (1.03, 4.0),
    (0.97, -4.0),
    (1.05, 0.0),
    (0.95, 5.0),
    (0.92, 0.0),
    (0.92, -4.0),
    (1.0, -8.0),
    (1.08, 0.0),
    (1.08, 6.0),
    (1.08, -5.0),
];

/// Strengths of brake, from one that protects a slow rider to one that can
/// stop them.
const BRAKES: [f64; 5] = [13.7, 20.0, 30.0, 35.0, 60.0];

#[test]
fn an_unusable_constant_is_refused() {
    let config = PowerMatchConfig {
        max_correction: -1.0,
        ..PowerMatchConfig::default()
    };
    assert!(PowerMatch::new(config, Matching::On).is_err());
}

// Matching

#[test]
fn the_pedals_converge_to_the_target_from_the_first_step() -> TestResult {
    for (gain, offset) in METERS {
        let (mut settled, mut off) = (Vec::new(), Vec::new());
        let seeds = (100..200).map(|seed| (format!("noise {seed}"), plant(gain, offset), seed));
        for (_, config, noise) in variations(plant(gain, offset)).chain(seeds) {
            let mut ride = Ride::with_noise(config, Matching::On, noise)?;
            let seconds = ride.step_to(170).ride(300);
            settled.push(settling_time(seconds, 170.0, 4.0) as f64);
            off.push(worst_30s(&seconds[90..], 170.0));
        }
        // (Of 600 others 1 % at most.)
        let share = share_within(&off, tolerance(170.0));
        assert!(share >= 0.93, "{gain} {offset}: {share:.2}, {off:.1?}");
        // Meters further apart than healthy ones mostly are must first show that they
        // follow. (Of 500 others: half of them within 51 s, instead of 34 without the
        // hold at the start, and nine in ten within 56 s. The nearer ones: 0.6 % at most
        // later than 45 s.)
        let is_far = (170.0 * gain + offset - 170.0).abs() > 15.0;
        let (most, soon) = if is_far { (0.8, 65.0) } else { (0.94, 45.0) };
        let share = share_within(&settled, soon);
        assert!(share >= most, "{gain} {offset}: {share:.2} within {soon} s");
        let share = share_within(&settled, 150.0);
        assert!(share >= 0.97, "{gain} {offset}: {settled:?}");
    }
    Ok(())
}

/// Share of the values that are `limit` at most.
fn share_within(values: &[f64], limit: f64) -> f64 {
    values.iter().filter(|value| **value <= limit).count() as f64 / values.len() as f64
}

#[test]
fn every_interval_after_the_warm_up_is_right_from_the_start() -> TestResult {
    let (mut rides, mut late) = (0, [0; 2]);
    let (mut firsts, mut off) = (Vec::new(), Vec::new());
    for (gain, offset) in METERS {
        for (reading, config, noise) in variations(plant(gain, offset)) {
            // Another noise for each, or many would fail together.
            let mut ride = Ride::warmed_up_with_noise(config, noise + 100 * rides)?;
            rides += 1;
            for (index, target) in LEVELS.into_iter().enumerate() {
                let from = ride.last().pedals;
                let seconds = ride.step_to(target).ride(90);
                let target = f64::from(target);
                let label = format!("{gain} {offset}, {reading}, {from:.0} to {target}");
                // The first command is already right: from then on only the
                // trainer's own lag remains. 270 W is far above anything the
                // warm-up has shown.
                let within = if index == 0 { 30 } else { 10 };
                let first = seconds[0].commanded() * gain + offset - target;
                if index > 0 {
                    firsts.push(first.abs());
                }
                assert!(
                    first.abs() < 12.0,
                    "{label}: first command {first:.1} W off"
                );
                let settled = settling_time(seconds, target, 4.0);
                late[usize::from(index > 0)] += u64::from(settled > within);
                let up = seconds.iter().map(|s| s.pedals).fold(f64::MIN, f64::max);
                assert!(up < target.max(from) * 1.03 + 2.0, "{label}: up to {up:.0}");
                if index > 0 {
                    off.push(worst_30s(&seconds[10..], target) - tolerance(target));
                }
            }
        }
    }
    // (Of 12870 others 3.7 W off at most.)
    assert!(share_within(&firsts, 4.0) >= 0.99, "{firsts:.1?}");
    // (Of 1650 others 3 % were on target later than 30 s after the first step, and none
    // later than 10 s after another one. Of these 9900 12 were off by more than the
    // tolerance afterwards, 0.6 W more at most.)
    assert!(
        late[0] * 10 <= rides && late[1] <= 4,
        "{late:?}, {rides} rides"
    );
    assert!(
        share_within(&off, 0.0) >= 0.99 && largest(&off) < 2.0,
        "{off:.1?}"
    );
    Ok(())
}

#[test]
fn what_the_trainer_reports_changes_no_command() -> TestResult {
    let commands = |config| -> Result<Vec<f64>, ConfigError> {
        let mut ride = Ride::warmed_up(config)?;
        ride.step_to(200).ride(100);
        ride.plant.limit_power(Some(Watts(180)));
        ride.ride(100);
        ride.plant.limit_power(None);
        ride.plant.lose_one_pedal(true);
        ride.step_to(95).ride(60);
        ride.plant.lose_one_pedal(false);
        ride.plant.set_cadence(Rpm(0.0));
        ride.ride(20);
        ride.plant.set_cadence(Rpm(80.0));
        ride.ride(60);
        ride.pause().ride(10);
        ride.step_to(150).ride(60);
        Ok(ride.log.iter().map(Second::commanded).collect())
    };
    let mut rides = whatever_it_reports(plant(0.95, 3.0));
    let Some((_, first)) = rides.next() else {
        return Ok(());
    };
    let expected = commands(first)?;
    for (label, config) in rides {
        assert!(commands(config)? == expected, "{label}");
    }
    Ok(())
}

fn share(seconds: &[Second], is_so: impl Fn(MatchState) -> bool) -> f64 {
    let count = seconds.iter().filter(|s| is_so(s.state())).count();
    count as f64 / seconds.len() as f64
}

/// How twenty rides of an hour went: twice 20 min of sweet spot, as it was recorded to
/// report, while what the trainer delivers falls by 4 % and 2 W.
#[derive(Debug, Default)]
struct Hours {
    /// The largest distance from the target over 30 s, in each of the first two steps
    /// and in each of the three after them.
    off: [Vec<f64>; 2],
    /// Steps on target only after more than 10 s, likewise.
    late: [usize; 2],
    /// Steps with comparisons refused for more than 5 % of the time.
    frozen: usize,
}

fn twenty_hours(config: PlantConfig) -> Result<Hours, ConfigError> {
    let mut hours = Hours::default();
    for seed in 1..=20 {
        let mut ride = Ride::warmed_up_with_noise(config, seed)?;
        for (index, target) in [170, 95, 170, 95, 200].into_iter().enumerate() {
            let part = usize::from(index >= 2);
            let length = if target == 95 { 300 } else { 1200 };
            let seconds = ride.step_to(target).ride(length);
            let target = f64::from(target);
            hours.off[part].push(worst_30s(&seconds[10..], target));
            hours.late[part] += usize::from(settling_time(&seconds[..60], target, 4.0) > 10);
            let tracking = share(&seconds[20..], |state| state == MatchState::Tracking);
            hours.frozen += usize::from(tracking < 0.95);
        }
        // It was the drift that was followed.
        let calibration = ride.last().decision.diagnostics.calibration;
        let delivered = 200.0 * (1.02 - 0.04) + 2.0 - 2.0;
        let error = calibration.reference_for(200.0) - delivered;
        assert!(error.abs() < 2.5, "noise {seed}: {error:.1} W");
    }
    Ok(hours)
}

fn largest(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0, f64::max)
}

// The figures in brackets in the next two tests are those of 400 other rides.

#[test]
fn an_hour_on_a_kickr_that_warms_up() -> TestResult {
    let config = PlantConfig {
        early_shift: 0.0,
        ..PlantConfig::kickr_core_2()
    };
    let Hours { off, late, frozen } = twenty_hours(config)?;
    let off = off.concat();
    // (3.3 W at most, 1.3 W on average.)
    assert!(largest(&off) <= 4.0, "{off:.1?}");
    let average = mean(off.iter().copied());
    assert!(average <= 1.6, "{average:.2} W");
    // (None of 2000 late, 10 of 2000 frozen and never more than 2 in 20 rides.)
    assert!(late[0] + late[1] <= 2, "{late:?} of 40 and 60 late");
    assert!(frozen <= 4, "{frozen} of 100 steps");
    Ok(())
}

#[test]
fn a_shift_of_the_meters_in_the_warm_up_is_forgotten_after_two_steps() -> TestResult {
    let Hours { off, late, frozen } = twenty_hours(PlantConfig::kickr_core_2())?;
    // (5.1 W at most in the first two steps, 3.3 W afterwards.)
    assert!(largest(&off[0]) <= 6.0, "{:.1?}", off[0]);
    assert!(largest(&off[1]) <= 4.0, "{:.1?}", off[1]);
    // (88 of 800 late, at most 8 of 40 in 20 rides, and none of 1200 afterwards.)
    assert!(late[0] <= 12 && late[1] <= 2, "{late:?} of 40 and 60 late");
    // (14 of 2000, at most 4 in 20 rides.)
    assert!(frozen <= 6, "{frozen} of 100 steps");
    Ok(())
}

#[test]
fn a_step_change_is_commanded_at_once_and_freezes_the_learning() -> TestResult {
    let mut ride = Ride::warmed_up(plant(1.03, 4.0))?;
    let calibration = ride.last().decision.diagnostics.calibration;
    let seconds = ride.step_to(270).ride(8);
    let expected = Watts::rounded(calibration.command_for(270.0));
    // To the watt: the correction may still have been on its way there.
    let told = seconds[0].commanded() - expected.as_f64();
    assert!(told.abs() <= 1.0, "{told}");
    for second in seconds {
        assert_eq!(second.state(), MatchState::Frozen(FreezeReason::Settling));
        assert_eq!(second.decision.diagnostics.calibration, calibration);
    }
    // Then a comparison has to be completed.
    let seconds = ride.ride(6);
    assert_eq!(
        seconds[0].state(),
        MatchState::Frozen(FreezeReason::Collecting)
    );
    // Whatever it says.
    assert!(matches!(
        seconds[5].state(),
        MatchState::Tracking | MatchState::Frozen(FreezeReason::ReferenceUnexpected)
    ));
    Ok(())
}

#[test]
fn the_wait_after_a_step_follows_the_trainer() -> TestResult {
    let mut waits = Vec::new();
    for lag in [500, 1500, 3000] {
        let config = PlantConfig {
            lag: Duration::from_millis(lag),
            ..PlantConfig::default()
        };
        let mut ride = Ride::warmed_up(config)?;
        for target in [200, 95, 200, 95] {
            ride.step_to(target).ride(60);
        }
        let seconds = ride.step_to(200).ride(20);
        let settling = MatchState::Frozen(FreezeReason::Settling);
        waits.push(seconds.iter().filter(|s| s.state() == settling).count());
        assert!(ride.last().decision.diagnostics.response_time.is_some());
    }
    assert!(waits.is_sorted() && waits[0] < waits[2], "{waits:?}");
    assert!(
        waits.iter().all(|wait| (4..=12).contains(wait)),
        "{waits:?}"
    );
    Ok(())
}

#[test]
fn stays_calm_with_delays_and_coarse_control() -> TestResult {
    for (delay, control, lag) in [(0, 0, 1500), (2, 0, 1500), (0, 1, 1500), (2, 1, 3000)] {
        let config = PlantConfig {
            report_delay: Duration::from_secs(delay),
            control_interval: Duration::from_secs(control),
            lag: Duration::from_millis(lag),
            ..PlantConfig::default()
        };
        let label = format!("delay {delay} s, control {control} s, lag {lag} ms");
        let (mut settled, mut off) = (Vec::new(), Vec::new());
        for seed in 1..=20 {
            let mut ride = Ride::with_noise(config, Matching::On, seed)?;
            let seconds = ride.step_to(170).ride(900);
            let late = settling_time(seconds, 170.0, 4.0);
            settled.push(late as f64);
            off.push(worst_30s(&seconds[90..], 170.0));
            // No oscillation: in ten minutes the load moves within 5 W.
            let steady = seconds[300..].iter().map(|s| s.pedals);
            let (low, high) = steady.fold((f64::MAX, f64::MIN), |(low, high), watts| {
                (low.min(watts), high.max(watts))
            });
            assert!(high - low < 5.0, "{label}: {low} to {high}");
            let commands = seconds[300..]
                .iter()
                .filter(|s| s.decision.command != Command::Hold);
            assert!(commands.count() <= 60, "{label}");
        }
        // (Of 500 others 5 were later and off for longer, with the largest delays.)
        assert!(share_within(&settled, 50.0) >= 0.9, "{label}: {settled:?}");
        assert!(
            share_within(&off, tolerance(170.0)) >= 0.9,
            "{label}: {off:.1?}"
        );
    }
    Ok(())
}

#[test]
fn a_change_of_calibration_is_learned_anew() -> TestResult {
    // The pedals are zeroed during the ride: a jump of 10 %.
    let (mut checking, mut settled) = (0, Vec::new());
    for seed in 1..=60 {
        let mut ride = Ride::warmed_up_with_noise(plant(1.05, 0.0), seed)?;
        ride.step_to(170).ride(120);
        let before = ride.last().correction();
        ride.plant.set_pedal_gain(0.95);
        ride.config.pedal_gain = 0.95;
        let seconds = ride.ride(20);
        checking += usize::from(seconds[19].state() == CHECKING);
        let moved = (seconds[19].correction() - before).abs();
        assert!(moved < 3.0, "noise {seed}: {moved:.1} W");
        settled.push(settling_time(ride.ride(280), 170.0, 4.0) as f64);
    }
    // (Of 1000 others 998 were checking by then, and moved by 1.5 W at most. Half were
    // on target after 55 s, none before 45 s, 1 % after 71 s.)
    assert!(checking >= 57, "{checking} of 60");
    assert!(settled.iter().all(|&second| second >= 30.0), "{settled:?}");
    assert!(share_within(&settled, 100.0) >= 0.93, "{settled:?}");
    Ok(())
}

/// An easy ride as a real one is recorded: pedals whose reading scatters by a
/// tenth from one second to the next, and a cadence that wanders by some rpm,
/// which moves power in and out of a heavy flywheel.
fn restless(pedal_gain: f64, pedal_offset: f64) -> PlantConfig {
    PlantConfig {
        pedal_noise: 0.25,
        flywheel_inertia: 30.0,
        cadence: Rpm(84.0),
        cadence_wander: 6.0,
        ..plant(pedal_gain, pedal_offset)
    }
}

/// Rides 95 and 76 W in turn, two minutes each, and returns by how much the
/// pedals missed each step on average, without their noise and the flywheel.
fn easy_steps(ride: &mut Ride, steps: usize) -> Vec<f64> {
    let targets = [95, 76].into_iter().cycle().take(steps);
    targets
        .map(|target| {
            let seconds = ride.step_to(target).ride(120);
            mean(seconds[20..].iter().map(|s| s.pedals)) - f64::from(target)
        })
        .collect()
}

#[test]
fn a_restless_rider_at_low_power_is_held_on_target() -> TestResult {
    let mut wrong = 0;
    for seed in 1..=40 {
        let mut ride = Ride::with_noise(restless(1.0, 0.0), Matching::On, seed)?;
        // A start that teaches little: the legs speed the flywheel up, then the
        // rider skips ahead.
        ride.plant.set_cadence(Rpm(66.0));
        ride.step_to(68).ride(16);
        ride.plant.set_cadence(Rpm(84.0));
        ride.ride(24);
        ride.step_to(95).ride(3);
        let missed = easy_steps(&mut ride, 6);
        wrong += usize::from(missed.iter().any(|watts| watts.abs() >= 4.0));
        // What it takes for speeding up is the inertia it has learned.
        let inertia = ride.controller.learner.steady(Reading {
            command: 0.0,
            reference: 0.0,
            kinetic: -1.0,
        });
        assert!((inertia - 30.0).abs() < 6.0, "noise {seed}: {inertia}");
    }
    // (1 of some 2400 others.)
    assert!(wrong <= 1, "{wrong} of 40");
    Ok(())
}

#[test]
fn what_was_learned_wrong_is_corrected_from_scattered_readings() -> TestResult {
    // Nothing tells the controller that what it learned first no longer holds,
    // and single readings scatter by more than the change.
    for (before, after) in [(8.0, 0.0), (0.0, 8.0)] {
        let mut wrong = 0;
        for seed in 1..=50 {
            let mut ride = Ride::with_noise(restless(1.0, before), Matching::On, seed)?;
            easy_steps(&mut ride, 2);
            ride.plant.set_pedal_offset(after);
            ride.config.pedal_offset = after;
            let missed = easy_steps(&mut ride, 4);
            wrong += usize::from(missed[2..].iter().any(|watts| watts.abs() >= 4.0));
        }
        // (2 of 1000 others.)
        assert!(wrong <= 2, "{before} to {after} W: {wrong} of 50");
    }
    Ok(())
}

#[test]
fn the_correction_is_limited_in_watts_and_as_a_share() -> TestResult {
    // Pedals 30 % low, which this configuration would believe.
    let config = PowerMatchConfig {
        plausible_share: 0.5,
        gain_spread: 0.2,
        ..PowerMatchConfig::default()
    };
    for (index, (target, limit)) in [(100, 20.0), (170, 34.0), (270, 40.0)]
        .into_iter()
        .enumerate()
    {
        let mut at_limit = 0;
        for seed in 1..=40 {
            let mut ride = Ride::with_noise(plant(0.7, 0.0), Matching::On, seed)?;
            ride.controller = PowerMatch::new(config, Matching::On)?;
            for target in [100, 170].into_iter().take(index) {
                ride.step_to(target).ride(120);
            }
            let seconds = ride.step_to(target).ride(120);
            assert!(seconds.iter().all(|s| s.correction() <= limit));
            at_limit += usize::from(seconds[119].correction() == limit);
        }
        // (Of 1000 others 14 had given it back at 100 W just then, none at the others.)
        assert!(at_limit >= 36, "{target} W: {at_limit} of 40");
    }
    Ok(())
}

/// The load still grows from a start when a harder step begins: it goes on growing at the pace of any
/// load, however high the new target is.
#[test]
fn a_harder_step_in_a_start_comes_no_faster() -> TestResult {
    for begins in 1..5 {
        let mut ride = Ride::new(PlantConfig::default(), Matching::Off)?;
        ride.demand = Some(demand(150, 1));
        ride.ride(begins);
        ride.demand = Some(Demand {
            max_power: Watts(1200),
            ..demand(900, 2)
        });
        ride.ride(8);
        for pair in ride.log.windows(2) {
            let more = pair[1].commanded() - pair[0].commanded();
            assert!(more <= 61.0, "{more} W at once, {begins} s after the start");
        }
    }
    Ok(())
}

#[test]
fn a_ramp_is_followed() -> TestResult {
    let (mut tracking, mut off) = (Vec::new(), Vec::new());
    for seed in 1..=30 {
        let ride = Ride::warmed_up_with_noise(plant(0.93, 0.0), seed)?;
        let last = &ride.log[300..];
        tracking.push(share(last, |s| s == MatchState::Tracking));
        let errors = last.iter().enumerate().map(|(second, s)| {
            let target = 86 + (300 + second) * 47 / 600;
            s.pedals - target as f64
        });
        off.push(mean(errors).abs());
    }
    assert!(tracking.iter().all(|&share| share > 0.9), "{tracking:.2?}");
    assert!(share_within(&off, 1.0) >= 0.9, "{off:.1?}");
    Ok(())
}

#[test]
fn without_matching_the_error_of_the_meters_stays() -> TestResult {
    for matching in [Matching::Off, Matching::TrainerIsReference] {
        let mut ride = Ride::new(plant(1.03, 4.0), matching)?;
        let seconds = ride.step_to(170).ride(120);
        // 170 × 1.03 + 4 = 179.1, and the average of the scatter, 0.8 W.
        assert!((error(&seconds[20..], 170.0) - 9.1).abs() < 4.0);
        assert!(
            seconds
                .iter()
                .all(|s| s.state() == MatchState::PassThrough && s.correction() == 0.0)
        );
        // Nothing more to say once the load has grown.
        assert_eq!(seconds[STARTED].commanded(), 170.0);
        assert!(
            seconds[STARTED..]
                .iter()
                .all(|s| s.decision.command == Command::Hold)
        );
    }
    Ok(())
}

#[test]
fn switching_matching_off_drops_the_correction() -> TestResult {
    let mut ride = Ride::new(PlantConfig::default(), Matching::On)?;
    ride.step_to(170).ride(60);
    ride.controller.set_matching(Matching::Off);
    let last = &ride.ride(5)[4];
    assert_eq!(last.correction(), 0.0);
    assert_eq!(last.commanded(), 170.0);
    Ok(())
}

// Reference lost or broken

#[test]
fn a_dropout_changes_nothing_however_long() -> TestResult {
    let mut ride = Ride::warmed_up(plant(1.05, 3.0))?;
    ride.step_to(170).ride(120);
    let before = ride.last().decision.diagnostics.calibration;
    ride.plant.connect_pedals(false);
    let seconds = ride.ride(300);
    assert_eq!(seconds[299].state(), MatchState::ReferenceLost);
    assert_eq!(seconds[299].decision.diagnostics.calibration, before);
    assert!(seconds.iter().all(|s| (s.pedals - 170.0).abs() < 4.0));
    // What was learned serves the next steps too.
    for target in [95, 220] {
        let seconds = ride.step_to(target).ride(60);
        let target = f64::from(target);
        assert!((seconds[59].pedals - target).abs() < 4.0);
    }
    ride.plant.connect_pedals(true);
    let seconds = ride.ride(60);
    // Compared again, whatever it says.
    let state = seconds[15].state();
    assert!(
        matches!(state, MatchState::Tracking | CHECKING),
        "{state:?}"
    );
    assert!(seconds.iter().all(|s| (s.pedals - 220.0).abs() < 4.0));
    Ok(())
}

#[test]
fn a_reference_that_never_reports_leaves_the_target_alone() -> TestResult {
    let mut ride = Ride::new(PlantConfig::default(), Matching::On)?;
    ride.plant.connect_pedals(false);
    // Without the pedals' cadence the load waits for a sign of life.
    ride.config.trainer_cadence = true;
    let config = PlantConfig {
        trainer_cadence: true,
        ..PlantConfig::default()
    };
    ride.plant = Plant::new(config, 1);
    ride.plant.connect_pedals(false);
    let seconds = ride.step_to(170).ride(60);
    assert!(seconds[STARTED..].iter().all(|s| s.commanded() == 170.0));
    Ok(())
}

#[test]
fn an_implausible_reference_is_not_followed() -> TestResult {
    type Fault = fn(&mut Ride);
    let faults: [(&str, Fault); 2] = [
        ("one pedal lost", |ride| ride.plant.lose_one_pedal(true)),
        ("zero reading", |ride| ride.plant.set_pedal_gain(0.0)),
    ];
    for (label, fault) in faults {
        for learned in [0, 120] {
            let mut ride = Ride::new(plant(1.05, 0.0), Matching::On)?;
            ride.step_to(205).ride(learned);
            let before = ride.log.last().map_or(0.0, Second::correction);
            fault(&mut ride);
            let seconds = ride.ride(120);
            let label = format!("{label} after {learned} s");
            assert_eq!(
                seconds[25].state(),
                MatchState::ReferenceImplausible,
                "{label}"
            );
            assert_eq!(seconds[119].state(), MatchState::ReferenceImplausible);
            let moved = seconds
                .iter()
                .map(|s| (s.correction() - before).abs())
                .fold(0.0, f64::max);
            assert!(moved < 3.0, "{label}: the correction moved by {moved}");
            // Nor does a new step.
            let seconds = ride.step_to(170).ride(60);
            assert!(seconds[59].correction() < 3.0, "{label}");
        }
    }
    Ok(())
}

#[test]
fn a_pedal_found_again_is_followed_again() -> TestResult {
    let (mut found, mut off) = (Vec::new(), Vec::new());
    for seed in 1..=60 {
        let mut ride = Ride::with_noise(plant(1.05, 0.0), Matching::On, seed)?;
        ride.step_to(205).ride(120);
        ride.plant.lose_one_pedal(true);
        ride.ride(60);
        ride.plant.lose_one_pedal(false);
        let seconds = ride.ride(120);
        let tracking = |s: &Second| s.state() == MatchState::Tracking;
        let after = seconds.iter().position(tracking);
        found.push(after.map_or(f64::INFINITY, |second| second as f64));
        let distances = seconds.iter().map(|s| (s.pedals - 205.0).abs());
        off.push(distances.fold(0.0, f64::max));
    }
    // The comparison in which it came back, and four that agree. (Of 1000 others 1 % later
    // than 27 s, and one more than 5 W off.)
    assert!(share_within(&found, 30.0) >= 0.93, "{found:?}");
    assert!(share_within(&off, 5.0) >= 0.96, "{off:.1?}");
    Ok(())
}

#[test]
fn a_passing_jump_of_the_reference_is_not_followed() -> TestResult {
    for gain in [1.12, 0.88] {
        let mut moved = Vec::new();
        for seed in 1..=50 {
            let mut ride = Ride::warmed_up_with_noise(plant(1.0, 0.0), seed)?;
            ride.step_to(200).ride(120);
            ride.plant.set_pedal_gain(gain);
            moved.push(moved_while(&mut ride, 40));
        }
        // Of the 24 W that they jump by. (3.5 W at most of 1000 others, 6 beyond 3 W.)
        assert!(share_within(&moved, 3.0) >= 0.93, "{gain}: {moved:.1?}");
        assert!(largest(&moved) < 6.0, "{gain}: {moved:.1?}");
    }
    Ok(())
}

#[test]
fn a_moment_without_pedalling_teaches_nothing() -> TestResult {
    // Pedals hold their last cadence for a while when the rider coasts.
    let mut controller = PowerMatch::new(at_once(), Matching::On)?;
    let (mut told, mut before) = (0, None);
    for second in 0..300 {
        let at = Instant(second * 1000);
        let is_coasting = second > 60 && second % 23 < 3;
        controller.reference_power(Watts(if is_coasting { 0 } else { told + 4 }), at);
        controller.reference_cadence(Rpm(85.0), at);
        let diagnostics = obeyed(&mut controller, Some(demand(100, 0)), at).diagnostics;
        told = diagnostics.commanded.map_or(told, |watts| watts.0);
        let reads = diagnostics.calibration.reference_for(100.0);
        if second == 60 {
            before = Some(reads);
        }
        if let Some(before) = before {
            assert!(reads > before - 1.0, "{reads} after {second} s");
            assert_ne!(diagnostics.state, MatchState::ReferenceImplausible);
        }
    }
    assert!(before.is_some_and(|before| before > 102.0));
    Ok(())
}

// A trainer that cannot or does not do what it is told

/// Rides at `target` while the plant is limited, and returns how far the
/// correction moved from where it was.
fn moved_while(ride: &mut Ride, seconds: u64) -> f64 {
    let before = ride.last().correction();
    ride.ride(seconds)
        .iter()
        .map(|s| (s.correction() - before).abs())
        .fold(0.0, f64::max)
}

#[test]
fn a_ceiling_does_not_wind_the_correction_up() -> TestResult {
    for (gain, offset) in [(1.0, 0.0), (1.03, 4.0), (0.95, 0.0)] {
        for short in [5, 10, 25, 50] {
            // A lack of 5 W is within the noise: it is noticed late, dropped, and tried
            // again. So more rides are looked at.
            let last = if short == 5 { 208 } else { 60 };
            let noises =
                (9..=last).map(|seed| (format!("noise {seed}"), plant(gain, offset), seed));
            let (mut starts, mut moves) = (Vec::new(), Vec::new());
            for (_, config, noise) in variations(plant(gain, offset)).chain(noises) {
                let mut ride = Ride::warmed_up_with_noise(config, noise)?;
                ride.step_to(260).ride(60);
                ride.step_to(95).ride(60);
                ride.step_to(260).ride(60);
                let reached = ride.plant.power() - f64::from(short);
                ride.plant.limit_power(Some(Watts::rounded(reached)));
                let moved = moved_while(&mut ride, 600);
                moves.push(moved);
                ride.plant.limit_power(None);
                ride.step_to(95).ride(60);
                let first = ride.step_to(260).ride(1)[0].commanded() * gain + offset;
                starts.push((first - 260.0).abs());
            }
            // (Of 6000 others 26 W or more in 7, and never 30.)
            let label = format!("{gain} {offset}, {short} W short: {moves:.0?}");
            assert!(share_within(&moves, 28.0) >= 0.97, "{label}");
            starts.sort_by(f64::total_cmp);
            // How wrong the next interval starts. At most a creep not yet noticed is
            // left. (Of 500 others with 5 W: 4 W at the median, 16 W in one of ten,
            // 3 % beyond 22 W at gain 1.03, 26 W at worst. With more: 13 W at worst of 1500, and 17 W
            // once in the seeds of this test.)
            let label = format!("{gain} {offset}, {short} W short: {starts:.0?}");
            let (usual, beyond, worst) = if short == 5 {
                (7.0, 0.08, 35.0)
            } else {
                (3.0, 0.04, 30.0)
            };
            assert!(starts[starts.len() / 2] <= usual, "{label}");
            let limit = if short == 5 { 22.0 } else { 14.0 };
            assert!(1.0 - share_within(&starts, limit) <= beyond, "{label}");
            assert!(largest(&starts) <= worst, "{label}");
        }
    }
    Ok(())
}

#[test]
fn a_ceiling_is_noticed_and_its_end_too() -> TestResult {
    let (mut noticed, mut tracking, mut settled) = (Vec::new(), Vec::new(), Vec::new());
    let first = |seconds: &[Second], state: MatchState| {
        let at = seconds.iter().position(|s| s.state() == state);
        at.map_or(f64::INFINITY, |second| second as f64)
    };
    for seed in 1..=100 {
        let mut ride = Ride::warmed_up_with_noise(plant(1.0, 0.0), seed)?;
        ride.step_to(260).ride(120);
        ride.plant.limit_power(Some(Watts(235)));
        noticed.push(first(ride.ride(200), NOT_FOLLOWING));
        ride.plant.limit_power(None);
        let seconds = ride.ride(60);
        tracking.push(first(seconds, MatchState::Tracking));
        settled.push(settling_time(seconds, 260.0, 4.0) as f64);
    }
    // (Of 1000 others: noticed within 73 s in the middle, 1.3 % after 150 s. Once it is
    // able again: matched within 18 s in the middle, 0.3 % after 30 s; on target within
    // 25 s, 1 % after 30 s.)
    assert!(share_within(&noticed, 150.0) >= 0.93, "{noticed:?}");
    assert!(share_within(&tracking, 30.0) >= 0.96, "{tracking:?}");
    assert!(share_within(&settled, 35.0) >= 0.95, "{settled:?}");
    Ok(())
}

#[test]
fn a_floor_in_the_recoveries_does_not_spoil_the_next_interval() -> TestResult {
    for floor in [105.0, 115.0, 125.0, 150.0] {
        for (reading, config) in whatever_it_reports(plant(1.03, 0.0)) {
            let mut ride = Ride::warmed_up(config)?;
            ride.step_to(175).ride(120);
            ride.plant.set_power_floor(floor);
            for _ in 0..3 {
                ride.step_to(95).ride(300);
                let first = ride.step_to(175).ride(1)[0].commanded() * 1.03;
                assert!(
                    (first - 175.0).abs() < 5.0,
                    "floor {floor}, {reading}: starts at {first:.0} W"
                );
                let seconds = ride.ride(120);
                assert!(worst_30s(&seconds[10..], 175.0) <= tolerance(175.0));
            }
        }
    }
    Ok(())
}

#[test]
fn a_floor_from_the_very_start_is_not_taken_for_a_calibration() -> TestResult {
    let config = PlantConfig {
        power_floor: 125.0,
        ..plant(1.0, 0.0)
    };
    let mut ride = Ride::new(config, Matching::On)?;
    let seconds = ride.step_to(95).ride(300);
    // Too far above for any calibration: known from the first comparison.
    assert!(seconds.iter().all(|s| s.correction() == 0.0));
    assert_eq!(
        seconds[25].state(),
        MatchState::Frozen(FreezeReason::TrainerNotFollowing)
    );
    assert_eq!(
        ride.last().state(),
        MatchState::Frozen(FreezeReason::TrainerNotFollowing)
    );
    assert_eq!(ride.last().correction(), 0.0);
    // At a slower cadence the flywheel, and the floor with it, comes down.
    ride.plant.set_cadence(Rpm(62.0));
    ride.ride(60);
    assert_eq!(ride.last().state(), MatchState::Tracking);
    Ok(())
}

#[test]
fn a_trainer_that_ignores_commands_is_noticed() -> TestResult {
    let mut controller = PowerMatch::new(PowerMatchConfig::default(), Matching::On)?;
    let mut last = MatchState::Idle;
    for second in 0..400 {
        let at = Instant(second * 1000);
        let noise = [4, -5, 1, 0, -2, 3][second as usize % 6];
        controller.reference_power(Watts(130 + noise), at);
        controller.reference_cadence(Rpm(85.0), at);
        let step = second / 100;
        let target = [120, 150, 110, 140][step as usize];
        let demand = Some(demand(target, step as u32));
        let diagnostics = obeyed(&mut controller, demand, at).diagnostics;
        assert!(diagnostics.correction.abs() < 20.0, "{diagnostics:?}");
        if step > 0 && second % 100 > 20 {
            assert_eq!(
                diagnostics.state,
                MatchState::Frozen(FreezeReason::TrainerNotFollowing),
                "after {second} s"
            );
        }
        last = diagnostics.state;
    }
    assert_ne!(last, MatchState::Tracking);
    Ok(())
}

#[test]
fn a_changing_cadence_teaches_nothing() -> TestResult {
    // The flywheel takes and gives back power that the trainer does not count.
    let config = PlantConfig {
        flywheel_inertia: 20.0,
        cadence: Rpm(70.0),
        ..plant(1.0, 0.0)
    };
    let mut ride = Ride::warmed_up(config)?;
    ride.step_to(170).ride(120);
    let before = ride.last().decision.diagnostics.calibration;
    let mut was_unsteady = false;
    for second in 0..120 {
        // Up from 70 to 100 rpm in 15 s and down again, four times.
        let step = second % 30;
        let rpm = if step < 15 {
            70 + 2 * step
        } else {
            130 - 2 * step
        };
        ride.plant.set_cadence(Rpm(rpm as f32));
        ride.ride(1);
        was_unsteady |= ride.last().state() == MatchState::Frozen(FreezeReason::UnsteadyCadence);
    }
    assert!(was_unsteady);
    let after = ride.last().decision.diagnostics.calibration;
    let moved = after.reference_for(170.0) - before.reference_for(170.0);
    assert!(moved.abs() < 2.0, "{moved}");
    Ok(())
}

#[test]
fn stopping_and_starting_again_teach_nothing() -> TestResult {
    let config = PlantConfig {
        flywheel: Duration::from_secs(5),
        flywheel_inertia: 20.0,
        ..plant(1.03, 4.0)
    };
    let mut ride = Ride::warmed_up(config)?;
    ride.step_to(200).ride(60);
    let before = ride.last().decision.diagnostics.calibration;
    for _ in 0..5 {
        ride.plant.set_cadence(Rpm(0.0));
        ride.ride(10);
        ride.plant.set_cadence(Rpm(88.0));
        ride.ride(15);
    }
    let after = ride.last().decision.diagnostics.calibration;
    let moved = after.reference_for(200.0) - before.reference_for(200.0);
    assert!(moved.abs() < 3.0, "{moved}");
    Ok(())
}

// Cadence

#[test]
fn easing_lets_a_tired_rider_out_of_the_spiral_of_any_brake() -> TestResult {
    for brake in BRAKES {
        let config = PlantConfig {
            brake,
            ..PlantConfig::default()
        };
        let (mut moved, mut off) = (Vec::new(), Vec::new());
        for seed in 1..=30 {
            let mut ride = Ride::warmed_up_with_noise(config, seed)?;
            ride.step_to(270).ride(60);
            let before = ride.last().correction();
            // Out of strength for 5 s. With a fixed target cadence would never
            // come back: see the plant's own test.
            ride.plant.set_strength(10.0);
            ride.ride(5);
            ride.plant.set_strength(45.0);
            let seconds = ride.ride(40);
            assert!(
                seconds
                    .iter()
                    .any(|s| s.state() == MatchState::Frozen(FreezeReason::LowCadence))
            );
            let cadence = ride.plant.cadence().0;
            assert!(cadence > 80.0, "brake {brake}: {cadence} rpm");
            // What happened meanwhile taught nothing false.
            moved.push((ride.last().correction() - before).abs());
            let seconds = ride.ride(60);
            let error = mean(seconds[10..].iter().map(|s| s.pedals)) - 270.0;
            off.push(error.abs());
        }
        // (Of 2000 others 5 moved by 2 W or more, and none was further off.)
        assert!(
            share_within(&moved, 2.0) >= 0.9,
            "brake {brake}: {moved:.1?}"
        );
        assert!(share_within(&off, 3.5) >= 0.9, "brake {brake}: {off:.1?}");
    }
    Ok(())
}

#[test]
fn torque_falls_with_cadence_while_easing() -> TestResult {
    // The cadence is imposed: 65 to 20 rpm in 4 s, then on to a standstill. The first
    // slow turn alone is not believed yet.
    let mut controller = PowerMatch::new(at_once(), Matching::Off)?;
    let mut commanded = Vec::new();
    for (second, cadence) in [65.0, 65.0, 53.75, 42.5, 31.25, 20.0, 10.0, 0.0]
        .into_iter()
        .enumerate()
    {
        let at = Instant(second as u64 * 1000);
        controller.reference_cadence(Rpm(cadence), at);
        let decision = obeyed(&mut controller, Some(demand(270, 0)), at);
        let watts = decision.diagnostics.commanded.map_or(0.0, Watts::as_f64);
        commanded.push((f64::from(cadence), watts));
    }
    assert_eq!(commanded[2].1, 270.0);
    // 270 W at 50 rpm is 51.6 N·m; from there it only gets lighter.
    let torque = |(cadence, watts): (f64, f64)| {
        if cadence > 0.0 {
            watts / (cadence * core::f64::consts::TAU / 60.0)
        } else {
            0.0
        }
    };
    let torques: Vec<_> = commanded[4..].iter().copied().map(torque).collect();
    assert!(torques[0] < 51.6, "{torques:?}");
    assert!(
        torques.windows(2).all(|pair| pair[1] < pair[0]),
        "{torques:?}"
    );
    assert_eq!(commanded[7].1, 0.0);
    Ok(())
}

#[test]
fn stopping_takes_the_load_off_and_pedalling_restores_it() -> TestResult {
    for brake in BRAKES {
        let config = PlantConfig {
            brake,
            ..PlantConfig::default()
        };
        let mut ride = Ride::new(config, Matching::On)?;
        ride.step_to(200).ride(60);
        ride.plant.set_cadence(Rpm(0.0));
        let seconds = ride.ride(20);
        assert!(seconds[19].commanded() < 2.0);
        ride.plant.set_cadence(Rpm(88.0));
        let seconds = ride.ride(60);
        assert!(seconds.iter().all(|s| s.torque < 45.0));
        // The load has to settle before anything is learned from it.
        let restored = seconds.iter().find(|s| {
            let diagnostics = s.decision.diagnostics;
            diagnostics.easing == 1.0 && diagnostics.cadence.is_some()
        });
        assert_eq!(
            restored.map(Second::state),
            Some(MatchState::Frozen(FreezeReason::Settling))
        );
        let settled = settling_time(seconds, 200.0, 6.0);
        assert!(settled <= 20, "brake {brake}: {settled} s");
    }
    Ok(())
}

#[test]
fn the_load_stays_off_when_the_pedals_fall_silent() -> TestResult {
    let mut ride = Ride::new(PlantConfig::default(), Matching::On)?;
    ride.step_to(270).ride(60);
    ride.plant.set_cadence(Rpm(0.0));
    let eased = ride.ride(5)[4].commanded();
    assert!(eased < 100.0);
    ride.plant.connect_pedals(false);
    let seconds = ride.ride(60);
    assert!(seconds.iter().all(|s| s.commanded() <= eased));
    assert_eq!(seconds[59].decision.diagnostics.cadence, None);
    // The rider goes on and the pedals wake up.
    ride.plant.connect_pedals(true);
    ride.plant.set_cadence(Rpm(88.0));
    let seconds = ride.ride(60);
    assert!(settling_time(seconds, 270.0, 6.0) <= 30);
    Ok(())
}

#[test]
fn the_trainers_cadence_serves_while_the_pedals_are_silent() -> TestResult {
    let config = PlantConfig {
        trainer_cadence: true,
        ..PlantConfig::default()
    };
    let mut ride = Ride::new(config, Matching::On)?;
    ride.step_to(270).ride(60);
    ride.plant.connect_pedals(false);
    ride.ride(10);
    assert!(ride.last().decision.diagnostics.cadence.is_some());
    ride.plant.set_cadence(Rpm(0.0));
    assert!(ride.ride(15)[14].commanded() < 5.0);
    // Without the pedals ever coming back.
    ride.plant.set_cadence(Rpm(88.0));
    assert!(ride.ride(40)[39].commanded() > 250.0);
    Ok(())
}

#[test]
fn a_new_start_ends_an_easing_that_nothing_else_can() -> TestResult {
    let mut ride = Ride::new(PlantConfig::default(), Matching::On)?;
    ride.step_to(200).ride(60);
    ride.plant.set_cadence(Rpm(0.0));
    ride.ride(5);
    ride.plant.connect_pedals(false);
    ride.plant.set_cadence(Rpm(88.0));
    assert!(ride.ride(30)[29].commanded() < 100.0);
    ride.pause().ride(1);
    assert!(ride.step_to(200).ride(10)[9].commanded() > 180.0);
    Ok(())
}

#[test]
fn work_planned_at_low_cadence_is_given_in_full() -> TestResult {
    for (cadence, planned) in [
        (60.0, CadenceTarget::between(60.0, 70.0)),
        (45.0, CadenceTarget::exactly(45.0)),
    ] {
        let config = PlantConfig {
            cadence: Rpm(cadence),
            ..PlantConfig::default()
        };
        let mut ride = Ride::new(config, Matching::On)?;
        ride.step_to(190);
        if let Some(demand) = &mut ride.demand {
            demand.cadence = Some(planned);
        }
        let seconds = ride.ride(120);
        assert!(
            seconds[STARTED..]
                .iter()
                .all(|s| s.decision.diagnostics.easing == 1.0)
        );
        // (The average of a minute scatters by 1.1 W by itself.)
        assert!(error(&seconds[60..], 190.0).abs() < 4.5);
        // It is still a rider in trouble when it falls well below the plan.
        ride.plant.set_cadence(Rpm(30.0));
        assert!(ride.ride(20)[19].decision.diagnostics.easing < 1.0);
    }
    // A high planned cadence does not raise the threshold.
    let mut controller = PowerMatch::new(at_once(), Matching::On)?;
    controller.reference_cadence(Rpm(55.0), Instant(0));
    let fast = Demand {
        cadence: Some(CadenceTarget::exactly(100.0)),
        ..demand(200, 0)
    };
    let decision = obeyed(&mut controller, Some(fast), Instant(0));
    assert_eq!(decision.diagnostics.easing, 1.0);
    Ok(())
}

// Taking ERG up

#[test]
fn legs_at_rest_are_not_loaded_when_cadence_is_unknown() -> TestResult {
    let mut controller = PowerMatch::new(PowerMatchConfig::default(), Matching::On)?;
    let mut commanded = |second: u64, watts: Option<i16>| {
        let at = Instant(second * 1000);
        if let Some(watts) = watts {
            controller.trainer_power(Watts(watts), at);
        }
        let decision = obeyed(&mut controller, Some(demand(220, 0)), at);
        decision.diagnostics.commanded.map_or(0, |watts| watts.0)
    };
    // Nothing is heard at first, then the trainer says that nobody pedals.
    for second in 0..60 {
        let watts = commanded(second, (second > 20).then_some(0));
        assert!(watts <= 50, "{watts} W after {second} s");
    }
    // It takes the start load turning to know.
    let growing: Vec<i16> = (60..67).map(|s| commanded(s, Some(50))).collect();
    assert!(growing.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!((growing[0], growing[6]), (50, 220));
    Ok(())
}

#[test]
fn the_load_grows_over_some_seconds_after_a_stop() -> TestResult {
    let mut controller = PowerMatch::new(PowerMatchConfig::default(), Matching::Off)?;
    let mut commanded = Vec::new();
    for second in 0..120 {
        let at = Instant(second * 1000);
        // 90 s without pedalling, then 60 rpm at once.
        let is_riding = !(10..100).contains(&second);
        controller.reference_cadence(Rpm(if is_riding { 60.0 } else { 0.0 }), at);
        let decision = obeyed(&mut controller, is_riding.then(|| demand(214, 0)), at);
        commanded.push(decision.diagnostics.commanded.map_or(0, |watts| watts.0));
    }
    assert_eq!(commanded[99], 0);
    assert_eq!(commanded[100..107], [50, 83, 116, 148, 181, 214, 214]);
    Ok(())
}

/// A strong rider's target would come faster in those five seconds than any load may that legs did
/// not have. It takes the time that it needs, evenly to the end.
#[test]
fn no_target_grows_faster_than_any_load_may() -> TestResult {
    let mut controller = PowerMatch::new(PowerMatchConfig::default(), Matching::Off)?;
    let mut commanded = Vec::new();
    for second in 0..12 {
        let at = Instant(second * 1000);
        controller.reference_cadence(Rpm(85.0), at);
        let decision = obeyed(&mut controller, Some(demand(400, 0)), at);
        commanded.push(decision.diagnostics.commanded.map_or(0, |watts| watts.0));
    }
    assert_eq!(commanded[..8], [50, 110, 170, 230, 290, 350, 400, 400]);
    Ok(())
}

// Commands

#[test]
fn a_pause_releases_the_trainer_and_keeps_what_was_learned() -> TestResult {
    let mut ride = Ride::new(PlantConfig::default(), Matching::On)?;
    ride.step_to(170).ride(120);
    let before = ride.last().decision.diagnostics.calibration;
    let seconds = ride.pause().ride(120);
    assert_eq!(seconds[0].decision.command, Command::Release);
    assert!(
        seconds[1..]
            .iter()
            .all(|s| s.decision.command == Command::Hold && s.state() == MatchState::Idle)
    );
    assert_eq!(seconds[119].decision.diagnostics.commanded, None);
    let seconds = ride.step_to(170).ride(60);
    assert_eq!(
        seconds[STARTED].commanded(),
        before.command_for(170.0).round()
    );
    assert!(
        seconds[STARTED + 8..]
            .iter()
            .all(|s| (s.pedals - 170.0).abs() < 4.0)
    );
    Ok(())
}

#[test]
fn a_lost_command_is_given_again() -> TestResult {
    let mut ride = Ride::new(PlantConfig::default(), Matching::Off)?;
    ride.step_to(170).ride(10);
    ride.controller.forget_command();
    let again = ride.ride(1)[0].decision.command;
    assert_eq!(again, Command::SetPower(Watts(170)));
    ride.pause().ride(5);
    ride.controller.forget_command();
    assert_eq!(ride.ride(1)[0].decision.command, Command::Release);
    // What it held meanwhile is not known: nothing is learned from that.
    let mut ride = Ride::new(PlantConfig::default(), Matching::On)?;
    ride.step_to(170).ride(60);
    assert_eq!(ride.last().state(), MatchState::Tracking);
    ride.controller.forget_command();
    assert_eq!(
        ride.ride(2)[1].state(),
        MatchState::Frozen(FreezeReason::Settling)
    );
    Ok(())
}

#[test]
fn no_correction_goes_above_the_workouts_cap() -> TestResult {
    let mut ride = Ride::warmed_up(plant(0.92, 0.0))?;
    let capped = Demand {
        max_power: Watts(280),
        ..demand(275, 1)
    };
    ride.demand = Some(capped);
    let seconds = ride.ride(60);
    assert!(seconds.iter().all(|s| s.commanded() == 280.0));
    Ok(())
}

/// Prints the numbers to look at when changing a constant:
/// `cargo test -p coach-core behaviour -- --ignored --nocapture --test-threads 1`.
#[test]
#[ignore = "prints tables for tuning, asserts nothing"]
fn behaviour() -> TestResult {
    println!("\ncold start at 170 W: settled to 4 W after s, worst 30 s average from 90 s on, W");
    for (gain, offset) in METERS {
        print!("{gain:4} {offset:4}");
        for (_, config) in whatever_it_reports(plant(gain, offset)) {
            let mut ride = Ride::new(config, Matching::On)?;
            let seconds = ride.step_to(170).ride(600);
            let settled = settling_time(seconds, 170.0, 4.0);
            print!(" | {settled:2} {:4.1}", worst_30s(&seconds[90..], 170.0));
        }
        println!();
    }
    println!("after the warm-up, steps to {LEVELS:?}: first command off by, W");
    for (gain, offset) in METERS {
        let mut ride = Ride::warmed_up(plant(gain, offset))?;
        print!("{gain:4} {offset:4}");
        for target in LEVELS {
            let seconds = ride.step_to(target).ride(90);
            let first = seconds[0].commanded() * gain + offset - f64::from(target);
            print!(" | {first:5.1}");
        }
        println!();
    }
    println!("an hour while the trainer warms up (170, 95, 170, 95, 200 W), by reading:");
    println!("settled to 4 W after s | worst 30 s average from 10 s on, W | commands per min");
    for (label, config) in whatever_it_reports(PlantConfig::kickr_core_2()) {
        let mut ride = Ride::warmed_up(config)?;
        let (mut settled, mut worst, mut commands) = (0, 0.0_f64, 0);
        for target in [170, 95, 170, 95, 200] {
            let seconds = ride
                .step_to(target)
                .ride(if target == 95 { 300 } else { 1200 });
            let target = f64::from(target);
            settled = settled.max(settling_time(&seconds[..60], target, 4.0));
            worst = worst.max(worst_30s(&seconds[10..], target));
            commands += seconds
                .iter()
                .filter(|s| s.decision.command != Command::Hold)
                .count();
        }
        println!(
            "{label:12} | {settled:2} | {worst:3.1} | {:.1}",
            commands as f64 / 70.0
        );
    }
    println!("ceiling at 260 W: short by, W | correction moved by, W | noticed after, s");
    for short in [5, 10, 15, 25, 50] {
        let mut ride = Ride::warmed_up(plant(1.0, 0.0))?;
        ride.step_to(260).ride(120);
        let before = ride.last().correction();
        ride.plant.limit_power(Some(Watts(260 - short)));
        let seconds = ride.ride(1200);
        let moved = seconds
            .iter()
            .map(|s| (s.correction() - before).abs())
            .fold(0.0, f64::max);
        let noticed = seconds
            .iter()
            .position(|s| s.state() == MatchState::Frozen(FreezeReason::TrainerNotFollowing));
        println!("{short:3} | {moved:4.1} | {noticed:?}");
    }
    println!("brake | lowest cadence, rpm | seconds below 80 rpm");
    for brake in BRAKES {
        let config = PlantConfig {
            brake,
            ..PlantConfig::default()
        };
        let mut ride = Ride::warmed_up(config)?;
        ride.step_to(270).ride(60);
        ride.plant.set_strength(10.0);
        let (mut lowest, mut slow) = (f32::MAX, 0);
        for second in 0..60 {
            if second == 5 {
                ride.plant.set_strength(45.0);
            }
            ride.ride(1);
            let cadence = ride.plant.cadence().0;
            lowest = lowest.min(cadence);
            slow += i32::from(cadence < 80.0);
        }
        println!("{brake:4} | {lowest:4.1} | {slow}");
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct AnyInput {
    wait: u64,
    trainer: Option<i16>,
    reference: Option<i16>,
    cadence: Option<(f32, bool)>,
    demand: Option<Demand>,
}

fn any_demand() -> impl Strategy<Value = Demand> {
    (
        any::<i16>(),
        0_u32..3,
        any::<Option<(f32, f32)>>(),
        any::<i16>(),
    )
        .prop_map(|(target, segment, cadence, max_power)| Demand {
            target: Watts(target),
            segment,
            cadence: cadence.map(|(low, high)| CadenceTarget::between(low, high)),
            max_power: Watts(max_power),
        })
}

fn any_input() -> impl Strategy<Value = AnyInput> {
    (
        0_u64..8000,
        any::<Option<i16>>(),
        any::<Option<i16>>(),
        any::<Option<(f32, bool)>>(),
        proptest::option::weighted(0.9, any_demand()),
    )
        .prop_map(|(wait, trainer, reference, cadence, demand)| AnyInput {
            wait,
            trainer,
            reference,
            cadence,
            demand,
        })
}

proptest! {
    /// Whatever is measured or asked for, the command stays within its bounds,
    /// rises by limited steps within a segment, is not repeated, and is not
    /// sent more often than allowed unless to give way.
    #[test]
    fn commands_stay_within_their_bounds(
        inputs in proptest::collection::vec(any_input(), 1..200),
    ) {
        let config = PowerMatchConfig {
            max_command: Watts(400),
            ..at_once()
        };
        let Ok(mut controller) = PowerMatch::new(config, Matching::On) else {
            return Err(TestCaseError::fail("invalid configuration"));
        };
        let mut now = 0;
        let mut told: Option<(Watts, u32, u64)> = None;
        for input in inputs {
            now += input.wait;
            let at = Instant(now);
            if let Some(watts) = input.trainer {
                controller.trainer_power(Watts(watts), at);
            }
            if let Some(watts) = input.reference {
                controller.reference_power(Watts(watts), at);
            }
            match input.cadence {
                Some((rpm, true)) => controller.reference_cadence(Rpm(rpm), at),
                Some((rpm, false)) => controller.trainer_cadence(Rpm(rpm), at),
                None => {}
            }
            let decision = obeyed(&mut controller, input.demand, at);
            let diagnostics = decision.diagnostics;
            prop_assert!(diagnostics.correction.abs() <= config.max_correction);
            prop_assert!(diagnostics.uncertainty.is_finite());
            prop_assert!((0.0..=1.0).contains(&diagnostics.easing));
            prop_assert!((0.5..1.5).contains(&diagnostics.calibration.gain));
            let Some(demand) = input.demand else {
                prop_assert!(!matches!(decision.command, Command::SetPower(_)));
                told = None;
                continue;
            };
            prop_assert_ne!(decision.command, Command::Release);
            if let Command::SetPower(command) = decision.command {
                prop_assert!((0..=400).contains(&command.0));
                if let Some((last, segment, last_at)) = told {
                    prop_assert_ne!(command, last);
                    let is_giving_way = diagnostics.easing < 1.0 && command < last;
                    if segment == demand.segment && !is_giving_way {
                        prop_assert!(command.0.abs_diff(last.0) <= 20);
                        prop_assert!(now - last_at >= 900);
                    }
                }
                told = Some((command, demand.segment, now));
            } else if let Some((_, segment, _)) = &mut told {
                *segment = demand.segment;
            }
        }
    }
}

mod following;
mod hard_cases;
