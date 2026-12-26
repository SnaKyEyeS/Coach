//! The real gear, taught by a person: his cadence wanders by two or three rpm, his power by more, and two
//! sensors tell of it a second apart.

use super::super::measured::{Development, Driven};
use super::*;

/// The bicycles that somebody may put on a trainer: from 30 teeth in front on 28 to 56 on 11.
const DEVELOPMENTS: [f64; 9] = [2.3, 3.2, 4.5, 5.1, 5.4, 6.9, 7.8, 9.0, 10.7];

/// How a trainer tells the speed of its wheel.
#[derive(Debug, Clone, Copy)]
pub(super) enum Told {
    Nothing,
    Times(f32),
    Stuck(f32),
}

/// What the real gear is taken for at the end of every second of the first minutes, on a hill of 4 %
/// where every gear is felt.
fn learned(plant: RoadPlantConfig, told: Told, seconds: u64) -> Vec<f64> {
    learned_from(GearsConfig::default(), plant, told, seconds)
}

/// The same with what is known beforehand.
fn learned_from(config: GearsConfig, plant: RoadPlantConfig, told: Told, seconds: u64) -> Vec<f64> {
    learned_on(4.0, config, plant, told, seconds)
}

/// The same on another slope.
pub(super) fn learned_on(
    slope: f32,
    config: GearsConfig,
    plant: RoadPlantConfig,
    told: Told,
    seconds: u64,
) -> Vec<f64> {
    let mut gears = VirtualGears::new(config, trainer(), riding(), Instant(0));
    let mut plant = RoadPlant::new(
        RoadPlantConfig {
            strength: 110.0,
            power: 100.0,
            ..plant
        },
        Rpm(30.0),
    );
    let on = Riding {
        load: alone(slope),
        is_light: false,
        is_pending: false,
    };
    let mut before = plant.speed().0;
    let mut found: Vec<f64> = Vec::new();
    for second in 1..=seconds {
        for tenth in 0..10 {
            let now = second as f64 + 0.1 * f64::from(tenth);
            // He wants 85 rpm, more or less, and gives what that takes, more or less.
            let wants = 85.0 + 2.5 * ((1.1 * now).sin() + (2.9 * now).sin());
            let turns = f64::from(plant.speed().0) / plant.config.development * 60.0;
            let aim = (plant.load() + 12.0 * (wants - turns)).clamp(5.0, 350.0);
            plant.config.power += (aim - plant.config.power) * 0.2;
            plant.advance(0.1);
        }
        let at = Instant(second * 1000);
        gears.cadence(plant.cadence(), at);
        // What it was a second ago.
        let speed = core::mem::replace(&mut before, plant.speed().0);
        match told {
            Told::Nothing => {}
            Told::Times(times) => gears.trainer_speed(MetresPerSecond(speed * times), at),
            Told::Stuck(speed) => gears.trainer_speed(MetresPerSecond(speed), at),
        }
        gears.effort(plant.power(), at);
        gears.power(plant.power(), at);
        plant.simulate(gears.road(on, at));
        gears.road_taken();
        // What was learned about the brake with another gear in mind was about that gear.
        let is_new = found
            .last()
            .is_some_and(|last| *last != gears.development());
        if is_new {
            assert!((gears.trim() - 1.0).abs() < 0.011, "{}", gears.trim());
        }
        found.push(gears.development());
    }
    found
}

pub(super) fn on(development: f64, flywheel: f64, gain: f64) -> RoadPlantConfig {
    RoadPlantConfig {
        development,
        flywheel,
        gain,
        ..RoadPlantConfig::default()
    }
}

/// On any bicycle and any trainer: to a tenth within some tens of seconds, and then to some percent. It is
/// slowest with the hardest gears on a heavy flywheel, on which he gains speed for a minute: 9.7 m for 10.7 are
/// known there after ten seconds, from below 50 rpm, and the rest after 91.
#[test]
fn a_person_teaches_the_real_gear_of_any_bicycle() {
    for development in DEVELOPMENTS {
        for flywheel in [5.0, 20.0, 62.0] {
            for gain in [0.75, 1.0, 1.3] {
                let found = learned(on(development, flywheel, gain), Told::Times(1.0), 180);
                for (off, within) in [(0.1, 45), (0.05, 95)] {
                    let is_off = |metres: &f64| (metres / development - 1.0).abs() > off;
                    let since = found.iter().rposition(is_off).map_or(0, |last| last + 2);
                    assert!(
                        since <= within,
                        "{development} m, {flywheel} kg, {gain}: after {since} s, {found:.1?}"
                    );
                }
            }
        }
    }
}

