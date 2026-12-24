//! What an independent review found by riding many courses of noise, broken
//! meters and links that fail: each was wrong once.

use super::*;
use crate::control::campaign::RECENT;
use crate::units::MetresPerSecond;

const IMPLAUSIBLE: MatchState = MatchState::ReferenceImplausible;

/// Pedals and cadence imposed second by second, the pedals following the
/// command in some way.
struct Imposed {
    controller: PowerMatch,
    now: u64,
    told: f64,
    segment: u32,
    noise: u64,
}

impl Imposed {
    fn new(seed: u64) -> Result<Self, ConfigError> {
        Ok(Self {
            controller: PowerMatch::new(at_once(), Matching::On)?,
            now: 0,
            told: 0.0,
            segment: 0,
            noise: seed,
        })
    }

    /// Between -1 and 1.
    fn chance(&mut self) -> f64 {
        self.noise = self
            .noise
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.noise >> 33) as f64 / f64::from(1_u32 << 30) - 1.0
    }

    /// One second in which the pedals read `watts`.
    fn second(&mut self, target: i16, rpm: f32, watts: f64) -> Diagnostics {
        self.now += 1000;
        let at = Instant(self.now);
        let watts = Watts::rounded(watts.max(0.0));
        self.controller.reference_power(watts, at);
        self.controller.reference_cadence(Rpm(rpm), at);
        let demand = Some(demand(target, self.segment));
        let diagnostics = obeyed(&mut self.controller, demand, at).diagnostics;
        self.told = diagnostics.commanded.map_or(self.told, Watts::as_f64);
        diagnostics
    }

    /// Seconds in which the pedals read what the trainer was told.
    fn healthy(&mut self, target: i16, seconds: u64) {
        for _ in 0..seconds {
            self.second(target, 85.0, self.told);
        }
    }
}

fn inertia(controller: &PowerMatch) -> f64 {
    controller.learner.steady(Reading {
        command: 0.0,
        reference: 0.0,
        kinetic: -1.0,
    })
}

// Matching that must not give up

#[test]
fn healthy_meters_far_apart_are_matched_in_the_end() -> TestResult {
    for offset in [-12.0, 12.0, 15.0] {
        let mut alarms = 0.0;
        for target in [60, 100, 170] {
            for seed in 1..=60 {
                let config = PlantConfig {
                    // 8 W from one second to the next.
                    pedal_noise: 20.0 / f64::from(target),
                    ..plant(1.0, offset)
                };
                let mut ride = Ride::with_noise(config, Matching::On, seed)?;
                let seconds = ride.step_to(target).ride(900);
                let missed = seconds[899].pedals - f64::from(target);
                assert!(
                    missed.abs() < 5.0,
                    "{offset} W at {target} W, noise {seed}: {missed:.1} W off after 15 min"
                );
                alarms += share(seconds, |state| state == NOT_FOLLOWING) / 180.0;
            }
        }
        // Now and then one is taken for a trainer at its limit, but not for long.
        assert!(alarms < 0.02, "{offset} W: {alarms:.3}");
    }
    Ok(())
}

#[test]
fn a_trainer_at_its_limit_is_tried_less_and_less() -> TestResult {
    for seed in 1..=10 {
        let mut ride = Ride::warmed_up_with_noise(plant(1.0, 0.0), seed)?;
        ride.step_to(260).ride(120);
        ride.plant.limit_power(Some(Watts(235)));
        let seconds = ride.ride(1800);
        let is_up = |second: &Second| second.commanded() >= 266.0;
        let tries = seconds.windows(2).filter(|w| !is_up(&w[0]) && is_up(&w[1]));
        let tries = tries.count();
        assert!((2..=9).contains(&tries), "noise {seed}: {tries}");
        // The rider is told all along, and no try goes far.
        assert_eq!(share(&seconds[200..], |s| s == NOT_FOLLOWING), 1.0);
        assert!(seconds[200..].iter().all(|s| s.correction() < 13.0));
    }
    Ok(())
}

#[test]
fn a_try_that_shows_nothing_ends() -> TestResult {
    // Stuck, then following by half as soon as it is tried: neither a trainer at
    // its limit nor healthy pedals.
    let mut ride = Imposed::new(1)?;
    let mut tried_at = None;
    let mut ended_at = None;
    for second in 0..900 {
        let is_trying = matches!(ride.controller.following, Following::Trying { .. });
        if is_trying && tried_at.is_none() {
            tried_at = Some(second);
        }
        if !is_trying && tried_at.is_some() && ended_at.is_none() {
            ended_at = Some(second);
        }
        let follows = if tried_at.is_some() { 0.55 } else { 0.0 };
        ride.second(100, 85.0, 85.0 + follows * (ride.told - 100.0));
    }
    let took = tried_at.zip(ended_at).map(|(from, to)| to - from);
    assert!(took.is_some_and(|took| took <= 130), "{took:?}");
    Ok(())
}

