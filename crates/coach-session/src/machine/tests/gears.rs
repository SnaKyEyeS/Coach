//! Virtual gears in a ride, on a simulated trainer with one real gear and a flywheel.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::gears::sim::{RoadPlant, RoadPlantConfig};
use coach_core::gears::{Gear, GearsConfig, ShiftMode};
use coach_devices::button::{Button, ButtonChange};
use coach_record::journal::{GearReason, GearRecord, TrainerCommand};

use super::*;

/// A ride whose rider and trainer are simulated.
struct Ride {
    bench: Bench,
    plant: RoadPlant,
}

fn geared(mode: ShiftMode) -> RideConfig {
    RideConfig {
        gears: Some(GearsConfig {
            mode,
            ..GearsConfig::default()
        }),
        ..config()
    }
}

impl Ride {
    fn new(mode: RideMode, config: RideConfig) -> Result<Self, Box<dyn core::error::Error>> {
        let bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        let plant = RoadPlant::new(RoadPlantConfig::default(), Rpm(30.0));
        Ok(Self { bench, plant })
    }

    fn second(&mut self) {
        self.plant.advance(1.0);
        let (power, cadence) = (self.plant.power().0, self.plant.cadence().0);
        if self.bench.trainer.is_some() {
            self.bench.trainer = Some((power, cadence));
        }
        self.bench.pedals = Some((power, cadence));
        self.bench.wheel = self.plant.speed().0;
        self.bench.run(1);
        if self.bench.trainer.is_some() {
            self.plant.simulate(self.held());
        }
    }

    fn run(&mut self, seconds: u64) {
        for _ in 0..seconds {
            self.second();
        }
    }

    /// The road the trainer was last told.
    fn held(&self) -> SimulationParameters {
        match self.bench.orders().last() {
            Some(Order::Hold(Load::Road(road))) => *road,
            _ => SimulationParameters::default(),
        }
    }

    fn gear(&self) -> Option<Gear> {
        Some(self.bench.machine.snapshot().gears?.gear)
    }

    fn records(&self) -> Vec<GearRecord> {
        let gears = self.bench.records().into_iter();
        gears
            .filter_map(|body| match body {
                Body::Gear(gear) => Some(gear),
                _ => None,
            })
            .collect()
    }
}

/// Watts that a road takes from the cranks of the simulated trainer at a cadence.
fn power_at(road: SimulationParameters, cadence: f32) -> f32 {
    let speed = cadence / 60.0 * 7.5;
    let slope = road.grade.0 / 100.0 + road.rolling_resistance;
    (80.0 * 9.806_65 * slope + 0.5 * road.wind_resistance * speed * speed).max(0.0) * speed
}

/// The most the load may rise at once.
const MOST: f32 = 63.0;

fn hills() -> Result<RideMode, Box<dyn core::error::Error>> {
    let stretches = [
        (Metres(800.0), GradePercent(0.0)),
        (Metres(1500.0), GradePercent(7.0)),
        (Metres(2000.0), GradePercent(0.0)),
    ];
    let course = Course::from_gradients(&stretches)?;
    Ok(RideMode::route(Arc::new(course)))
}

#[test]
fn a_shift_changes_the_road_that_is_asked_for() -> TestResult {
    let mut ride = Ride::new(
        RideMode::slope(GradePercent(4.0)),
        geared(ShiftMode::Synchro),
    )?;
    ride.run(90);
    let (before, gear) = (ride.held(), ride.gear().ok_or("no gear")?);
    let cadence = ride.plant.cadence().0;
    ride.bench.effects.clear();
    ride.bench.command(RideCommand::Shift(1));
    let after = ride.held();
    let harder = ride.gear().ok_or("no gear")?;
    assert!(harder.ratio() > gear.ratio());
    // It is felt at once, and settles at the ratio of the gears.
    let rise = power_at(after, cadence) - power_at(before, cadence);
    assert!((3.0..MOST).contains(&rise), "{rise}");
    assert_eq!(
        ride.records(),
        [GearRecord {
            front: harder.front,
            rear: harder.rear,
            mode: coach_record::journal::ShiftMode::Synchro,
            reason: GearReason::Rider,
        }]
    );
    ride.run(10);
    let ratio = f64::from(ride.held().grade.0 / before.grade.0);
    // As near as the steps go in which a slope is told: 0.05 %.
    let coarse = 0.05 / f64::from(before.grade.0);
    let off = (ratio - harder.ratio() / gear.ratio()).abs();
    assert!(off < 0.03 + coarse, "{ratio}");
    // The road the rider is on has not changed, nor how fast he goes on it.
    let shown = ride
        .bench
        .machine
        .snapshot()
        .resistance
        .ok_or("no trainer")?;
    assert!(matches!(shown.aim, Some(Load::Road(road)) if road.grade == GradePercent(4.0)));
    Ok(())
}

