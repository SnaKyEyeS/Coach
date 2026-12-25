//! Trainers that differ from the usual one, or tell a speed that is not theirs: how soon the wind
//! of a lost wheel is back, and how fast it may come. With real gears, where the bound works with
//! the speed that the trainer tells.

use super::*;

/// The power of the rider, the slope, and for how many seconds.
type Piece = (f64, f32, f64);

const FLAT: &[Piece] = &[(200.0, 0.0, 60.0)];
const SURGES: &[Piece] = &[
    (130.0, 0.0, 60.0),
    (450.0, 0.0, 20.0),
    (100.0, 0.0, 20.0),
    (800.0, 0.0, 10.0),
];
const ROLLING: &[Piece] = &[
    (200.0, 5.0, 60.0),
    (150.0, -4.0, 40.0),
    (250.0, 8.0, 40.0),
    (100.0, -8.0, 40.0),
];
const STEEP: &[Piece] = &[(300.0, 12.0, 60.0), (300.0, 2.0, 20.0), (250.0, 15.0, 40.0)];
const COASTS: &[Piece] = &[
    (200.0, 0.0, 30.0),
    (0.0, 0.0, 8.0),
    (250.0, -3.0, 30.0),
    (0.0, -3.0, 12.0),
    (300.0, 4.0, 20.0),
];
const DESCENT: &[Piece] = &[(150.0, -3.0, 300.0), (300.0, -5.0, 60.0)];

/// Rides the pieces again and again from a shelter of 0.65 that is lost within 0.7 s, as far as
/// this many seconds after it.
fn over(
    pieces: &[Piece],
    plant: RoadPlantConfig,
    trainer: TrainerFigures,
    lost_at: f64,
    seconds: f64,
) -> Outcome<Bunch> {
    let played = PlayedShelter::new([(lost_at, 0.65), (lost_at + 0.7, 0.0)]);
    let mut config = in_a_bunch(played, false);
    config.resistance.trainer = trainer;
    let mut slope = pieces.first().map_or(0.0, |piece| piece.1);
    let mode = RideMode::slope(GradePercent(slope));
    let mut bunch = Bunch::new(PlayedShelter::default(), plant, false)?;
    bunch.bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
    bunch.bench.command(RideCommand::Start);
    let mut at = 0.0;
    for (watts, wanted, long) in pieces.iter().cycle() {
        bunch.plant.config.power = *watts;
        bunch.is_coasting = *watts == 0.0;
        if (wanted - slope).abs() > 0.01 {
            bunch
                .bench
                .command(RideCommand::AdjustSlope(wanted - slope));
            slope = *wanted;
        }
        at += long;
        bunch.until(at.min(lost_at + seconds));
        if at >= lost_at + seconds {
            break;
        }
    }
    Ok(bunch)
}

/// So many moments of a cycle of these pieces, after one that is ridden before.
fn moments(pieces: &[Piece], count: u32) -> impl Iterator<Item = f64> {
    let cycle: f64 = pieces.iter().map(|piece| piece.2).sum();
    (0..count)
        .map(move |index| cycle.max(60.0) + 0.05 + cycle * f64::from(index) / f64::from(count))
}

/// How long after that moment 90 % of the wind was told.
fn wind_is_back(bunch: &Bunch, lost_at: f64) -> Option<f64> {
    let riding = config().riding;
    let enough = riding.drag_area * riding.air_density * 0.9;
    let roads = bunch.roads();
    let back = roads.iter().find(|(at, road)| {
        *at as f64 > lost_at * 1000.0 && f64::from(road.wind_resistance) > enough
    });
    back.map(|(at, _)| *at as f64 / 1000.0 - lost_at)
}

/// With the owner's figures no road and no rider is slow enough for the slowest wheel to have a
/// say: every order is as it would be without one.
#[test]
fn a_true_speed_is_never_lifted_on_the_usual_trainer() -> TestResult {
    let usual = TrainerFigures::default();
    // A wheel that gains no speed at all lifts nothing.
    let without = TrainerFigures {
        heaviest_flywheel: f64::INFINITY,
        ..usual
    };
    let plant = RoadPlantConfig {
        strength: 90.0,
        ..rider()
    };
    let (steady, surge) = (
        [(150.0, 0.0, 900.0)],
        [(132.0, 0.0, 90.0), (450.0, 0.0, 900.0)],
    );
    let descent = [(150.0, -3.0, 900.0)];
    for pieces in [
        FLAT, SURGES, ROLLING, STEEP, COASTS, DESCENT, &steady, &surge, &descent,
    ] {
        let count = if pieces.len() > 2 { 20 } else { 10 };
        let all: Vec<f64> = if pieces.iter().any(|piece| piece.2 == 900.0) {
            (0..10)
                .map(|tenth| 90.05 + f64::from(tenth) / 10.0)
                .collect()
        } else {
            moments(pieces, count).collect()
        };
        for lost_at in all {
            let with = over(pieces, plant, usual, lost_at, 30.0)?.roads();
            let without = over(pieces, plant, without, lost_at, 30.0)?.roads();
            assert_eq!(with, without, "{pieces:?} lost at {lost_at}");
        }
    }
    Ok(())
}