#[test]
fn a_restless_rider_at_interval_power_is_held_on_target() -> TestResult {
    for target in [170, 250] {
        for seed in 1..=20 {
            let mut ride = Ride::with_noise(restless(1.0, 0.0), Matching::On, seed)?;
            let seconds = ride.step_to(target).ride(1800);
            let worst = worst_30s(&seconds[200..], f64::from(target));
            assert!(
                worst < 0.03 * f64::from(target),
                "{target} W, noise {seed}: {worst:.1} W"
            );
            assert_eq!(share(seconds, |state| state == NOT_FOLLOWING), 0.0);
        }
    }
    Ok(())
}

/// A restless rider, warmed up, by how restless they are.
fn restless_by(pedal_noise: f64, cadence_wander: f64) -> PlantConfig {
    PlantConfig {
        pedal_noise,
        cadence_wander,
        ..restless(1.0, 0.0)
    }
}

const RESTLESS: [(f64, f64); 2] = [(0.15, 3.0), (0.25, 6.0)];

#[test]
fn a_trainer_a_little_short_spoils_no_other_step() -> TestResult {
    for (noise, wander) in RESTLESS {
        for short in [5, 10] {
            let mut starts = Vec::new();
            for seed in 1..=60 {
                let config = restless_by(noise, wander);
                let mut ride = Ride::warmed_up_with_noise(config, seed)?;
                ride.step_to(250).ride(120);
                ride.plant.limit_power(Some(Watts(250 - short)));
                ride.ride(1200);
                ride.plant.limit_power(None);
                starts.push(ride.step_to(170).ride(1)[0].commanded() - 170.0);
            }
            starts.sort_by(f64::total_cmp);
            let (median, worst) = (starts[30], starts[59]);
            let label = format!("{short} W short, noise {noise}");
            assert!(median < 7.0, "{label}: {median} W too high at the median");
            assert!(worst < 21.0, "{label}: {worst} W too high at worst");
        }
    }
    Ok(())
}

#[test]
fn a_change_of_the_meters_is_still_followed_by_a_restless_rider() -> TestResult {
    for (noise, wander) in RESTLESS {
        for change in [-20.0, 10.0, 20.0] {
            let mut missed = 0;
            for seed in 1..=40 {
                let config = restless_by(noise, wander);
                let mut ride = Ride::warmed_up_with_noise(config, seed)?;
                ride.step_to(250).ride(300);
                ride.plant.set_pedal_offset(change);
                ride.config.pedal_offset = change;
                let seconds = ride.ride(900);
                missed += i32::from((seconds[899].pedals - 250.0).abs() > 8.0);
            }
            assert!(missed <= 2, "{change} W, noise {noise}: {missed} of 40");
        }
    }
    Ok(())
}

#[test]
fn meters_that_changed_in_a_pause_are_matched_in_short_intervals() -> TestResult {
    // In a step of two minutes the command hardly moves once it is held: that
    // says nothing about whether the pedals follow.
    for (noise, wander) in RESTLESS {
        for change in [-15.0, 20.0] {
            let (mut missed, mut alarms, mut steps) = (0.0, 0.0, 0.0);
            for seed in 1..=30 {
                let config = restless_by(noise, wander);
                let mut ride = Ride::warmed_up_with_noise(config, seed)?;
                ride.step_to(200).ride(300);
                ride.pause().ride(60);
                ride.plant.set_pedal_offset(change);
                ride.config.pedal_offset = change;
                for target in [200, 120].repeat(10) {
                    let seconds = ride.step_to(target).ride(120);
                    let target = f64::from(target);
                    let mean = mean(seconds[20..].iter().map(|s| s.pedals));
                    missed += f64::from(u8::from((mean - target).abs() > 0.05 * target));
                    alarms += share(seconds, |state| state == NOT_FOLLOWING);
                    steps += 1.0;
                }
            }
            let (missed, alarms) = (missed / steps, alarms / steps);
            let label = format!("{change} W, noise {noise}: {missed:.2} missed, {alarms:.3} alarm");
            assert!(missed < 0.2 && alarms < 0.02, "{label}");
        }
    }
    Ok(())
}

