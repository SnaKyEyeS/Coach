//! Hills, beside what they do on a road: to legs that pedal into them, and to legs that rest.

use super::*;

const GRAVITY: f64 = 9.806_65;

/// Metres that a turn of the cranks goes in the gear of [`rider`].
fn development() -> f64 {
    rider().development
}

/// The force of a road on a rider and his bicycle of 80 kg, in newtons.
fn road_force(slope: f64, speed: f64) -> f64 {
    let riding = config().riding;
    let wind = 0.5 * riding.drag_area * riding.air_density * speed * speed;
    80.0 * GRAVITY * (slope / 100.0 + riding.rolling_resistance) + wind
}

/// The cadence on a road, every tenth of a second for so many of them, where the slope changes
/// over 20 m. The rider gives the same power all the time and does not shift.
fn on_a_road(power: f64, from: f64, to: f64, tenths: usize) -> Vec<f64> {
    let mut speed = 10.0;
    let mut go_on = |slope: f64| {
        speed += (power / speed - road_force(slope, speed)) / 80.0 * 0.1;
        speed
    };
    for _ in 0..3000 {
        go_on(from);
    }
    let mut gone = 0.0;
    let mut cadences = Vec::new();
    for _ in 0..tenths {
        let speed = go_on(from + (to - from) * f64::min(gone / 20.0, 1.0));
        gone += speed * 0.1;
        cadences.push(speed / development() * 60.0);
    }
    cadences
}

/// The most that a cadence falls within a second.
fn fall(cadences: &[f64]) -> f64 {
    let falls = cadences.windows(11).map(|second| second[0] - second[10]);
    falls.fold(0.0, f64::max)
}

/// Somebody who gives this power on this slope, until then.
fn on_a_slope(power: f64, slope: f32, with_gears: bool, until: f64) -> Outcome<Bunch> {
    let plant = RoadPlantConfig {
        power,
        strength: 90.0,
        friction: 8.0,
        ..rider()
    };
    let config = in_a_bunch(PlayedShelter::default(), with_gears);
    let mode = RideMode::slope(GradePercent(slope));
    let mut bunch = Bunch::new(PlayedShelter::default(), plant, with_gears)?;
    bunch.bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
    bunch.bench.command(RideCommand::Start);
    bunch.until(until);
    Ok(bunch)
}

/// With real gears one order may add many watts where a hill begins. That is no blow: the brake
/// slows the wheel as the hill slows a bicycle, and the cadence falls as it does there.
#[test]
fn with_real_gears_a_climb_slows_the_legs_as_on_the_road() -> TestResult {
    // The power, the slopes, and the most that one order adds.
    let hills = [
        (180.0, 0.0, 6.0, 158.0),
        (300.0, 0.0, 6.0, 191.0),
        (300.0, 0.0, 10.0, 191.0),
        (150.0, -4.0, 0.0, 442.0),
        (150.0, -4.0, 4.0, 641.0),
        (300.0, -4.0, 6.0, 708.0),
        (300.0, 3.0, 8.0, 134.0),
    ];
    for (power, from, to, most) in hills {
        let road = on_a_road(power, from.into(), to.into(), 300);
        let mut added = 0.0_f64;
        for tenth in 0..10 {
            let begins = 90.05 + f64::from(tenth) / 10.0;
            let mut bunch = on_a_slope(power, from, false, begins)?;
            bunch.bench.command(RideCommand::AdjustSlope(to - from));
            let mut cadences = Vec::new();
            for _ in 0..300 {
                bunch.tenth();
                cadences.push(f64::from(bunch.plant.cadence().0));
            }
            added = added.max(bunch.rises_since(begins).0);
            let of = format!("{power} W from {from} to {to} %");
            let (here, there) = (fall(&cadences), fall(&road));
            assert!(
                here < there + 1.2,
                "{here} rpm in a second, {there} on the road, {of}"
            );
            for second in [10, 20] {
                let (here, there) = (cadences[second * 10 - 1], road[second * 10 - 1]);
                assert!(
                    (here - there).abs() < 8.0,
                    "{here} rpm, {there} on the road, {of}"
                );
            }
        }
        assert!(
            (added - most).abs() < 12.0,
            "{added} W in one order, {most} expected"
        );
    }
    Ok(())
}

/// Coasting, a rider slows down and the road comes up. With both kinds of gears the trainer
/// takes more then than before he rested, much more at the end of a descent. But never more than
/// the road takes at that moment, at the speed that his bicycle still has.
#[test]
fn after_coasting_into_a_climb_the_first_turn_is_lighter_than_on_the_road() -> TestResult {
    let hills = [
        (150.0, 0.0, 4.0, 6.0),
        (250.0, 0.0, 6.0, 4.0),
        (150.0, -5.0, 0.0, 6.0),
        (150.0, -5.0, 4.0, 4.0),
        (150.0, -5.0, 4.0, 8.0),
        (150.0, -5.0, 4.0, 14.0),
        (250.0, -3.0, 6.0, 4.0),
    ];
    for with_gears in [true, false] {
        for (power, from, to, rests) in hills {
            for tenth in 0..10 {
                let begins = 90.05 + f64::from(tenth) / 10.0;
                let mut bunch = on_a_slope(power, from, with_gears, begins)?;
                bunch.is_coasting = true;
                bunch.until(begins + 1.0);
                bunch.bench.command(RideCommand::AdjustSlope(to - from));
                bunch.until(begins + rests);
                let bicycle = bunch.bench.machine.snapshot().speed.ok_or("no speed")?;
                let bicycle = f64::from(bicycle.0);
                let road = road_force(to.into(), bicycle) * bicycle;
                let brake = bunch.plant.load();
                let of = format!("{power} W from {from} to {to} %, rests {rests} s, {with_gears}");
                assert!(brake < road, "{brake} W, the road takes {road}, {of}");
                // From there it grows as any load. With real gears a slope has its own pace.
                bunch.is_coasting = false;
                bunch.until(begins + rests + 10.0);
                let (one, _) = bunch.rises_since(begins + rests);
                let most = if with_gears { ONE_ORDER } else { 215.0 };
                assert!(one < most, "{one} W in one order, {of}");
            }
        }
    }
    Ok(())
}

/// On a flat road there is neither: no slope comes up, and legs that rest are given nothing.
#[test]
fn a_flat_road_adds_nothing_while_the_legs_rest() -> TestResult {
    for with_gears in [true, false] {
        for power in [150.0, 250.0, 400.0] {
            let mut bunch = on_a_slope(power, 0.0, with_gears, 90.0)?;
            bunch.is_coasting = true;
            bunch.until(110.0);
            let (one, _) = bunch.rises_since(90.0);
            assert!(one < 1.0, "{one} W at {power} W, gears {with_gears}");
        }
    }
    Ok(())
}