#[test]
fn the_load_never_jumps_at_a_start_a_pause_or_a_loss() -> TestResult {
    let mut ride = Ride::new(
        RideMode::slope(GradePercent(8.0)),
        geared(ShiftMode::Synchro),
    )?;
    let mut last = SimulationParameters::default();
    let mut most: f32 = 0.0;
    for second in 0..240 {
        ride.bench.effects.clear();
        match second {
            60 => ride.bench.command(RideCommand::Pause),
            70 => ride.bench.command(RideCommand::Resume),
            90 => ride.bench.command(RideCommand::Shift(4)),
            110 => ride.bench.lose(TRAINER),
            117 => {
                ride.bench.trainer = Some((0, 0.0));
                ride.bench.notice(TRAINER, Notice::Reconnected);
            }
            150 => ride.bench.command(RideCommand::Shift(9)),
            _ => {}
        }
        let cadence = ride.plant.cadence().0;
        ride.second();
        // Of an order given before the second or after it.
        let cadence = cadence.min(ride.plant.cadence().0).max(48.0);
        for order in ride.bench.orders() {
            let road = match order {
                Order::Hold(Load::Road(road)) => road,
                _ => SimulationParameters::default(),
            };
            let rise = power_at(road, cadence) - power_at(last, cadence);
            assert!(rise <= MOST, "{rise} W at {second} s");
            // What it holds when it is back is what was wanted last: that is light.
            if ride.bench.trainer.is_none() {
                assert!(power_at(road, cadence) < MOST, "{second}");
            }
            most = most.max(rise);
            last = road;
        }
    }
    assert!(most > 30.0, "{most}");
    Ok(())
}

#[test]
fn a_trainer_that_is_gone_is_to_hold_little_when_it_is_back() -> TestResult {
    let mut ride = Ride::new(
        RideMode::slope(GradePercent(5.0)),
        geared(ShiftMode::Synchro),
    )?;
    ride.run(60);
    let cadence = ride.plant.cadence().0;
    let before = power_at(ride.held(), cadence);
    assert!(before > 120.0, "{before}");
    // The last road failed just before: what is wanted now waits for nothing.
    let order = Order::Hold(Load::Road(ride.held()));
    ride.bench.answers_with(order, failed("no answer"));
    ride.bench.lose(TRAINER);
    assert!(power_at(ride.held(), cadence) < 53.0, "{:?}", ride.held());
    for _ in 0..5 {
        ride.bench.run(1);
        assert!(power_at(ride.held(), cadence) < 53.0, "{:?}", ride.held());
    }
    ride.bench.trainer = Some((0, 0.0));
    ride.bench.notice(TRAINER, Notice::Reconnected);
    ride.bench.run(1);
    assert!(power_at(ride.held(), cadence) < 53.0 + MOST);
    ride.run(20);
    assert!(power_at(ride.held(), cadence) > before * 0.8);
    Ok(())
}

#[test]
fn legs_that_stop_are_met_by_nothing_heavy() -> TestResult {
    let mut ride = Ride::new(hills()?, geared(ShiftMode::Synchro))?;
    ride.run(60);
    ride.plant.config.power = 0.0;
    ride.run(20);
    let held = ride.held();
    // At the low speed of a first turn of the cranks.
    assert!(power_at(held, 40.0) < 60.0, "{held:?}");
    Ok(())
}