#[test]
fn a_new_step_starts_the_question_whether_the_pedals_follow_anew() -> TestResult {
    let mut ride = Imposed::new(1)?;
    ride.healthy(200, 120);
    for _ in 0..200 {
        // More than may be corrected without a proof.
        ride.second(200, 85.0, ride.told - 25.0);
        if ride.controller.held >= 3 {
            break;
        }
    }
    assert_eq!(ride.controller.held, 3);
    // The readings are dropped with the step, and their count with them.
    ride.segment += 1;
    ride.second(150, 85.0, ride.told - 25.0);
    assert_eq!(ride.controller.held, 0);
    Ok(())
}

#[test]
fn a_shift_of_gear_is_learned_without_alarms() -> TestResult {
    for (before, after) in [(30.0, 45.0), (30.0, 65.0), (65.0, 30.0)] {
        let mut alarms = 0.0;
        for seed in 1..=40 {
            let config = PlantConfig {
                flywheel_inertia: before,
                ..restless(1.0, 0.0)
            };
            let mut ride = Ride::with_noise(config, Matching::On, seed)?;
            ride.step_to(90).ride(600);
            ride.plant.set_flywheel_inertia(after);
            let seconds = ride.ride(900);
            let label = format!("{before} to {after} kg·m², noise {seed}");
            let worst = worst_30s(seconds, 90.0);
            assert!(worst < 4.0, "{label}: {worst:.1} W");
            alarms += share(seconds, |s| s == NOT_FOLLOWING || s == IMPLAUSIBLE) / 40.0;
            let learned = inertia(&ride.controller);
            assert!((learned - after).abs() < 8.0, "{label}: {learned:.0}");
        }
        assert!(alarms < 0.05, "{before} to {after} kg·m²: {alarms:.3}");
    }
    Ok(())
}

#[test]
fn whole_rpm_and_four_samples_a_second_are_good_enough() -> TestResult {
    for (rate, is_whole) in [(1, true), (4, false), (4, true)] {
        let mut ride = Imposed::new(rate)?;
        let rpm = |seconds: f64| {
            let wave = |period: f64| (seconds / period * core::f64::consts::TAU).sin();
            84.0 + 3.0 * (wave(23.0) + wave(37.0))
        };
        let energy = |rpm: f64| (rpm * core::f64::consts::TAU / 60.0).powi(2) / 2.0;
        for second in 0..1800 {
            for sample in 1..=rate {
                let seconds = second as f64 + sample as f64 / rate as f64;
                let speeding = 30.0 * (energy(rpm(seconds + 0.5)) - energy(rpm(seconds - 0.5)));
                let watts = ride.told + speeding + 12.0 * ride.chance();
                let shown = rpm(seconds);
                let shown = if is_whole { shown.round() } else { shown };
                let at = Instant((seconds * 1000.0) as u64);
                let controller = &mut ride.controller;
                controller.reference_power(Watts::rounded(watts), at);
                controller.reference_cadence(Rpm(shown as f32), at);
            }
            let at = Instant((second + 1) * 1000);
            let decision = obeyed(&mut ride.controller, Some(demand(90, 0)), at);
            ride.told = decision.diagnostics.commanded.map_or(0.0, Watts::as_f64);
            let label = format!("{rate} Hz, whole rpm {is_whole}, {second} s");
            assert_ne!(decision.diagnostics.state, NOT_FOLLOWING, "{label}");
            assert!(second < 200 || (ride.told - 90.0).abs() < 3.0, "{label}");
        }
        let learned = inertia(&ride.controller);
        assert!((learned - 30.0).abs() < 5.0, "{rate} Hz: {learned}");
    }
    Ok(())
}

#[test]
fn another_meters_cadence_is_no_change_of_speed() -> TestResult {
    // The trainer reads 4 rpm more than the pedals, whose cadence comes and goes.
    let mut ride = Imposed::new(1)?;
    for second in 0..900 {
        ride.now += 1000;
        let at = Instant(ride.now);
        let controller = &mut ride.controller;
        controller.reference_power(Watts::rounded(ride.told), at);
        if second % 23 < 9 {
            controller.reference_cadence(Rpm(85.0), at);
        }
        controller.trainer_cadence(Rpm(89.0), at);
        let diagnostics = obeyed(controller, Some(demand(170, 0)), at).diagnostics;
        ride.told = diagnostics.commanded.map_or(0.0, Watts::as_f64);
        let correction = diagnostics.correction;
        assert!(correction.abs() < 0.1, "{correction} W after {second} s");
    }
    Ok(())
}

// What the first rides showed

/// Trainer and pedals as on the owner's rides, under a rider whose cadence wanders.
fn as_ridden(cadence_wander: f64) -> PlantConfig {
    PlantConfig {
        cadence_wander,
        ..PlantConfig::kickr_core_2()
    }
}

/// The same, with a trainer that does not report the speed of its wheel.
fn without_speed(config: PlantConfig) -> PlantConfig {
    PlantConfig {
        development: None,
        ..config
    }
}

