//! The real gear as the rider states it, chainring and sprocket: right, or wrong. What is learned of it then,
//! from a review of 2026-12-26, and that it says nothing of how fast the wheel can be. What that comes to in
//! watts is in `coach-session/tests/rides/stated.rs`.

use super::super::measured::{Development, Driven};
use super::learning::{Told, learned_on, on};
use super::*;

/// 34, 40, 50 and 52 teeth on a sprocket of 14, and 34 on 17.
const STATED: [f64; 5] = [4.2, 5.1, 6.0, 7.5, 7.8];

fn stated(development: f64) -> GearsConfig {
    GearsConfig {
        development,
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
/// CORE 2. Over some seconds that was taken for a harder gear: 34 teeth became 44 (5.1 m, 6.56), for good.
#[test]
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
    let mut development = Development::new(5.1);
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

/// Twenty seconds of even riding with so many watts, on a trainer that tells no speed.
fn ride_with(development: &mut Development, from: u64, watts: f64, slope: f64, wind: f64) {
    for second in from..from + 20 {
        let driven = Driven {
            at: Instant(second * 1000),
            told: None,
            turns: 85.0 / 60.0,
            watts,
            slope,
            wind,
        };
        development.is_driven(driven, &trainer());
    }
}

/// The same on a road that takes so much, with so much of it on the pedals.
fn ride(development: &mut Development, from: u64, real: f64, share: f64) {
    let (slope, wind, speed) = (12.0, 0.1, 85.0 / 60.0 * real);
    let takes = (slope + wind * speed * speed) * speed;
    ride_with(development, from, share * takes, slope, wind);
}

/// How fast the wheel can be at most is the same whatever was stated: before anybody has ridden, any bicycle's
/// hardest gear, and after that what his power says. A chainring stated too small once made every load look safe
/// that was a blow.
#[test]
fn what_was_stated_says_nothing_of_the_fastest_wheel() {
    let hardest = |development: &Development| development.metres() * development.unsure();
    // From 20 teeth on 60 to 70 on 9, and nothing.
    for said in [0.7, 4.2, 5.1, 7.5, 9.5, 16.3] {
        let mut development = Development::new(said);
        assert!(hardest(&development) > 11.99, "{said} m");
        for (n, real) in [7.5, 9.5, 5.1].into_iter().enumerate() {
            ride(&mut development, 100 * n as u64, real, 1.0);
            let found = hardest(&development);
            let of = format!("{said} m said, {real} real: {found:.1}");
            assert!(found > 1.15 * real, "{of}");
            // Nor much more than that, or a right statement would be worth nothing.
            assert!(found < 1.75 * real, "{of}");
        }
    }
}

/// Another app has had the trainer for a while, and he pushed against nothing. That his power was too little for
/// the road made the gear seem easy: it is not kept against what he shows afterwards.
#[test]
fn a_brake_that_was_away_is_forgotten() {
    for said in [5.1, 7.5] {
        let mut development = Development::new(said);
        ride(&mut development, 0, 7.5, 0.2);
        ride(&mut development, 100, 7.5, 1.0);
        let found = development.metres() * development.unsure();
        assert!(found > 1.15 * 7.5, "{said} m said: {found:.1}");
    }
}

/// Down a hill the brake takes little but what it takes by itself, and by that any gear could be the real one. What
/// was known before stays known, or every descent would cost him the load of the next start.
#[test]
fn a_descent_takes_back_nothing_that_was_known() {
    let mut development = Development::new(7.5);
    ride(&mut development, 0, 7.5, 1.0);
    let known = development.unsure();
    ride_with(&mut development, 100, 80.0, -3.0, 0.05);
    assert!(known < 1.25 && development.unsure() <= known, "{known:.2}");
}
