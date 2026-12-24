//! Whether the pedals follow what the trainer is told: judged neither too soon nor too
//! late, and only by what belongs together.

use super::hard_cases::{Imposed, as_ridden, restless_by};
use super::*;

/// Seconds within which a trainer 10 W short is told of in nine rides of ten. (Of 500
/// others half within 93 s, nine of ten within 133 s.)
const LATE: u32 = 140;

fn is_alarm(second: &Second) -> bool {
    matches!(
        second.state(),
        NOT_FOLLOWING | MatchState::ReferenceImplausible
    )
}

/// What interrupts a judgement.
#[derive(Debug, Clone, Copy)]
enum By {
    Step,
    Pause,
    Loss,
}

impl Imposed {
    fn pause(&mut self, seconds: u64) {
        for _ in 0..seconds {
            self.now += 1000;
            self.controller.update(None, Instant(self.now));
        }
    }

    /// Seconds in which the pedals read `reads` of what the trainer was told, and
    /// scatter by 8 W. Returns the share of them with an alarm, and the largest
    /// correction.
    fn scattered(&mut self, target: i16, seconds: u32, reads: impl Fn(f64) -> f64) -> (f64, f64) {
        let (mut alarms, mut most) = (0.0, 0.0_f64);
        for _ in 0..seconds {
            let watts = reads(self.told) + 14.0 * self.chance();
            let state = self.second(target, 85.0, watts);
            alarms += f64::from(u8::from(state.state == NOT_FOLLOWING)) / f64::from(seconds);
            most = most.max(state.correction.abs());
        }
        (alarms, most)
    }
}

// The rates in brackets are those of 400 other rides, or of 60 to 300 where it says so.

#[test]
fn meters_that_differ_or_drift_apart_are_no_alarm() -> TestResult {
    // As on the first rides: the pedals read 7 W more than later, for some minutes or
    // for good, and the rider stays at one power.
    for (ends, wander) in [(240, 1.5), (240, 6.0), (100_000, 1.5), (100_000, 6.0)] {
        let config = PlantConfig {
            early_shift_ends: Duration::from_secs(ends),
            ..as_ridden(wander)
        };
        let mut alarmed = 0;
        for seed in 1..=60 {
            let mut ride = Ride::with_noise(config, Matching::On, seed)?;
            ride.step_to(80).ride(155);
            ride.step_to(110).ride(460);
            alarmed += usize::from(ride.log.iter().any(is_alarm));
        }
        // (1.2 % at most; 43 % when a slope was asked for.)
        assert!(
            alarmed <= 3,
            "until {ends} s, {wander} rpm: {alarmed} of 60"
        );
    }
    Ok(())
}

#[test]
fn a_correction_given_back_for_nothing_is_no_alarm() -> TestResult {
    // Steps of three minutes, after the pedals came to read 7 W less. The correction is
    // held now and then and given back, by a guess that is wrong. The rider hears of it
    // only if it is sure.
    for wander in [1.5, 6.0] {
        let (mut given_back, mut alarmed) = (0, 0);
        for seed in 1..=100 {
            let mut ride = Ride::with_noise(as_ridden(wander), Matching::On, seed)?;
            let mut is_given_back = false;
            for (target, seconds) in [(100, 300), (200, 180), (100, 180), (200, 180), (100, 180)] {
                ride.step_to(target);
                for _ in 0..seconds {
                    ride.ride(1);
                    is_given_back |= ride.controller.following != Following::Yes;
                }
            }
            given_back += usize::from(is_given_back);
            alarmed += usize::from(ride.log.iter().any(is_alarm));
        }
        let label = format!("{wander} rpm: {given_back} given back, {alarmed} alarms");
        // (1 % at most; 6 to 12 % when each one given back was told.)
        assert!(alarmed <= 3 && given_back > alarmed, "{label}");
    }
    Ok(())
}