#[test]
fn a_workout_has_gears_only_where_it_is_free() -> TestResult {
    let mut bench = Bench::with(
        &workout(),
        devices(),
        Roles::default(),
        geared(ShiftMode::Synchro),
    )?;
    bench.command(RideCommand::Start);
    bench.run(200);
    assert_eq!(bench.machine.snapshot().gears, None);
    bench.command(RideCommand::Shift(1));
    let refused = |bench: &Bench| match bench.effects.last() {
        Some((_, Effect::Refuse(refusal))) => Some(*refusal),
        _ => bench
            .effects
            .iter()
            .rev()
            .find_map(|(_, effect)| match effect {
                Effect::Refuse(refusal) => Some(*refusal),
                _ => None,
            }),
    };
    assert_eq!(refused(&bench), Some(Refusal::NoGears));
    assert!(
        bench
            .orders()
            .iter()
            .all(|order| !matches!(order, Order::Hold(Load::Road(_))))
    );

    // The free step: a road, light first.
    bench.run(110);
    assert!(bench.machine.snapshot().gears.is_some());
    assert!(matches!(
        bench.orders().last(),
        Some(Order::Hold(Load::Road(_)))
    ));
    bench.effects.clear();
    bench.command(RideCommand::Shift(1));
    assert_eq!(refused(&bench), None);
    bench.command(RideCommand::ShiftFront(1));
    assert_eq!(refused(&bench), Some(Refusal::FrontFollows));
    // In a pause it is free like any other.
    bench.command(RideCommand::Pause);
    assert_eq!(bench.orders().last(), Some(&RELEASED));
    bench.command(RideCommand::Resume);
    bench.run(3);
    assert!(matches!(
        bench.orders().last(),
        Some(Order::Hold(Load::Road(_)))
    ));

    // And then the next target, light first as well.
    bench.command(RideCommand::SkipStep);
    bench.new_orders();
    bench.run(8);
    assert_eq!(bench.machine.snapshot().gears, None);
    let orders = bench.new_orders();
    assert!(is_power(orders.last(), 200), "{orders:?}");
    Ok(())
}

const POD: SourceId = SourceId(3);

/// The devices, and half a pair of shifters.
fn with_pod() -> Vec<DeviceInfo> {
    let pod = DeviceInfo::new(POD, "c", "Bench pod", &[Capability::Buttons]);
    devices().into_iter().chain([pod]).collect()
}

impl Bench {
    fn button(&mut self, button: Button, is_pressed: bool) {
        self.input(Input::Device(DeviceEvent::Button {
            source: POD,
            at: Instant(self.now),
            change: ButtonChange { button, is_pressed },
        }));
    }

    fn index(&self) -> Option<usize> {
        Some(self.machine.snapshot().gears?.place?.0)
    }
}

#[test]
fn a_press_on_a_shifter_is_a_shift() -> TestResult {
    for mode in [ShiftMode::Synchro, ShiftMode::Manual] {
        let ride = RideMode::slope(GradePercent(1.0));
        let start = |devices| Bench::in_mode(ride.clone(), devices, Roles::default(), geared(mode));
        let (mut pressed, mut asked) = (start(with_pod())?, start(devices())?);
        pressed.run(30);
        asked.run(30);
        for (button, by) in [(Button::Plus, 1), (Button::B, -1), (Button::Minus, -1)] {
            pressed.button(button, true);
            asked.command(RideCommand::Shift(by));
            assert_eq!(
                pressed.machine.snapshot().gears,
                asked.machine.snapshot().gears
            );
            // Held for long it is still one shift, and letting go is none.
            pressed.run(3);
            asked.run(3);
            pressed.button(button, false);
            assert_eq!(
                pressed.machine.snapshot().gears,
                asked.machine.snapshot().gears
            );
        }
        pressed.button(Button::Y, true);
        assert_eq!(pressed.orders(), asked.orders());
    }
    Ok(())
}

#[test]
fn a_press_in_a_step_with_a_target_is_nothing() -> TestResult {
    let ride = |config: RideConfig| Bench::with(&workout(), with_pod(), Roles::default(), config);
    let (mut pressed, mut left_alone) = (
        ride(geared(ShiftMode::Synchro))?,
        ride(geared(ShiftMode::Synchro))?,
    );
    for bench in [&mut pressed, &mut left_alone] {
        bench.command(RideCommand::Start);
    }
    for _ in 0..30 {
        pressed.button(Button::Plus, true);
        pressed.button(Button::Plus, false);
        pressed.run(2);
        left_alone.run(2);
    }
    assert_eq!(pressed.effects, left_alone.effects);
    // In the free step it shifts.
    pressed.run(250);
    let before = pressed.index().ok_or("no gear")?;
    pressed.button(Button::Plus, true);
    assert_eq!(pressed.index(), Some(before + 1));
    Ok(())
}

