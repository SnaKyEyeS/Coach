//! Hills, beside what they do on a road: to legs that pedal into them, and to legs that rest.
//!
//! Watts say little of a hill: at speed a small slope is worth hundreds, and what the legs meet
//! of it is that the cadence falls. So the measure is the road. Never does the trainer ask for
//! more at the pedal than the road at that cadence, and never does the cadence fall much faster
//! than there.

use super::*;

const GRAVITY: f64 = 9.806_65;

/// How much faster than on the road the cadence may fall. The trainer makes the slope for 80 kg
/// and slows a flywheel of 62 with it, so it could be 1.3; its brake takes a moment, and it stays
/// below 1.2. A tenth of a turn in a minute is nothing either way.
const NOT_FASTER: f64 = 1.2;
const NOTHING: f64 = 0.5;

/// The force of a road on a rider and his bicycle of 80 kg, in newtons.
fn road_force(slope: f64, speed: f64) -> f64 {
    let riding = config().riding;
    let wind = 0.5 * riding.drag_area * riding.air_density * speed * speed;
    80.0 * GRAVITY * (slope / 100.0 + riding.rolling_resistance) + wind
}

/// The speed on a road for eight seconds from this one, every tenth, where the slope changes
/// over 20 m. The rider gives the same power all the time and does not shift.
fn on_a_road(mut speed: f64, power: f64, from: f64, to: f64) -> Vec<f64> {
    let mut gone = 0.0;
    let go_on = |_| {
        let slope = from + (to - from) * f64::min(gone / 20.0, 1.0);
        speed += (power * 0.975 / speed - road_force(slope, speed)) / 80.0 * 0.1;
        gone += speed * 0.1;
        speed
    };
    (0..80).map(go_on).collect()
}

/// The most that a cadence falls within a second.
fn fall(cadences: &[f64]) -> f64 {
    let falls = cadences.windows(11).map(|second| second[0] - second[10]);
    falls.fold(0.0, f64::max)
}

/// Somebody who gives this power on this slope, until then, in the hardest gear or on a bicycle
/// that goes so far in a turn.
fn on_a_slope(power: f64, slope: f32, real_gear: Option<f64>, until: f64) -> Outcome<Bunch> {
    let plant = RoadPlantConfig {
        power,
        strength: 160.0,
        friction: 8.0,
        fastest: 160.0,
        development: real_gear.unwrap_or(rider().development),
        ..rider()
    };
    let with_gears = real_gear.is_none();
    let config = in_a_bunch(PlayedShelter::default(), with_gears);
    let mode = RideMode::slope(GradePercent(slope));
    let mut bunch = Bunch::new(PlayedShelter::default(), plant, with_gears)?;
    bunch.bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
    bunch.bench.command(RideCommand::Start);
    bunch.bench.command(RideCommand::Shift(20));
    bunch.until(until);
    Ok(bunch)
}

/// Metres that the bicycle goes in a turn of the cranks.
fn gear(bunch: &Bunch, real_gear: Option<f64>) -> Outcome<f64> {
    if let Some(metres) = real_gear {
        return Ok(metres);
    }
    let gears = bunch.bench.machine.snapshot().gears.ok_or("no gears")?;
    Ok(gears.gear.ratio() * GearsConfig::default().circumference)
}