#[test]
fn the_alarm_is_raised_by_the_odds_or_by_what_no_meter_does() -> TestResult {
    let (mut by_odds, mut in_silence_first, mut late) = (0, 0, 0);
    for seed in 1..=60 {
        // 10 W short, a little more than the scatter hides.
        let mut ride = Imposed::new(seed)?;
        ride.scattered(200, 120, |told| told);
        let mut was_silent = false;
        let raised = (0..600).find_map(|second| {
            ride.scattered(200, 1, |told| told.min(190.0));
            was_silent |=
                ride.controller.following != Following::Yes && ride.controller.alarm.is_none();
            ride.controller.alarm.map(|alarm| (second, alarm))
        });
        by_odds += usize::from(raised.is_some_and(|(_, alarm)| alarm == Alarm::Odds));
        in_silence_first += usize::from(was_silent);
        late += usize::from(raised.is_none_or(|(second, _)| second > LATE));
        // Pedals that have come off.
        let mut ride = Imposed::new(seed)?;
        ride.scattered(200, 120, |told| told);
        ride.scattered(200, 30, |told| told - 90.0);
        assert_eq!(ride.controller.alarm, Some(Alarm::FarOff), "noise {seed}");
    }
    assert!(
        by_odds == 60 && in_silence_first >= 1,
        "{by_odds}, {in_silence_first}"
    );
    assert!(late <= 12, "{late} of 60 later than {LATE} s");
    Ok(())
}

#[test]
fn pedals_that_are_stuck_are_noticed() -> TestResult {
    for stuck_at in [190.0, 210.0] {
        for seed in 1..=40 {
            let mut ride = Imposed::new(seed)?;
            ride.scattered(200, 120, |told| told);
            ride.scattered(200, 120, |_| stuck_at);
            let (alarms, most) = ride.scattered(200, 480, |_| stuck_at);
            // (65 % of the time at least, and 26 W at most, of 60.)
            assert!(alarms > 0.5, "{stuck_at} W, noise {seed}: {alarms:.2}");
            assert!(most < 30.0, "{stuck_at} W, noise {seed}: {most:.0} W");
        }
    }
    Ok(())
}

#[test]
fn a_trainer_at_its_floor_is_noticed() -> TestResult {
    let mut noticed = 0;
    for seed in 1..=40 {
        let mut ride = Imposed::new(seed)?;
        ride.scattered(150, 120, |told| told);
        ride.segment += 1;
        let (_, most) = ride.scattered(80, 300, |told| told.max(90.0));
        noticed += usize::from(ride.controller.following != Following::Yes);
        assert!(most < 30.0, "noise {seed}: {most:.0} W");
        // The interval after it is as right as the one before.
        ride.segment += 1;
        ride.scattered(150, 1, |told| told);
        assert!(
            (ride.told - 150.0).abs() < 8.0,
            "noise {seed}: {}",
            ride.told
        );
    }
    assert!(noticed >= 32, "{noticed} of 40");
    Ok(())
}

#[test]
fn a_trainer_that_follows_by_half_is_matched_or_reported() -> TestResult {
    let mut neither = 0;
    for seed in 1..=40 {
        let mut ride = Imposed::new(seed)?;
        let half = |told: f64| 190.0 + (told - 200.0) / 2.0;
        ride.scattered(200, 120, |told| told);
        let (_, most) = ride.scattered(200, 600, half);
        let is_matched = (half(ride.told) - 200.0).abs() < 5.0;
        neither += usize::from(!is_matched && ride.controller.following == Following::Yes);
        assert!(most < 30.0, "noise {seed}: {most:.0} W");
    }
    assert!(neither <= 4, "{neither} of 40");
    Ok(())
}

#[test]
fn a_judgement_that_is_interrupted_starts_afresh() -> TestResult {
    for by in [By::Step, By::Pause, By::Loss] {
        for seconds in [25, 45] {
            for seed in 1..=20 {
                let label = format!("{by:?} after {seconds} s, noise {seed}");
                let mut ride = Ride::warmed_up_with_noise(as_ridden(1.5), seed)?;
                ride.step_to(200).ride(200);
                ride.plant.limit_power(Some(Watts(190)));
                ride.ride(seconds);
                // The trainer is able again when the ride goes on.
                match by {
                    By::Step => {
                        ride.plant.limit_power(None);
                        ride.step_to(150);
                    }
                    By::Pause => {
                        let demand = ride.demand.take();
                        ride.ride(20);
                        ride.plant.limit_power(None);
                        ride.demand = demand;
                    }
                    By::Loss => {
                        ride.controller.set_trainer_lost(true);
                        ride.ride(20);
                        ride.plant.limit_power(None);
                        ride.controller.set_trainer_lost(false);
                    }
                }
                let target = if matches!(by, By::Step) { 150.0 } else { 200.0 };
                let after = ride.ride(150);
                assert!(!after.iter().any(is_alarm), "{label}");
                let off = mean(after[20..50].iter().map(|s| s.pedals)) - target;
                assert!(off.abs() < 4.0, "{label}: {off:.1} W off");
            }
        }
    }
    Ok(())
}

