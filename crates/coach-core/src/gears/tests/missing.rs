//! Readings of the trainer's speed that are missing: found by the second reviewer of 2026-12-26 in the
//! load's second round (`37c1950`).

use super::super::measured::{Development, Driven};
use super::*;

/// Turns in a minute, his watts, and the slope that the brake had, in newtons.
type Second = (f64, f64, f64);

/// What the real gear is taken for at the end, with a trainer that tells every speed but those of these
/// seconds.
fn learned(ride: &[Second], missing: core::ops::Range<usize>) -> f64 {
    let mut development = Development::new(7.5, true);
    for (second, &(rpm, watts, slope)) in ride.iter().enumerate() {
        let turns = rpm / 60.0;
        let driven = Driven {
            at: Instant(1000 * (second as u64 + 1)),
            told: (!missing.contains(&second)).then_some(7.5 * turns),
            turns,
            watts,
            slope,
            wind: 0.005,
        };
        development.is_driven(driven, &trainer());
    }
    development.metres()
}

/// Down a hill against the friction of the trainer alone, and into a climb. The gear is known, the trainer
/// tells its speed, and four readings of it are missing: then his power alone decides, and in a ride it was
/// 9.09 m for 7.5, for three minutes. In rides over hills with a gap of two seconds every half a minute it is off by more
/// than 5 % in one of ten (never on `b4a942b`).
#[test]
fn a_missing_speed_teaches_no_harder_gear() {
    let ride = [
        (81.0, 95.0, -9.0),
        (80.0, 50.0, -9.0),
        (80.0, 99.0, -9.0),
        (80.0, 86.0, -9.0),
        (80.0, 97.0, -9.0),
        (80.0, 72.0, -9.0),
        (80.0, 105.0, -9.0),
        (80.0, 105.0, -9.0),
        (81.0, 141.0, -9.0),
        (81.0, 84.0, -6.0),
        (81.0, 44.0, 5.5),
        (80.0, 85.0, 11.4),
        (80.0, 150.0, 17.3),
        (80.0, 188.0, 23.2),
        (79.0, 230.0, 24.0),
        (80.0, 254.0, 24.0),
        (80.0, 247.0, 24.0),
        (80.0, 224.0, 24.0),
        (80.0, 247.0, 24.0),
        (81.0, 264.0, 24.0),
    ];
    assert!((learned(&ride, 0..0) / 7.5 - 1.0).abs() < 0.02);
    let with_gaps = learned(&ride, 3..7);
    assert!((with_gaps / 7.5 - 1.0).abs() < 0.02, "{with_gaps:.2} m");
}

/// He turns along softly behind the wheel on the level, and three readings are missing: in a ride it
/// was 3.9 m for 7.5, and with it 100 W where the road takes 38.
#[test]
fn a_missing_speed_teaches_no_easier_gear() {
    let mut ride = vec![(89.0, 40.0, 3.4); 4];
    ride.extend([(84.0, 12.0, 3.4); 12]);
    assert!((learned(&ride, 0..0) / 7.5 - 1.0).abs() < 0.1);
    let with_gaps = learned(&ride, 12..15);
    assert!((with_gaps / 7.5 - 1.0).abs() < 0.1, "{with_gaps:.2} m");
}

/// A second of riding in a gear of 6 m a turn, borne out by his power.
fn in_an_easier_gear(second: u64) -> Driven {
    Driven {
        at: Instant(second * 1000),
        told: Some(8.0),
        turns: 8.0 / 6.0,
        watts: 160.0,
        slope: 20.0,
        wind: 0.0,
    }
}

/// What he did while nobody told of it is not known, and nor is what the wheel did while he rested: two
/// pieces of some seconds are no long stretch.
#[test]
fn two_short_pieces_are_no_long_stretch() {
    for (rests, goes_on_at) in [(false, 10), (true, 6)] {
        let mut development = Development::new(7.5, false);
        for second in 0..6 {
            development.is_driven(in_an_easier_gear(second), &trainer());
        }
        if rests {
            development.is_not_driven();
        }
        for second in goes_on_at..goes_on_at + 8 {
            development.is_driven(in_an_easier_gear(second), &trainer());
            assert_eq!(development.metres(), 7.5, "rests {rests}, second {second}");
        }
        development.is_driven(in_an_easier_gear(goes_on_at + 8), &trainer());
        assert!((development.metres() - 6.0).abs() < 0.01);
    }
}

/// He turns at 60 rpm with some 55 W while the wheel comes down from 43 to 30 km/h ahead of him. That is no
/// gear of 10 m: more comes out of the flywheel than he gives.
#[test]
fn a_wheel_that_slows_down_ahead_of_his_legs_is_no_harder_gear() {
    let mut development = Development::new(7.5, false);
    for second in 0..13 {
        let driven = Driven {
            told: Some(12.0 - 0.3 * second as f64),
            turns: 1.0,
            watts: 55.0,
            slope: 5.0,
            ..in_an_easier_gear(second)
        };
        development.is_driven(driven, &trainer());
        assert_eq!(development.metres(), 7.5, "second {second}");
    }
}