#[test]
fn the_wheel_measures_the_flywheel_better_than_the_cadence() -> TestResult {
    let mut noises = [0.0; 2];
    for seed in 1..=20 {
        let config = as_ridden(6.0);
        for (index, config) in [config, without_speed(config)].into_iter().enumerate() {
            let mut ride = Ride::with_noise(config, Matching::On, seed)?;
            ride.step_to(110).ride(900);
            noises[index] += ride.controller.learner.noise() / 20.0;
            if index == 0 {
                // 38 kg·m² in a gear of 7.4 m, in one of 7.5.
                let learned = inertia(&ride.controller);
                assert!((learned - 39.0).abs() < 4.0, "noise {seed}: {learned}");
            }
        }
    }
    let [wheel, cadence] = noises;
    assert!(wheel < 0.8 * cadence, "{wheel:.1} {cadence:.1}");
    Ok(())
}

#[test]
fn a_shift_of_gear_changes_nothing_for_a_wheel_that_is_measured() -> TestResult {
    let up = 1.73;
    for (has_speed, ratio) in [(true, up), (true, 1.0 / up), (false, up)] {
        let mut alarmed = 0;
        for seed in 1..=20 {
            let config = as_ridden(6.0);
            let config = if has_speed {
                config
            } else {
                without_speed(config)
            };
            let mut ride = Ride::with_noise(config, Matching::On, seed)?;
            ride.step_to(100).ride(600);
            let before = inertia(&ride.controller);
            if has_speed {
                ride.plant.shift_to(7.4 * ratio);
            } else {
                let shifted = config.flywheel_inertia * ratio * ratio;
                ride.plant.set_flywheel_inertia(shifted);
            }
            let seconds = ride.ride(600);
            let alarms = share(seconds, |s| s == NOT_FOLLOWING || s == IMPLAUSIBLE);
            alarmed += usize::from(alarms > 0.0);
            let after = inertia(&ride.controller);
            assert!(
                !has_speed || (after - before).abs() < 6.0,
                "{before} to {after}"
            );
        }
        // None of 400 other rides with the speed, all of 400 without.
        let is_right = if has_speed {
            alarmed <= 1
        } else {
            alarmed >= 18
        };
        assert!(
            is_right,
            "speed {has_speed}, by {ratio:.2}: {alarmed} of 20"
        );
    }
    Ok(())
}

#[test]
fn a_speed_from_nowhere_is_given_up_for_the_cadence() -> TestResult {
    // A trainer that reports the speed of an imagined bicycle: always the same here.
    let mut ride = Imposed::new(1)?;
    let rpm = |second: u64| {
        let wave = (second as f64 / 23.0 * core::f64::consts::TAU).sin();
        85.0 + 5.0 * wave
    };
    let energy = |rpm: f64| (rpm * core::f64::consts::TAU / 60.0).powi(2) / 2.0;
    for second in 1..600 {
        let speeding = 30.0 * (energy(rpm(second)) - energy(rpm(second - 1)));
        let at = Instant(ride.now + 1000);
        ride.controller.trainer_speed(MetresPerSecond(9.0), at);
        ride.second(100, rpm(second) as f32, ride.told + speeding);
    }
    assert_eq!(ride.controller.flywheel_by, Some(FlywheelBy::Cadence));
    let learned = inertia(&ride.controller);
    assert!((learned - 30.0).abs() < 4.0, "{learned}");
    Ok(())
}

#[test]
fn an_early_shift_of_the_meters_is_followed_in_the_end() -> TestResult {
    let mut late = 0;
    for seed in 1..=100 {
        let mut ride = Ride::with_noise(as_ridden(1.5), Matching::On, seed)?;
        ride.step_to(80).ride(150);
        // The pedals come to read 7 W less from 220 to 240 s on. In some rides that is
        // first taken for a trainer that does not follow.
        let seconds = ride.step_to(110).ride(450);
        late += usize::from(settling_time(&seconds[90..], 110.0, 4.0) > 300);
    }
    // 6 % of 400 other rides.
    assert!(late <= 12, "{late} of 100 later than 5 min");
    Ok(())
}

#[test]
fn a_short_coast_takes_no_load_off() -> TestResult {
    for phase in 0..10 {
        let mut ride = Ride::new(as_ridden(0.0), Matching::On)?;
        ride.step_to(110).ride(60);
        let before = ride.last().commanded();
        ride.plant.advance(Instant(60_000 + 100 * phase));
        ride.plant.coast(Duration::from_millis(900));
        let seconds = ride.ride(10);
        let least = seconds.iter().map(Second::commanded).fold(1e3, f64::min);
        assert!(least > before - 5.0, "{before} to {least}, phase {phase}");
    }
    Ok(())
}

