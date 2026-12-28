//! From the independent review of what is remembered of a trainer's flywheel (`bb39008`), 2026-12-28.

use coach_core::gears::GearsConfig;
use coach_core::gears::sim::{RoadPlant, RoadPlantConfig};

use super::*;

type Failure = Box<dyn core::error::Error>;

/// A ride on a wheel of 62 kg on which the pedals fall silent while he rests, and are heard again so many seconds after he has
/// gone on. Meanwhile the trainer tells the power of its brake. What the journal has of the wheel under the pedals.
fn left_under_the_pedals(back_after: u64) -> Result<Vec<f64>, Failure> {
    let config = RideConfig {
        gears: Some(GearsConfig::default()),
        ..config()
    };
    let mode = RideMode::slope(GradePercent(0.0));
    let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
    let mut plant = RoadPlant::new(
        RoadPlantConfig {
            power: 0.0,
            strength: 110.0,
            ..RoadPlantConfig::default()
        },
        Rpm(0.0),
    );
    let on = 80;
    for second in 1..on + 40 {
        plant.config.power = if second < 50 || second > on {
            250.0
        } else {
            0.0
        };
        plant.advance(1.0);
        let cadence = plant.cadence().0;
        let brakes = if cadence > 0.0 { plant.load() } else { 0.0 };
        bench.trainer = Some((brakes as i16, cadence));
        let is_gone = (55..=on + back_after).contains(&second);
        bench.pedals = (!is_gone).then(|| (plant.power().0, cadence));
        bench.wheel = plant.speed().0;
        bench.run(1);
        if let Some(Order::Hold(Load::Road(road))) = bench.orders().last() {
            plant.simulate(*road);
        }
    }
    let of_the_pedals = |body: Body| match body {
        Body::Flywheel(shown) if shown.meter == PEDALS.0 => Some(shown.at_most_kg),
        _ => None,
    };
    let left = bench.records().into_iter().filter_map(of_the_pedals);
    Ok(left.collect())
}

/// What a wheel has shown is put down to the meter of the moment in which it is found, and that is up to some seconds after the
/// stretch that shows it. So a trainer that stood in for the pedals while he set off can leave its false low bound to the rides
/// with pedals: `docs/decisions.md` of 28.12 says that it cannot. It costs a later load for five rides, and is no blow.
#[test]
#[ignore = "open: what a meter that stood in has shown is noted under the pedals if they are back within some seconds"]
fn a_meter_that_stood_in_leaves_nothing_under_the_pedals() -> Result<(), Failure> {
    for back_after in 0..12 {
        let left = left_under_the_pedals(back_after)?;
        assert!(
            left.iter().all(|most| *most >= 62.0),
            "back after {back_after} s: {left:?}"
        );
    }
    Ok(())
}

/// If they are not back within some seconds nothing of it is under their name. (No test noticed when the line named the meter
/// that he had chosen, and not the one of the moment.)
#[test]
fn a_meter_that_stands_in_to_the_end_leaves_nothing_under_the_pedals() -> Result<(), Failure> {
    let left = left_under_the_pedals(100)?;
    assert!(
        !left.is_empty() && left.iter().all(|most| *most >= 62.0),
        "{left:?}"
    );
    Ok(())
}