/// A speed that is not true teaches nothing: not one that is told as 0.6 of what it is by a trainer
/// that brakes for all of it, nor one that stands still. The wind goes with the cube of the gear.
#[test]
fn a_speed_that_is_not_true_teaches_nothing() {
    for told in [
        Told::Times(0.6),
        Told::Stuck(0.0),
        Told::Stuck(2.0),
        Told::Stuck(5.0),
    ] {
        for flywheel in [5.0, 20.0, 62.0] {
            for gain in [0.85, 1.0, 1.15] {
                let found = learned(on(7.5, flywheel, gain), told, 180);
                let easiest = found.iter().copied().fold(f64::INFINITY, f64::min);
                assert!(
                    easiest > 6.9,
                    "{told:?}, {flywheel} kg, {gain}: {found:.1?}"
                );
            }
        }
    }
}

/// Without a told speed his power says about how far a turn goes: it is what the road takes.
#[test]
fn without_a_told_speed_the_power_tells_about_the_gear() {
    for development in DEVELOPMENTS {
        for flywheel in [5.0, 20.0, 62.0] {
            let found = learned(on(development, flywheel, 1.0), Told::Nothing, 180);
            let last = found.last().copied().unwrap_or_default();
            assert!(
                (0.65..1.45).contains(&(last / development)),
                "{development} m, {flywheel} kg: {last}"
            );
        }
    }
}

/// Whoever says what is on his bicycle has it from the first turn. If he has said something wrong the
/// trainer's speed puts it right.
#[test]
fn a_gear_that_was_told_is_there_at_once() {
    let told = |development| GearsConfig {
        development,
        ..GearsConfig::default()
    };
    for flywheel in [5.0, 62.0] {
        for speed in [Told::Times(1.0), Told::Nothing] {
            let found = learned_from(told(5.1), on(5.1, flywheel, 1.0), speed, 60);
            assert!(
                found.iter().all(|metres| (metres / 5.1 - 1.0).abs() < 0.04),
                "{flywheel} kg, {speed:?}: {found:.1?}"
            );
        }
        let found = learned_from(told(7.5), on(5.1, flywheel, 1.0), Told::Times(1.0), 60);
        assert!((found[59] / 5.1 - 1.0).abs() < 0.04, "{found:.1?}");
    }
}

/// A gear that is much harder than it is taken for makes loads that are far too heavy, and with them he
/// may not come to a steady speed for minutes: it is not waited for that.
#[test]
fn a_much_harder_gear_is_known_while_he_still_gains_speed() {
    let config = GearsConfig::default();
    let found = learned_on(0.0, config, on(10.7, 62.0, 1.3), Told::Times(1.0), 60);
    assert!(found[24] > 9.0, "{found:.1?}");
}

/// Down a hill from the start, where no power bears out what the trainer tells: a gear that is right stays
/// as it is. Two percent more, and in the hardest gear there would be no load at all.
#[test]
fn nothing_small_is_learned_where_nothing_bears_it_out() {
    for flywheel in [5.0, 20.0, 62.0] {
        let config = GearsConfig::default();
        let found = learned_on(-8.0, config, on(7.5, flywheel, 1.0), Told::Times(1.0), 120);
        assert!(found.iter().all(|metres| *metres == 7.5), "{found:.2?}");
    }
}

/// He turns the cranks slowly and hardly pushes, now and then, while the wheel runs on ahead of him down a
/// hill. To his legs it seems a very hard gear.
#[test]
fn a_wheel_that_runs_ahead_is_no_harder_gear() {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let on = Riding {
        load: alone(-8.0),
        is_light: false,
        is_pending: false,
    };
    for second in 1..90 {
        let at = Instant(second * 1000);
        let is_soft = second > 30 && second % 12 < 7;
        gears.cadence(Rpm(if is_soft { 55.0 } else { 96.0 }), at);
        gears.trainer_speed(MetresPerSecond(12.0), at);
        gears.effort(Watts(if is_soft { 10 } else { 90 }), at);
        gears.road(on, at);
        gears.road_taken();
        assert_eq!(gears.development(), 7.5, "second {second}");
    }
}