#[test]
fn legs_that_do_slow_down_are_relieved() -> TestResult {
    // The trainer agrees, or it says nothing and a second turn does.
    for (trainer, after) in [(Some(38.0), 1), (Some(90.0), 2), (None, 2)] {
        let mut ride = Imposed::new(1)?;
        ride.healthy(200, 30);
        let mut told = Vec::new();
        for _ in 0..3 {
            let at = Instant(ride.now + 1000);
            if let Some(rpm) = trainer {
                ride.controller.trainer_cadence(Rpm(rpm), at);
            }
            ride.second(200, 40.0, ride.told);
            told.push(ride.told);
        }
        let first = told.iter().position(|&watts| watts < 150.0);
        assert_eq!(first, Some(after - 1), "trainer {trainer:?}: {told:?}");
    }
    Ok(())
}

#[test]
fn a_slow_first_turn_after_a_pause_is_met_with_a_light_load() -> TestResult {
    let mut ride = Imposed::new(1)?;
    ride.healthy(200, 30);
    // Not a word from the pedals for 20 s, and their last cadence was a good one.
    for _ in 0..20 {
        ride.now += 1000;
        ride.controller.update(None, Instant(ride.now));
    }
    ride.second(200, 18.0, 20.0);
    assert!(ride.told < 30.0, "{}", ride.told);
    Ok(())
}

#[test]
fn a_trainer_that_stands_still_ends_the_load_before_the_pedals_do() -> TestResult {
    let until_relief = |config: PlantConfig| -> Result<usize, ConfigError> {
        let mut ride = Ride::new(config, Matching::On)?;
        ride.step_to(110).ride(60);
        ride.plant.coast(Duration::from_secs(20));
        let seconds = ride.ride(10);
        Ok(seconds
            .iter()
            .position(|s| s.commanded() < 1.0)
            .unwrap_or(99))
    };
    let silent = PlantConfig {
        trainer_cadence: false,
        ..as_ridden(0.0)
    };
    let (with, without) = (until_relief(as_ridden(0.0))?, until_relief(silent)?);
    assert!(with <= 2 && without >= with + 2, "{with} s, {without} s");
    Ok(())
}

#[test]
fn a_trainers_zero_is_no_stop_if_it_never_counted_or_the_pedals_push() -> TestResult {
    for has_counted in [false, true] {
        let mut ride = Imposed::new(1)?;
        for second in 0..60 {
            let counts = has_counted && second < 30;
            let at = Instant(ride.now + 1000);
            let rpm = if counts { 85.0 } else { 0.0 };
            ride.controller.trainer_cadence(Rpm(rpm), at);
            ride.second(100, 85.0, ride.told.max(50.0));
            assert!(ride.told > 90.0, "{has_counted}, {second} s: {}", ride.told);
        }
    }
    // Legs that turn without pushing, on a trainer that always says zero.
    let mut ride = Imposed::new(1)?;
    ride.healthy(100, 30);
    for second in 0..5 {
        let at = Instant(ride.now + 1000);
        ride.controller.trainer_cadence(Rpm(0.0), at);
        ride.second(100, 85.0, 10.0);
        assert!(ride.told > 80.0, "{second} s: {}", ride.told);
    }
    Ok(())
}

// Meters that are broken, riders that coast

#[test]
fn a_meter_that_drops_out_now_and_then_is_reported() -> TestResult {
    // One pedal lost or not, and a zero every so many seconds.
    for (share, every) in [(0.5, 3), (0.5, 4), (0.5, 5), (0.5, 8), (0.5, 20), (1.0, 4)] {
        let mut ride = Imposed::new(3)?;
        ride.healthy(170, 120);
        for second in 0..300 {
            let is_zero = second % every == 0;
            let watts = if is_zero { 0.0 } else { share * ride.told };
            let diagnostics = ride.second(170, 85.0, watts);
            let label = format!("{share} of the power, a zero in {every}, {second} s");
            assert!(second < 45 || diagnostics.state == IMPLAUSIBLE, "{label}");
            assert!(diagnostics.correction.abs() < 3.0, "{label}");
        }
        // And followed again once it is well.
        ride.healthy(170, 60);
        let state = ride.second(170, 85.0, ride.told).state;
        assert_eq!(state, MatchState::Tracking);
    }
    Ok(())
}