/// The end of a descent, a descent that ends in a climb and a climb that begins, at 49 to 62
/// km/h and slower: he pedals on, or rests from there for some seconds. The fall is that of a
/// road on which he pedals into the hill, also if he rested: on the road he would have lost so
/// much speed by then that there is little left to lose, while here a light load lets his legs
/// run ahead first.
#[test]
fn a_hill_is_no_harsher_than_on_the_road() -> TestResult {
    let hills = [
        (180.0, 0.0, 6.0),
        (300.0, 3.0, 8.0),
        (200.0, -5.0, 0.0),
        (200.0, -6.0, 0.0),
        (250.0, -6.0, 5.0),
        (350.0, -3.0, 6.0),
        (640.0, 0.0, 6.0),
        (450.0, -1.0, 8.0),
    ];
    for real_gear in [None, Some(7.5), Some(10.4)] {
        for (power, from, to) in hills {
            for rests in [0.0, 1.0, 3.0, 6.0] {
                for tenth in 0..10 {
                    let begins = 90.05 + f64::from(tenth) / 10.0;
                    let of = format!(
                        "{power} W, {from} to {to} %, rests {rests} s, {real_gear:?}, {begins}"
                    );
                    let mut bunch = on_a_slope(power, from, real_gear, begins)?;
                    let before = bunch.bench.machine.snapshot().speed.ok_or("no speed")?;
                    let before = f64::from(before.0);
                    bunch.is_coasting = rests > 0.0;
                    bunch.bench.command(RideCommand::AdjustSlope(to - from));
                    bunch.until(begins + rests);
                    bunch.is_coasting = false;
                    let turn = gear(&bunch, real_gear)?;
                    let road = on_a_road(before, power, from.into(), to.into());
                    let road: Vec<f64> = road.iter().map(|speed| speed / turn * 60.0).collect();
                    let mut here = Vec::new();
                    for _ in 0..80 {
                        bunch.tenth();
                        let cadence = f64::from(bunch.plant.cadence().0);
                        here.push(cadence);
                        // At the pedal, through the gear of the trainer and that of the bicycle.
                        let brake = bunch.plant.load() / cadence * 60.0;
                        let speed = cadence * turn / 60.0;
                        let steepest = f64::from(to.max(from));
                        let asks = road_force(steepest, speed) * turn / 0.975;
                        assert!(brake < asks * 1.02 + 5.0, "{brake} J a turn, {asks}, {of}");
                    }
                    let (here, there) = (fall(&here), fall(&road));
                    let of = format!("{here} rpm in a second, {there} on the road, {of}");
                    assert!(here < there * NOT_FASTER + NOTHING, "{of}");
                }
            }
        }
    }
    Ok(())
}

/// With real gears he pedals from a descent into a climb: it comes at the road's pace, both ways
/// the same, 2 % a second.
#[test]
fn with_real_gears_a_slope_has_the_roads_pace() -> TestResult {
    let mut bunch = on_a_slope(300.0, -4.0, Some(7.5), 90.0)?;
    bunch.bench.command(RideCommand::AdjustSlope(10.0));
    bunch.until(100.0);
    let roads = bunch.roads();
    let climbs: Vec<_> = roads.iter().filter(|(at, _)| *at >= 90_000).collect();
    for pair in climbs.windows(2) {
        let seconds = (pair[1].0 - pair[0].0) as f32 / 1000.0;
        let risen = pair[1].1.grade.0 - pair[0].1.grade.0;
        assert!(
            risen <= 2.0 * seconds.max(1.0) + 0.11,
            "{risen} % in {seconds} s"
        );
    }
    let last = climbs.last().ok_or("no road")?;
    assert!((last.1.grade.0 - 6.0).abs() < 0.01);
    let there = climbs.iter().find(|(_, road)| road.grade.0 > 5.9);
    assert!(there.is_some_and(|(at, _)| *at < 96_500), "{climbs:?}");
    Ok(())
}

/// On a flat road there is neither: no slope comes up, and legs that rest are given nothing.
#[test]
fn a_flat_road_adds_nothing_while_the_legs_rest() -> TestResult {
    for with_gears in [true, false] {
        for power in [150.0, 250.0, 400.0] {
            let mut bunch = on_a_slope(power, 0.0, (!with_gears).then_some(7.5), 90.0)?;
            bunch.is_coasting = true;
            bunch.until(110.0);
            let (one, _) = bunch.rises_since(90.0);
            assert!(one < 1.0, "{one} W at {power} W, gears {with_gears}");
        }
    }
    Ok(())
}
