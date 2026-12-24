//! Riding in a bunch: a shelter that changes all the time, on a simulated trainer.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::gears::GearsConfig;
use coach_core::gears::sim::{RoadPlant, RoadPlantConfig, shelter_in_a_bunch};
use coach_core::road_load::PlayedShelter;

use super::*;

type Outcome<T> = Result<T, Box<dyn core::error::Error>>;

/// The machine, the trainer and the rider in steps of a tenth of a second. The trainer answers
/// after a moment, and only then has the road.
struct Bunch {
    bench: Bench,
    plant: RoadPlant,
    /// The road on its way to the trainer, and when it is there.
    on_its_way: Option<(u64, SimulationParameters)>,
    given: u64,
    delay: u64,
}

fn in_a_bunch(shelter: PlayedShelter, with_gears: bool) -> RideConfig {
    RideConfig {
        gears: with_gears.then(GearsConfig::default),
        shelter,
        ..config()
    }
}

/// A rider who holds 40 km/h behind a wheel.
fn rider() -> RoadPlantConfig {
    RoadPlantConfig {
        power: 210.0,
        ..RoadPlantConfig::default()
    }
}

impl Bunch {
    fn new(shelter: PlayedShelter, plant: RoadPlantConfig, with_gears: bool) -> Outcome<Self> {
        let mode = RideMode::slope(GradePercent(0.0));
        let config = in_a_bunch(shelter, with_gears);
        let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bench.command(RideCommand::Start);
        for _ in 0..3 {
            bench.command(RideCommand::Shift(1));
        }
        Ok(Self {
            bench,
            plant: RoadPlant::new(plant, Rpm(85.0)),
            on_its_way: None,
            given: 0,
            delay: 200,
        })
    }

    fn tenth(&mut self) {
        let bench = &mut self.bench;
        bench.answers = Answers::Late(self.delay);
        self.plant.advance(0.1);
        bench.now += 100;
        bench.hear_answer();
        if let Some((_, road)) = self.on_its_way.take_if(|(at, _)| *at <= bench.now) {
            self.plant.simulate(road);
        }
        if bench.now % 1000 == 500 {
            // No meter reads the same twice.
            let swing = 1.0 + 0.05 * (bench.now as f64 * 0.0023).sin();
            let power = Watts::rounded(self.plant.power().as_f64() * swing);
            for source in [TRAINER, PEDALS] {
                bench.sample(source, Reading::Power(power));
                bench.sample(source, Reading::Cadence(self.plant.cadence()));
            }
            bench.sample(TRAINER, Reading::Speed(self.plant.speed()));
        }
        if bench.now.is_multiple_of(200) {
            bench.input(Input::Tick);
        }
        if bench.given > self.given {
            self.given = bench.given;
            let last = bench
                .effects
                .iter()
                .rev()
                .find_map(|(_, effect)| road(effect));
            self.on_its_way = last.map(|road| (bench.now + self.delay, road));
        }
    }

    fn until(&mut self, seconds: f64) {
        while (self.bench.now as f64) < seconds * 1000.0 {
            self.tenth();
        }
    }

    fn speed(&self) -> f64 {
        self.plant.speed().0.into()
    }

    /// All roads the trainer was told, and when.
    fn roads(&self) -> Vec<(u64, SimulationParameters)> {
        let effects = self.bench.effects.iter();
        effects
            .filter_map(|(at, effect)| Some((*at, road(effect)?)))
            .collect()
    }
}

fn road(effect: &Effect) -> Option<SimulationParameters> {
    match effect {
        Effect::Trainer {
            order: Order::Hold(Load::Road(road)),
            ..
        } => Some(*road),
        _ => None,
    }
}

/// Watts that a road takes from the cranks at this speed of the wheel.
fn power_at(road: SimulationParameters, speed: f64) -> f64 {
    let slope = f64::from(road.grade.0) / 100.0 + f64::from(road.rolling_resistance);
    let wind = 0.5 * f64::from(road.wind_resistance) * speed * speed;
    (80.0 * 9.806_65 * slope + wind).max(0.0) * speed
}

/// The rider ahead swings off at 40 km/h: 96 W more. On the road they are there with the wind,
/// within a second or two; here nine tenths of them are after two and a half, whenever it
/// happens, and never in one blow.
#[test]
fn the_wind_is_back_soon_after_a_wheel_is_lost() -> TestResult {
    for with_gears in [true, false] {
        for tenths in 0..10 {
            let lost_at = 60.05 + f64::from(tenths) / 10.0;
            let ride = || {
                let shelter = PlayedShelter::new([(lost_at, 0.35), (lost_at + 0.7, 0.0)]);
                Bunch::new(shelter, rider(), with_gears)
            };
            let mut later = ride()?;
            later.until(100.0);
            let whole = later.roads().last().ok_or("no road")?.1;

            let mut bunch = ride()?;
            bunch.until(lost_at);
            let behind = bunch.roads().last().ok_or("no road")?.1;
            let extra = power_at(whole, bunch.speed()) - power_at(behind, bunch.speed());
            assert!((85.0..110.0).contains(&extra), "{extra} W");
            let back = |bunch: &Bunch| {
                let [low, high] = [behind, whole].map(|road| power_at(road, bunch.speed()));
                (bunch.plant.load() - low) / (high - low)
            };
            bunch.until(lost_at + 1.0);
            assert!(
                back(&bunch) < 0.7,
                "{with_gears} {tenths}: {}",
                back(&bunch)
            );
            bunch.until(lost_at + 2.8);
            assert!(
                back(&bunch) > 0.9,
                "{with_gears} {tenths}: {}",
                back(&bunch)
            );
        }
    }
    Ok(())
}