#[test]
fn a_moment_of_coasting_has_its_own_name() -> TestResult {
    let mut ride = Imposed::new(1)?;
    ride.healthy(100, 60);
    let states: Vec<_> = (0..12)
        .map(|second| {
            let watts = if second < 2 { 0.0 } else { ride.told };
            ride.second(100, 85.0, watts).state
        })
        .collect();
    assert!(states.contains(&MatchState::Frozen(FreezeReason::Interrupted)));
    assert_eq!(states[11], MatchState::Tracking);
    Ok(())
}

#[test]
fn coasting_before_the_target_was_ever_met_loses_nothing() -> TestResult {
    // As on the first real ride: a few seconds of riding learned from, then a
    // stop during which the pedals hold their cadence.
    for coasting in 1..=4 {
        let mut ride = Imposed::new(1)?;
        for _ in 0..24 {
            ride.second(76, 85.0, ride.told + 8.0);
        }
        let reads = |ride: &Imposed| {
            let calibration = ride.controller.learner.estimate();
            calibration.reference_for(76.0) - 76.0
        };
        let before = reads(&ride);
        assert!(before > 4.0, "{before}");
        assert!(ride.controller.campaign.recent().is_none(), "{RECENT}");
        for _ in 0..coasting {
            ride.second(76, 85.0, 0.0);
        }
        for _ in 0..12 {
            ride.second(76, 85.0, ride.told + 8.0);
            let now = reads(&ride);
            assert!(now > before - 0.5, "{coasting} s: {now} after {before}");
        }
    }
    Ok(())
}

#[test]
fn coasting_at_the_end_of_an_interval_is_no_alarm_in_the_recovery() -> TestResult {
    for phase in 0..5 {
        for coasting in 2..=4 {
            let mut ride = Imposed::new(7)?;
            ride.healthy(270, 120 + phase);
            for _ in 0..coasting {
                ride.second(270, 85.0, 0.0);
            }
            ride.segment += 1;
            for second in 0..120 {
                let state = ride.second(95, 85.0, ride.told).state;
                assert_ne!(
                    state, NOT_FOLLOWING,
                    "{coasting} s of coasting, phase {phase}: after {second} s"
                );
            }
        }
    }
    Ok(())
}

// Commands that do not arrive

/// What becomes of a command.
#[derive(Debug, Clone, Copy)]
enum Fate {
    Taken,
    Failed,
    /// The link is stuck: no answer yet.
    Pending,
    /// Carried out, but nothing is heard of it.
    Unheard,
    /// Carried out, but counted as failed.
    WronglyFailed,
}

/// A rider who nearly stopped at 270 W; the load is on its way back at 52 rpm.
fn on_the_way_back() -> Result<Imposed, ConfigError> {
    let mut ride = Imposed::new(1)?;
    ride.healthy(270, 60);
    for rpm in [40.0, 25.0, 15.0, 51.0, 52.0] {
        ride.second(270, rpm, ride.told);
    }
    assert!((40.0..90.0).contains(&ride.told), "{}", ride.told);
    Ok(ride)
}

#[test]
fn the_load_does_not_jump_after_commands_that_failed() -> TestResult {
    for fate in [Fate::Failed, Fate::Pending] {
        for lost in 1..=10 {
            let mut ride = on_the_way_back()?;
            let mut held = ride.told;
            for second in 0..lost + 20 {
                ride.now += 1000;
                let at = Instant(ride.now);
                ride.controller.reference_power(Watts::rounded(held), at);
                ride.controller.reference_cadence(Rpm(52.0), at);
                let decision = ride.controller.update(Some(demand(270, 0)), at);
                let is_lost = second < lost;
                match (decision.command, fate) {
                    (Command::SetPower(_), Fate::Failed) if is_lost => {
                        ride.controller.forget_command();
                    }
                    (Command::SetPower(watts), _) if !is_lost => {
                        let step = watts.as_f64() - held;
                        assert!(step <= 20.0, "{lost} {fate:?}: {step} W at once");
                        held = watts.as_f64();
                        ride.controller.command_taken(watts);
                    }
                    // The link comes back, and with it the last command.
                    (Command::Hold, Fate::Pending) if second == lost => {
                        let watts = decision.diagnostics.commanded.unwrap_or_default();
                        let step = watts.as_f64() - held;
                        assert!(step <= 20.0, "{lost} {fate:?}: {step} W at once");
                        held = watts.as_f64();
                        ride.controller.command_taken(watts);
                    }
                    _ => {}
                }
            }
            assert!(held > 250.0, "{lost} {fate:?}: only {held} W in the end");
        }
    }
    Ok(())
}