/// On a trainer with 18 N of friction the slowest wheel does have a say, downhill and after
/// coasts. The wind is never back later than when the larger of the two speeds counted
/// (`de2661a`), whose times these are, in seconds.
#[test]
fn much_friction_does_not_keep_the_wind_away() -> TestResult {
    let plant = RoadPlantConfig {
        strength: 90.0,
        friction: 18.0,
        ..rider()
    };
    let before: [(&[Piece], [f64; 10]); 3] = [
        (ROLLING, [3.9, 0.9, 0.9, 0.9, 0.9, 1.9, 7.9, 0.9, 0.9, 0.9]),
        (COASTS, [2.0, 2.0, 3.0, 10.9, 2.9, 3.9, 5.9, 15.9, 5.9, 1.9]),
        (
            DESCENT,
            [16.9, 12.9, 11.9, 11.9, 11.9, 12.0, 11.0, 11.0, 11.0, 18.0],
        ),
    ];
    for (pieces, before) in before {
        for (lost_at, before) in moments(pieces, 10).zip(before) {
            let bunch = over(pieces, plant, TrainerFigures::default(), lost_at, 30.0)?;
            let now = wind_is_back(&bunch, lost_at).ok_or("no wind")?;
            assert!(
                now <= before + 0.11,
                "{now} s, {before} before, lost at {lost_at}"
            );
        }
    }
    Ok(())
}

/// A power meter that reads far too much, for a minute or for a moment, lifts a true speed. The
/// wind is a little late then, by half a second at most.
#[test]
fn a_broken_power_meter_costs_half_a_second() -> TestResult {
    let usual = TrainerFigures::default();
    for (watts, seconds, limit) in [(400, 60.0, 3.8), (1500, 4.0, 3.6)] {
        for tenths in 0..10 {
            let lost_at = 90.05 + f64::from(tenths) / 10.0;
            let mut bunch = over(&[(150.0, 0.0, 900.0)], rider(), usual, lost_at, -seconds)?;
            bunch.meters = Some(Watts(watts));
            bunch.until(lost_at);
            bunch.meters = None;
            bunch.until(lost_at + 15.0);
            let back = wind_is_back(&bunch, lost_at).ok_or("no wind")?;
            assert!(back < limit, "{watts} W: {back} s, lost at {lost_at}");
        }
    }
    Ok(())
}

/// The most that a trainer which tells so many times its speed is told within a second, and the
/// most that its brake makes of it, when a wheel is lost by a rider of this power, who has more
/// from so many seconds before.
fn raised(tells: f32, brakes_for: f32, power: f64, surge: (f64, f64)) -> Outcome<(f64, f64)> {
    let (mut told, mut made) = (0.0_f64, 0.0_f64);
    for tenths in 0..10 {
        let lost_at = 90.05 + f64::from(tenths) / 10.0;
        let usual = TrainerFigures::default();
        let mut bunch = over(&[(power, 0.0, 900.0)], rider(), usual, lost_at, -90.0)?;
        bunch.speedometer = Speedometer::Off(tells);
        bunch.brakes_for = brakes_for;
        bunch.until(lost_at - surge.1);
        bunch.plant.config.power = power + surge.0;
        bunch.until(lost_at);
        let mut loads = Vec::new();
        for _ in 0..100 {
            bunch.tenth();
            loads.push(bunch.plant.load());
        }
        for second in loads.windows(11) {
            made = made.max(second[10] - second[0]);
        }
        told = told.max(bunch.rises_since(lost_at).1);
    }
    Ok((told, made))
}

/// The price of believing: the worst is a trainer that brakes for its true speed and tells a
/// lower one, just high enough to be believed. Without the slowest wheel 0.65 would bring 378 W
/// at 50 km/h. If the rider has surged for some seconds it is more than twice as fast even so:
/// the slowest wheel follows him slowly.
#[test]
fn a_speed_told_too_low_brings_the_wind_twice_as_fast() -> TestResult {
    // Told and made for each, at 150 W and at 250.
    let expected = [
        (0.8, [(209.0, 129.0), (211.0, 138.0)]),
        (0.65, [(209.0, 134.0), (220.0, 143.0)]),
        (0.6, [(108.0, 71.0), (107.0, 67.0)]),
    ];
    for (tells, at) in expected {
        for (power, (told, made)) in [150.0, 250.0].into_iter().zip(at) {
            let (is_told, is_made) = raised(tells, 1.0, power, (0.0, 0.0))?;
            let of = format!("{is_told} / {is_made} W, tells {tells} at {power} W");
            assert!(is_told < told + 6.0 && is_made < made + 6.0, "{of}");
        }
    }
    let (told, _) = raised(0.65, 1.0, 132.0, (318.0, 8.0))?;
    assert!((300.0..325.0).contains(&told), "{told} W after a surge");
    Ok(())
}

/// A trainer that is set to a wrong wheel size brakes for the speed it tells: its brake makes
/// less of the wind, and what it adds within a second stays small.
#[test]
fn a_wrong_wheel_size_costs_little() -> TestResult {
    for (tells, limit) in [(0.8, 97.0), (0.65, 114.0), (0.6, 119.0)] {
        for power in [150.0, 250.0] {
            let (_, made) = raised(tells, tells, power, (0.0, 0.0))?;
            assert!(made < limit, "{made} W, tells {tells} at {power} W");
        }
    }
    Ok(())
}
