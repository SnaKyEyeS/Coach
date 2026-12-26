//! The real gear as the rider states it, chainring and sprocket: right, or wrong. What is learned of it then,
//! from a review of 2026-12-26. That a wrong one can be a blow is in `coach-session/tests/rides/stated.rs`.

use super::super::measured::{Development, Driven};
use super::learning::{Told, learned_on, on};
use super::*;

/// 34, 40, 50 and 52 teeth on a sprocket of 14, and 34 on 17.
const STATED: [f64; 5] = [4.2, 5.1, 6.0, 7.5, 7.8];

fn stated(development: f64) -> GearsConfig {
    GearsConfig {
        development,
        is_development_known: true,
        ..GearsConfig::default()
    }
}

/// Said right, it stays so on every trainer that tells its speed, uphill, on the level and down a hill where
/// nothing could teach it.
#[test]
fn a_gear_that_was_stated_right_stays_so() {
    for development in STATED {
        for flywheel in [5.0, 10.0, 20.0, 62.0] {
            for slope in [-4.0, 0.0, 4.0] {
                let plant = on(development, flywheel, 1.0);
                let found = learned_on(slope, stated(development), plant, Told::Times(1.0), 180);
                assert!(
                    found
                        .iter()
                        .all(|now| (now / development - 1.0).abs() < 0.05),
                    "{development} m, {flywheel} kg, {slope} %: {found:.2?}"
                );
            }
        }
    }
}

/// Said wrong, a trainer that tells its speed puts it right within half a minute or so of even riding, if the road
/// brakes: as soon as if nothing had been said.
#[test]
fn a_gear_that_was_stated_wrong_is_put_right() {
    // Said and real: 34 for 50 teeth, 50 for 34, 52 for 40; a sprocket of 14 said, and 11 or 17 real.
    for (said, real) in [
        (5.1, 7.5),
        (7.5, 5.1),
        (7.8, 6.0),
        (7.5, 9.545),
        (7.5, 6.176),
    ] {
        for flywheel in [5.0, 20.0, 62.0] {
            for slope in [0.0, 4.0] {
                let plant = on(real, flywheel, 1.0);
                let found = learned_on(slope, stated(said), plant, Told::Times(1.0), 120);
                let is_off = |now: &f64| (now / real - 1.0).abs() > 0.05;
                let after = found.iter().rposition(is_off).map_or(0, |last| last + 2);
                assert!(
                    after <= 60,
                    "{said} m said, {real} real, {flywheel} kg, {slope} %: {after} s, {found:.1?}"
                );
            }
        }
    }
}

/// Where the trainer tells no speed his power is all that speaks against what he has said. Down a hill it is what
/// the brake takes by itself, which nobody told it to: 40 to 90 W in the simulation, and as much on a KICKR
/// CORE 2. Over some seconds that is taken for a harder gear. It is a fault of the learning and the same where
/// nothing was said; but there a right statement was at stake.
#[test]
#[ignore = "open: 34 teeth, stated right, become 44 (5.1 m, 6.56) for good on a trainer that tells no speed"]
fn what_a_brake_takes_by_itself_is_no_harder_gear() {
    // Turns in a minute, his watts, and the road that the brake had: the end of a descent in a ride over
    // hills.
    let descent = [
        (91.3, 92.0),
        (91.4, 68.0),
        (91.6, 65.0),
        (91.6, 34.0),
        (91.4, 41.0),
        (90.9, 17.0),
        (89.8, 16.0),
        (88.8, 24.0),
        (87.8, 53.0),
        (86.5, 99.0),
        (85.7, 107.0),
        (86.1, 92.0),
        (86.9, 60.0),
        (87.6, 76.0),
        (87.9, 76.0),
    ]
    .map(|(rpm, watts)| (rpm, watts, -36.4));
    let then = [
        (87.8, 74.0, -7.0),
        (88.0, 85.0, 4.0),
        (88.0, 115.0, 10.7),
        (88.0, 162.0, 17.3),
        (88.0, 239.0, 24.0),
        (87.6, 288.0, 30.7),
    ];
    let mut development = Development::new(5.1, true);
    for (second, (rpm, watts, slope)) in (1..).zip(descent.into_iter().chain(then)) {
        let driven = Driven {
            at: Instant(second * 1000),
            told: None,
            turns: rpm / 60.0,
            watts,
            slope,
            wind: 0.03,
        };
        development.is_driven(driven, &trainer());
        assert_eq!(development.metres(), 5.1, "second {second}");
    }
}