#[test]
fn an_answer_to_an_earlier_command_proves_nothing_about_the_last() -> TestResult {
    // 270 W, then relief to 24 W. The answer to a command between the two comes
    // late: the trainer may hold less by now.
    let mut ride = Imposed::new(1)?;
    ride.healthy(270, 60);
    let mut second = |rpm: f32| {
        ride.now += 1000;
        let at = Instant(ride.now);
        ride.controller.reference_cadence(Rpm(rpm), at);
        let decision = ride.controller.update(Some(demand(270, 0)), at);
        decision.diagnostics.commanded.unwrap_or_default()
    };
    let (first, last) = (second(40.0), second(15.0));
    assert!(first.0 > 150 && last.0 < 30, "{first:?} {last:?}");
    ride.controller.command_taken(first);
    ride.now += 1000;
    let at = Instant(ride.now);
    ride.controller.reference_cadence(Rpm(60.0), at);
    let decision = ride.controller.update(Some(demand(270, 0)), at);
    let next = decision.diagnostics.commanded.unwrap_or_default();
    assert!(next.0 - last.0 <= 20, "{last:?} to {next:?}");
    Ok(())
}

#[test]
fn a_lost_trainer_teaches_nothing_and_is_loaded_anew() -> TestResult {
    for target in [45, 200] {
        let mut ride = Ride::warmed_up(plant(1.05, 0.0))?;
        ride.step_to(target).ride(60);
        let before = ride.last().decision.diagnostics.calibration;
        ride.controller.set_trainer_lost(true);
        // Whatever the pedals read then, it is no answer to a command.
        ride.plant.limit_power(Some(Watts(target - 20)));
        let gone = ride.ride(120);
        assert!(gone.iter().all(|s| s.commanded() <= 50.0));
        assert_eq!(gone[119].decision.diagnostics.calibration, before);
        ride.plant.limit_power(None);
        ride.controller.set_trainer_lost(false);
        let back = ride.ride(20);
        assert!(back[0].commanded() <= 50.0);
        let rises = |pair: &[Second]| pair[1].commanded() - pair[0].commanded();
        assert!(back.windows(2).all(|pair| rises(pair) <= 41.0));
        assert!((back[19].pedals - f64::from(target)).abs() < 4.0);
    }
    Ok(())
}

/// The load is on its way back when the workout goes on to `target`, at `rpm`.
/// What was held before, and what is asked for in the next seconds.
fn new_step_on_the_way_back(target: i16, rpm: f32) -> Result<(f64, Vec<f64>), ConfigError> {
    let mut ride = on_the_way_back()?;
    let held = ride.told;
    ride.segment += 1;
    let told = (0..40).map(|_| {
        ride.second(target, rpm, ride.told);
        ride.told
    });
    Ok((held, told.collect()))
}

#[test]
fn a_new_step_is_no_way_around_the_growth() -> TestResult {
    for (target, planned) in [(270, 0.0), (300, 30.0), (200, 0.0), (100, 0.0)] {
        let (held, told) = new_step_on_the_way_back(target, 55.0)?;
        let label = format!("{held} W, then a step of {target}: {told:?}");
        // What the workout adds may come at once, the rest climbs as before.
        assert!(told[0] - held <= planned + 20.0, "{label}");
        assert!(told.windows(2).all(|w| w[1] - w[0] <= 20.0), "{label}");
        assert!((told[39] - f64::from(target)).abs() <= 1.0, "{label}");
    }
    // A step down that is below what is held is given at once.
    let (held, told) = new_step_on_the_way_back(40, 55.0)?;
    assert!(told[0] <= held.min(40.0), "{held} {told:?}");
    Ok(())
}

#[test]
fn a_new_step_at_a_slow_cadence_adds_its_eased_share() -> TestResult {
    let mut ride = Imposed::new(1)?;
    ride.healthy(100, 60);
    ride.second(100, 5.0, ride.told);
    ride.second(100, 5.0, ride.told);
    let held = ride.told;
    assert!(held < 5.0, "{held}");
    // At 40 rpm the load is eased to 0.64 of the target: of the 170 W planned
    // 109 come at once, and the rest of what is missing climbs.
    ride.segment += 1;
    ride.second(270, 40.0, ride.told);
    let rise = ride.told - held;
    assert!((100.0..=110.0).contains(&rise), "{rise}");
    Ok(())
}

#[test]
fn a_new_step_right_after_a_start_does_not_hurry_it() -> TestResult {
    let mut controller = PowerMatch::new(PowerMatchConfig::default(), Matching::Off)?;
    let mut last = 0.0;
    for second in 0..20 {
        let at = Instant(second * 1000);
        controller.reference_cadence(Rpm(70.0), at);
        // The rider skips a step two seconds after the start.
        let step = if second < 2 {
            demand(95, 0)
        } else {
            demand(270, 1)
        };
        let told = obeyed(&mut controller, Some(step), at)
            .diagnostics
            .commanded
            .map_or(0.0, Watts::as_f64);
        assert!(told - last <= 55.0, "{last} to {told} W after {second} s");
        last = told;
    }
    assert_eq!(last, 270.0);
    Ok(())
}