/// An hour in the bunch: the load keeps to its bounds each time, the trainer is told something
/// new about twice in three seconds at most, and the trim does not take a wheel for a trainer
/// that is wrong.
#[test]
fn an_hour_in_the_bunch() -> TestResult {
    for (with_gears, lag) in [(true, 0.7), (true, 1.5), (false, 0.7)] {
        let plant = RoadPlantConfig { lag, ..rider() };
        let mut bunch = Bunch::new(shelter_in_a_bunch(3600, 7), plant, with_gears)?;
        let mut before = None;
        let mut rises: Vec<(u64, f64)> = Vec::new();
        let mut given = 0;
        while bunch.bench.now < 3_600_000 {
            bunch.tenth();
            if bunch.given == given {
                continue;
            }
            given = bunch.given;
            let (now, speed) = (bunch.bench.now, bunch.speed());
            let told = bunch.on_its_way.ok_or("no road")?.1;
            if let Some(before) = before.replace(told) {
                rises.retain(|(at, _)| at + 1000 > now);
                rises.push((
                    now,
                    (power_at(told, speed) - power_at(before, speed)).max(0.0),
                ));
                let in_a_second: f64 = rises.iter().map(|(_, rise)| rise).sum();
                // 60 W at once, and what is earned at 60 W a second meanwhile. With real gears
                // it is 2 % of slope a second, at this speed more than a wheel is worth.
                assert!(in_a_second < 122.0, "{in_a_second} W in a second at {now}");
                let most = if with_gears { 63.0 } else { 110.0 };
                assert!(rises[rises.len() - 1].1 < most, "{rises:?} at {now}");
            }
        }
        assert!(given < 2700, "{given} orders");
        let trims: Vec<f64> = bunch
            .bench
            .effects
            .iter()
            .filter(|(at, _)| *at > 600_000)
            .filter_map(|(_, effect)| match effect {
                Effect::Record(entry) => match &entry.body {
                    Body::GearTrim(trim) => Some(trim.applied),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(trims.len() > 50, with_gears, "{}", trims.len());
        assert!(
            trims.iter().all(|trim| (0.97..1.03).contains(trim)),
            "{trims:?}"
        );
    }
    Ok(())
}

/// With real gears the trainer is told the air that is left as it is, and the slope apart.
#[test]
fn with_real_gears_the_trainer_is_told_the_wind_that_is_left() -> TestResult {
    let riding = config().riding;
    let alone = (riding.drag_area * riding.air_density) as f32;
    for shelter in [0.0, 0.35, -0.07] {
        let mut bunch = Bunch::new(PlayedShelter::new([(0.0, shelter)]), rider(), false)?;
        bunch.until(20.0);
        let told = bunch.roads().last().ok_or("no road")?.1;
        let left = told.wind_resistance / alone;
        assert!((f64::from(left) - (1.0 - shelter)).abs() < 1e-6, "{left}");
        assert!(told.grade.0.abs() < 1e-6);
    }
    Ok(())
}

/// Where the trainer holds a power or a level there is no wind to tell it.
#[test]
fn a_target_knows_no_shelter() -> TestResult {
    let orders = |mode: RideMode, shelter: PlayedShelter| -> Outcome<Vec<(u64, Order)>> {
        let config = in_a_bunch(shelter, true);
        let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bench.command(RideCommand::Start);
        bench.run(120);
        let effects = bench.effects.iter();
        Ok(effects
            .filter_map(|(at, effect)| match effect {
                Effect::Trainer { order, .. } => Some((*at, *order)),
                _ => None,
            })
            .collect())
    };
    let workout = workout().resolve(Watts(200), &Limits::default())?;
    for mode in [
        RideMode::workout(workout),
        RideMode::level(ResistanceLevel::percent(30.0)),
    ] {
        let alone = orders(mode.clone(), PlayedShelter::default())?;
        assert!(!alone.is_empty());
        let in_the_bunch = orders(mode, shelter_in_a_bunch(120, 3))?;
        assert_eq!(alone, in_the_bunch);
    }
    Ok(())
}

/// Down a hill the wind of a lost wheel is worth more than the load may rise: with real gears
/// it comes in steps no larger than those of a slope.
#[test]
fn with_real_gears_a_great_wind_comes_in_steps() -> TestResult {
    let shelter = PlayedShelter::new([(20.0, 0.35), (20.1, 0.0)]);
    let mode = RideMode::slope(GradePercent(-3.0));
    let mut bench = Bench::in_mode(
        mode,
        devices(),
        Roles::default(),
        in_a_bunch(shelter, false),
    )?;
    bench.command(RideCommand::Start);
    let speed = 16.0;
    bench.wheel = 16.0;
    bench.run(30);
    let roads: Vec<_> = bench.effects.iter().filter_map(|(_, e)| road(e)).collect();
    let force = |road: &SimulationParameters| 0.5 * f64::from(road.wind_resistance) * speed * speed;
    let rises: Vec<f64> = roads
        .windows(2)
        .map(|pair| force(&pair[1]) - force(&pair[0]))
        .filter(|rise| *rise > 0.1)
        .collect();
    let a_second = config().riding.mass * 9.806_65 * 0.02;
    assert!(rises.len() >= 2, "{rises:?}");
    assert!(
        rises.iter().all(|rise| *rise <= a_second * 1.001),
        "{rises:?}"
    );
    let whole: f64 = rises.iter().sum();
    assert!(
        (whole - 0.35 * force(&roads[0]) / 0.65).abs() < 0.5,
        "{rises:?}"
    );
    Ok(())
}