#[test]
fn without_gears_a_free_step_still_releases() -> TestResult {
    let mut bench = Bench::riding(310)?;
    assert_eq!(bench.orders().last(), Some(&RELEASED));
    assert_eq!(bench.machine.snapshot().gears, None);
    bench.command(RideCommand::SetShifting(ShiftMode::Manual));
    let is_refused = |(_, effect): &(u64, Effect)| *effect == Effect::Refuse(Refusal::NoGears);
    assert!(bench.effects.iter().any(is_refused));
    Ok(())
}

#[test]
fn a_shift_in_the_same_second_as_a_failure_does_not_add_up() -> TestResult {
    let mut ride = Ride::new(
        RideMode::slope(GradePercent(6.0)),
        geared(ShiftMode::Synchro),
    )?;
    ride.run(60);
    let (before, cadence) = (ride.held(), ride.plant.cadence().0);
    ride.bench.answers = Answers::ByHand;
    for _ in 0..6 {
        ride.bench.command(RideCommand::Shift(1));
        let order = Order::Hold(Load::Road(ride.held()));
        ride.bench.answers_with(order, failed("no"));
        ride.bench.run(3);
        let rise = power_at(ride.held(), cadence) - power_at(before, cadence);
        assert!(rise <= MOST, "{rise}");
    }
    Ok(())
}

#[test]
fn an_interrupted_ride_goes_on_in_its_gear() -> TestResult {
    let config = geared(ShiftMode::Synchro);
    let mode = RideMode::slope(GradePercent(2.0));
    let mut ride = Ride::new(mode.clone(), config.clone())?;
    ride.run(30);
    ride.bench.command(RideCommand::Shift(2));
    ride.bench
        .command(RideCommand::SetShifting(ShiftMode::Manual));
    ride.run(5);
    let entries: Vec<Entry> = ride
        .bench
        .effects
        .iter()
        .filter_map(|(_, effect)| match effect {
            Effect::Record(entry) => Some(entry.clone()),
            _ => None,
        })
        .collect();
    let is_told = |entry: &Entry| matches!(entry.body, Body::Command(TrainerCommand::Gradient { rolling, .. }) if rolling > 0.0);
    assert!(entries.iter().any(is_told));
    let header = head(&ride.bench.machine)?;
    let now = ride.bench.now + 60_000;
    let (machine, _) = carried_on(&mode, &config, &entries, &header, now)?;
    let (before, after) = (
        ride.bench.machine.snapshot().gears,
        machine.snapshot().gears,
    );
    assert_eq!(
        before.map(|g| (g.gear, g.mode)),
        after.map(|g| (g.gear, g.mode))
    );
    Ok(())
}

/// The load may rise on from a road only when the trainer has that one, not when it has the
/// one before.
#[test]
fn an_answer_to_the_road_before_does_not_let_the_load_rise() -> TestResult {
    let climb = |to_the_old: Option<Reply>| -> Result<f32, Box<dyn core::error::Error>> {
        let mut ride = Ride::new(hills()?, geared(ShiftMode::Synchro))?;
        ride.bench.command(RideCommand::Start);
        ride.run(30);
        ride.bench.answers = Answers::ByHand;
        let (old, number) = (last_road(&ride.bench)?, ride.bench.given);
        for _ in 0..4 {
            ride.bench.command(RideCommand::Shift(1));
        }
        ride.run(2);
        assert!(ride.bench.given > number, "a new road was told");
        if let Some(reply) = to_the_old {
            ride.bench.answer_to(number, old, reply);
        }
        ride.run(3);
        match last_road(&ride.bench)? {
            Order::Hold(Load::Road(road)) => Ok(road.grade.0),
            other => Err(format!("{other:?}").into()),
        }
    };
    let unheard = climb(None)?.to_bits();
    for reply in [Reply::Done(None), Reply::Kept] {
        assert_eq!(climb(Some(reply))?.to_bits(), unheard);
    }
    Ok(())
}

fn last_road(bench: &Bench) -> Result<Order, &'static str> {
    bench.orders().last().copied().ok_or("no order")
}