#[test]
fn a_new_step_from_a_load_that_is_there_comes_at_once() -> TestResult {
    for (from, to) in [(95, 270), (270, 95), (150, 160)] {
        let mut ride = Imposed::new(1)?;
        ride.healthy(from, 60);
        ride.segment += 1;
        ride.second(to, 85.0, ride.told);
        assert!((ride.told - f64::from(to)).abs() <= 1.0, "{}", ride.told);
    }
    Ok(())
}

#[test]
fn a_new_step_whose_command_failed_is_still_given_in_full() -> TestResult {
    let mut ride = Imposed::new(1)?;
    ride.healthy(95, 60);
    ride.segment += 1;
    ride.now += 1000;
    for _ in 0..2 {
        ride.now += 1000;
        let at = Instant(ride.now);
        let demand = Some(demand(270, ride.segment));
        ride.controller.reference_cadence(Rpm(85.0), at);
        let command = ride.controller.update(demand, at).command;
        assert_eq!(command, Command::SetPower(Watts(270)));
        ride.controller.forget_command();
    }
    Ok(())
}

#[test]
fn a_new_step_adds_no_jump_of_its_own() -> TestResult {
    // Readings as wrong as healthy meters can be, changing all the time; a step
    // of the workout often right after something was learned or dropped.
    for seed in 1..=60 {
        let mut ride = Imposed::new(seed)?;
        let (mut target, mut bias) = (200, 0.0);
        ride.healthy(target, 1);
        for second in 1..2400 {
            let (told, asked) = (ride.told, target);
            if second % 47 == 0 {
                target = (190.0 + 150.0 * ride.chance()) as i16;
                ride.segment += 1;
            } else if second % 41 == 0 {
                // The same power, in another step.
                ride.segment += 1;
            }
            if second % 90 == 0 {
                bias = ride.chance();
            }
            let watts = ride.told * (1.0 + 0.11 * bias) + 11.0 * bias;
            ride.second(target, 85.0, watts);
            let planned = f64::from((target - asked).max(0));
            let step = ride.told - told;
            assert!(
                step <= planned + 21.0,
                "noise {seed}, {second} s: {step} W, planned {planned}"
            );
        }
    }
    Ok(())
}

fn any_fate() -> impl Strategy<Value = Fate> {
    prop_oneof![
        2 => Just(Fate::Taken),
        1 => Just(Fate::Failed),
        1 => Just(Fate::Pending),
        1 => Just(Fate::Unheard),
        1 => Just(Fate::WronglyFailed),
    ]
}

proptest! {
    /// Whatever becomes of the commands, and whatever the legs do, what reaches
    /// the trainer within a step never leaps.
    #[test]
    fn nothing_that_arrives_is_a_leap(
        is_growing in any::<bool>(),
        seconds in proptest::collection::vec((any_fate(), 20.0_f32..100.0), 1..200),
    ) {
        // A start grows faster: to 270 W in 5 s. Without one only the first
        // command is free.
        let (config, limit) = if is_growing {
            (PowerMatchConfig::default(), 1.25 * 270.0 / 5.0 + 1.0)
        } else {
            (at_once(), 21.0)
        };
        let Ok(mut controller) = PowerMatch::new(config, Matching::On) else {
            return Err(TestCaseError::fail("invalid configuration"));
        };
        let mut held: Option<f64> = is_growing.then_some(0.0);
        let mut waiting = None;
        for (index, (fate, rpm)) in seconds.into_iter().enumerate() {
            let at = Instant(1000 * (index as u64 + 1));
            controller.reference_cadence(Rpm(rpm), at);
            if let Command::SetPower(watts) = controller.update(Some(demand(270, 0)), at).command {
                waiting = Some(watts);
            }
            match (fate, waiting) {
                (Fate::Taken | Fate::Unheard | Fate::WronglyFailed, Some(watts)) => {
                    let watts = watts.as_f64();
                    if let Some(held) = held {
                        prop_assert!(watts - held <= limit, "{held} to {watts} at {index} s");
                    }
                    held = Some(watts);
                    match fate {
                        Fate::Taken => controller.command_taken(Watts::rounded(watts)),
                        Fate::WronglyFailed => controller.forget_command(),
                        _ => {}
                    }
                    waiting = None;
                }
                (Fate::Failed, Some(_)) => {
                    controller.forget_command();
                    waiting = None;
                }
                _ => {}
            }
        }
    }
}