/// A sensor that tells the cadence late says fewer turns while his legs speed up again after a coast: for
/// some seconds the gear seems a few hundredths harder than it is. Down a hill that much is all of the load.
#[test]
fn legs_that_catch_up_with_the_wheel_teach_no_harder_gear() {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let on = Riding {
        load: alone(0.0),
        is_light: false,
        is_pending: false,
    };
    // Cadence, and metres in a second as told, of a gear of 7.5 m.
    let ride = [
        (44.0, 5.4),
        (54.0, 6.8),
        (63.0, 7.9),
        (50.0, 8.8),
        (60.0, 9.5),
        (70.0, 10.1),
        (78.0, 10.7),
        (81.0, 11.1),
        (86.0, 11.5),
        (89.0, 11.8),
        (92.0, 12.1),
        (95.0, 12.3),
        (97.0, 12.4),
        (99.0, 12.5),
        (100.0, 12.5),
        (100.0, 12.4),
    ];
    for (second, (rpm, speed)) in (1..).zip(ride) {
        let at = Instant(second * 1000);
        gears.cadence(Rpm(rpm), at);
        gears.trainer_speed(MetresPerSecond(speed), at);
        gears.effort(Watts(205), at);
        gears.road(on, at);
        gears.road_taken();
        assert_eq!(gears.development(), 7.5, "second {second}");
    }
}

/// Without a told speed only his power tells of the gear. From the level into a descent the brake has first
/// taken much and then nothing, and never pushes: that is no harder gear than it is, whether he
/// eases or rests and pushes again.
#[test]
fn from_the_level_into_a_descent_no_harder_gear_is_learned() {
    // Turns in a minute, his watts, and the road that the brake had: a ride of the matrix.
    let level = |_| (83.0, 258.0, 3.3, 0.21);
    let eases = (0..10).map(|_| (84.0, 60.0, -59.2, 0.2));
    let soft = [
        (85.0, 6.0, -44.3, 0.2),
        (59.0, 10.0, -59.2, 0.2),
        (59.0, 13.0, -59.2, 0.2),
        (55.0, 13.0, -59.2, 0.2),
        (55.0, 10.0, -59.2, 0.2),
        (55.0, 11.0, -59.2, 0.2),
        (55.0, 256.0, -59.2, 0.2),
        (55.0, 261.0, -59.2, 0.2),
        (66.0, 262.0, -59.2, 0.2),
        (82.0, 262.0, -59.2, 0.2),
    ];
    for then in [eases.collect::<Vec<_>>(), soft.to_vec()] {
        let mut development = Development::new(7.5);
        for (second, (rpm, watts, slope, wind)) in (1..).zip((0..10).map(level).chain(then)) {
            let driven = Driven {
                at: Instant(second * 1000),
                told: None,
                turns: rpm / 60.0,
                watts,
                slope,
                wind,
            };
            development.is_driven(driven, &trainer());
            assert_eq!(development.metres(), 7.5, "second {second}");
        }
    }
}

/// He turns the cranks softly down a hill on which the brake has nothing to do, with the wheel ahead of him,
/// and pushes again: together that looks like a harder gear, and his power seems to bear it out. With it there
/// is no load on the whole descent, and so nothing that could put it right.
#[test]
fn soft_legs_behind_the_wheel_teach_nothing() {
    // Turns in a minute, his watts, the speed told, and the road that the brake had: about as in an ordinary
    // ride.
    let ride = [
        (23.0, 230.0, 13.0, -38.0, 0.0),
        (103.0, 230.0, 13.1, -36.0, 0.22),
        (104.0, 41.0, 13.1, -28.0, 0.22),
        (88.0, 46.0, 12.9, -28.0, 0.22),
        (75.0, 47.0, 12.7, -33.0, 0.27),
        (75.0, 47.0, 12.5, -69.0, 0.44),
        (75.0, 45.0, 12.4, -69.0, 0.44),
        (75.0, 43.0, 12.3, -69.0, 0.44),
        (75.0, 230.0, 12.4, -69.0, 0.44),
        (85.0, 230.0, 12.6, -69.0, 0.44),
        (100.0, 230.0, 12.8, -69.0, 0.44),
        (101.0, 230.0, 12.9, -69.0, 0.44),
        (103.0, 230.0, 13.1, -69.0, 0.44),
    ];
    let mut development = Development::new(7.5);
    for (second, (rpm, watts, told, slope, wind)) in (1..).zip(ride) {
        let driven = Driven {
            at: Instant(second * 1000),
            told: Some(told),
            turns: rpm / 60.0,
            watts,
            slope,
            wind,
        };
        development.is_driven(driven, &trainer());
        assert_eq!(development.metres(), 7.5, "second {second}");
    }
}