#[test]
fn readings_from_before_an_interruption_are_not_judged_with_those_after() -> TestResult {
    // The trainer falls short and the command goes up. In the interruption it becomes
    // able again and the pedals are zeroed: they read less, for a command that is higher.
    // Together that looks like pedals that do not follow.
    for by in [By::Step, By::Pause, By::Loss] {
        let (mut alarmed, mut rides) = (0, 0);
        for seed in 1..=100 {
            let mut ride = Imposed::new(seed)?;
            ride.scattered(200, 120, |told| told);
            let (known, _) = ride.scattered(200, 90, |told| told.min(192.0));
            if known > 0.0 {
                continue;
            }
            match by {
                // To a power at which it is able, and back.
                By::Step => {
                    ride.segment += 1;
                    ride.scattered(120, 20, |told| told - 20.0);
                    ride.segment += 1;
                }
                By::Pause => ride.pause(20),
                By::Loss => {
                    ride.controller.set_trainer_lost(true);
                    ride.scattered(200, 20, |_| 60.0);
                    ride.controller.set_trainer_lost(false);
                }
            }
            let (alarms, _) = ride.scattered(200, 120, |told| told - 20.0);
            alarmed += usize::from(alarms > 0.0);
            rides += 1;
        }
        // (12 % of 190, as after any sudden change of 20 W; 42 % together with the
        // readings from before a loss.)
        assert!(alarmed * 4 <= rides, "{by:?}: {alarmed} of {rides}");
    }
    Ok(())
}

#[test]
fn short_intervals_at_a_limit_do_not_add_up_to_more_than_a_hold_or_two() -> TestResult {
    // Eight times the trainer falls short, then it is able. A trainer 5 W short is not
    // found out within one such interval, and the next then starts some 20 W too high:
    // known, and as it was before.
    for (noise, wander) in [(0.08, 0.0), (0.15, 3.0)] {
        for (short, seconds, usual) in [(10, 75, 4.0), (10, 240, 4.0), (5, 75, 25.0)] {
            let mut starts = Vec::new();
            for seed in 1..=20 {
                let mut ride = Ride::warmed_up_with_noise(restless_by(noise, wander), seed)?;
                for _ in 0..8 {
                    ride.plant.limit_power(Some(Watts(200 - short)));
                    ride.step_to(200).ride(seconds);
                    ride.plant.limit_power(None);
                    ride.step_to(100).ride(seconds);
                }
                starts.push(ride.step_to(200).ride(1)[0].commanded() - 200.0);
            }
            starts.sort_by(f64::total_cmp);
            let label = format!("{short} W short for {seconds} s, noise {noise}: {starts:.0?}");
            assert!(starts[10] < usual && starts[19] < 28.0, "{label}");
        }
    }
    Ok(())
}

#[test]
fn noise_does_not_wind_the_correction_up_at_a_limit() -> TestResult {
    // From a cold start, so that the target was never met, with twice the scatter.
    let mut wound_up = 0;
    for seed in 1..=40 {
        let mut ride = Imposed::new(seed)?;
        let mut most = 0.0_f64;
        for _ in 0..1800 {
            let watts = ride.told.min(250.0) + 28.0 * ride.chance();
            most = most.max(ride.second(260, 85.0, watts).correction.abs());
        }
        wound_up += usize::from(most > 25.0);
    }
    // (1 % in an hour; 84 % without a hold from the start.)
    assert!(wound_up <= 4, "{wound_up} of 40");
    Ok(())
}
